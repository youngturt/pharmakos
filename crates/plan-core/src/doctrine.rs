// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A doctrine in words (S4's plan, section 8.4, `doc2`): each card one
//! sentence a player reads, as `gp.api.v1.DoctrineSummary.cards` sends them
//! and `gamectl docs` prints them.
//!
//! A sentence leads with the card's name
//! ([`pharmakos_proto::doctrine::card_name`]: its place, then its label,
//! quoted and escaped), then says what the card does and when. A pool's own
//! sentence comes first and each of its cards follows it. A switched-off
//! card is said in its place, and says so after its sentence. The words
//! claim only what the doctrine says: what a card plays and the reading it
//! waits for, never what a round will do with it. Every phrase is the string
//! table's ([`crate::strings`]).
//!
//! [`rows`] is the same words as the rule list draws them (M4's `stew0`,
//! `gp.api.v1.StewardCardRow`): each card's sentence with its place, its
//! switch, and the span of the words a chip chooses, counted in code points
//! of the sentence, so the gateway names every pointer and the client counts
//! nothing.

use pharmakos_proto::doctrine::{
    Card, Checked, Choose, Compare, Entry, Goal, Grade, Gun, HouseSite, Licence, Line, Lone,
    Member, Op, Place, Play, PoolOrder, Reading, ScanSite, SpireKind, card_name,
};
use pharmakos_proto::json::grammar::{Said, escaped};
use pharmakos_proto::said;

use crate::strings::doctrine as words;

/// The doctrine's cards in words, one sentence a card in list order, a
/// pool's cards after the pool's own sentence, a switched-off card's
/// included.
#[must_use]
pub fn render_doctrine(doctrine: &Checked) -> Vec<Said> {
    rows(doctrine).into_iter().map(|row| row.sentence).collect()
}

/// One card as the rule list draws it (`gp.api.v1.StewardCardRow`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    /// Where it stands.
    pub place: Place,
    /// Its sentence, as [`render_doctrine`] says it.
    pub sentence: Said,
    /// Whether it is switched off.
    pub off: bool,
    /// Where the card's name ends in `sentence`, in code points: the name
    /// leads it, so its span starts at 0.
    pub name_end: usize,
    /// A lone card's chooser, and the span of its words.
    pub chooser: Option<Chosen>,
}

/// A lone card's chooser, as a row shows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Chosen {
    /// The play's member in the card, as canonical JSON spells it:
    /// `cover_seam`, `cover_vent`, `tap_vent` or `stepping_stone`.
    pub play: &'static str,
    /// What it chooses now.
    pub choose: Choose,
    /// The span of its words in the row's sentence, in code points, `start`
    /// inclusive and `end` exclusive.
    pub start: usize,
    /// See `start`.
    pub end: usize,
}

/// Every chooser, as a chip offers them: the value's JSON text and its words,
/// in the schema's order.
pub const CHOOSERS: [(Choose, &str, &str); 3] = [
    (
        Choose::Nearest,
        chooser_value(Choose::Nearest),
        words::CHOSEN_NEAREST,
    ),
    (
        Choose::Richest,
        chooser_value(Choose::Richest),
        words::CHOSEN_RICHEST,
    ),
    (
        Choose::BestWorthForTime,
        chooser_value(Choose::BestWorthForTime),
        words::CHOSEN_BY_WORTH,
    ),
];

/// A chooser's value, as the JSON text a chip writes: `"NEAREST"` with its
/// quotes.
#[must_use]
pub const fn chooser_value(choose: Choose) -> &'static str {
    match choose {
        Choose::Nearest => "\"NEAREST\"",
        Choose::Richest => "\"RICHEST\"",
        Choose::BestWorthForTime => "\"BEST_WORTH_FOR_TIME\"",
    }
}

/// The doctrine's cards as rows, in list order, a pool's cards after the
/// pool's own row, a switched-off card's included.
#[must_use]
pub fn rows(doctrine: &Checked) -> Vec<Row> {
    let mut rows = Vec::new();
    for entry in doctrine.listed() {
        match entry {
            Entry::Play(card) => rows.push(card_row(card, doctrine.is_off(card.place))),
            Entry::Pool {
                place,
                label,
                when,
                order,
                cards,
            } => {
                let name = card_name(*place, label);
                let name_end = name.as_str().chars().count();
                rows.push(row(
                    *place,
                    sentence(name, pool_words(*order), *when),
                    doctrine.is_off(*place),
                    name_end,
                    None,
                ));
                rows.extend(
                    cards
                        .iter()
                        .map(|member| member_row(member, doctrine.is_off(member.place))),
                );
            }
        }
    }
    rows
}

/// A row, its sentence closed by [`words::SWITCHED_OFF`] when it is off.
fn row(place: Place, said: Said, off: bool, name_end: usize, chooser: Option<Chosen>) -> Row {
    let sentence = if off {
        said!("{} {}", said, words::SWITCHED_OFF)
    } else {
        said
    };
    Row {
        place,
        sentence,
        off,
        name_end,
        chooser,
    }
}

/// One card outside a pool, as a row: a lone card that names a chooser
/// shows where its words stand.
fn card_row(card: &Card, off: bool) -> Row {
    let name = card_name(card.place, &card.label);
    let name_end = name.as_str().chars().count();
    let chooser = match card.play {
        Play::Lone(lone) => chosen(lone, name_end),
        Play::Spire(_)
        | Play::Sentry(_)
        | Play::Vouch
        | Play::Network
        | Play::Guns(_)
        | Play::Underwrite
        | Play::House { .. }
        | Play::Scan(_)
        | Play::StripSentry => None,
    };
    row(
        card.place,
        sentence(name, play_words(&card.play), card.when),
        off,
        name_end,
        chooser,
    )
}

/// One card of a pool, as a row.
fn member_row(member: &Member, off: bool) -> Row {
    let name = card_name(member.place, &member.label);
    let name_end = name.as_str().chars().count();
    row(
        member.place,
        sentence(name, goal_words(member.goal), member.when),
        off,
        name_end,
        None,
    )
}

/// Where a lone card's chooser stands in its sentence, which
/// [`lone_words`] writes as `name: goal, chooser`, or `None` for a lone
/// play that names none.
fn chosen(lone: Lone, name_end: usize) -> Option<Chosen> {
    let (play, choose) = match lone {
        Lone::Guard | Lone::Survey | Lone::Raid => return None,
        Lone::CoverSeam(choose) => ("cover_seam", choose),
        Lone::CoverVent(choose) => ("cover_vent", choose),
        Lone::Tap(choose) => ("tap_vent", choose),
        Lone::Stone(choose) => ("stepping_stone", choose),
    };
    let goal = goal_words(lone.goal());
    let start = name_end
        .saturating_add(NAME_THEN.chars().count())
        .saturating_add(goal.as_str().chars().count())
        .saturating_add(GOAL_THEN.chars().count());
    let end = start.saturating_add(chooser(choose).chars().count());
    Some(Chosen {
        play,
        choose,
        start,
        end,
    })
}

/// Between a card's name and what it does, as [`sentence`] writes it.
const NAME_THEN: &str = ": ";

/// Between a lone play's goal and its chooser, as [`lone_words`] writes it.
const GOAL_THEN: &str = ", ";

/// A doctrine as a listing sends it (`gp.api.v1.DoctrineSummary`): its id,
/// title and note, its cards in words ([`render_doctrine`]), and whether it
/// is the player's own (`own`, M4's `stew0`). The one builder the gateway's
/// vocabulary and `gamectl doctrines` both use.
#[must_use]
pub fn summary(doctrine: &Checked, own: bool) -> pharmakos_proto::gp::api::v1::DoctrineSummary {
    pharmakos_proto::gp::api::v1::DoctrineSummary {
        own,
        id: doctrine.id().to_owned(),
        title: doctrine.title().to_owned(),
        note: doctrine.note().to_owned(),
        cards: render_doctrine(doctrine)
            .into_iter()
            .map(Said::into_string)
            .collect(),
    }
}

/// `name: does, when.` with no reading said for a card that always holds.
fn sentence(name: Said, does: Said, when: Reading) -> Said {
    match reading_words(when) {
        Some(reading) => said!("{}: {}, {}.", name, does, reading),
        None => said!("{}: {}.", name, does),
    }
}

/// A pool's own play.
fn pool_words(order: PoolOrder) -> Said {
    match order {
        PoolOrder::BestWorthForTime => Said::from(words::POOL_BY_WORTH),
    }
}

/// A play outside a pool.
fn play_words(play: &Play) -> Said {
    match play {
        Play::Spire(SpireKind::Resonance) => Said::from(words::SPIRE),
        Play::Spire(SpireKind::Sensor) => Said::from(words::SENSOR_SPIRE),
        Play::Lone(lone) => lone_words(*lone),
        Play::Sentry(rotes) => sentry_words(rotes),
        Play::Vouch => Said::from(words::VOUCH),
        Play::Network => Said::from(words::NETWORK),
        Play::Guns(guns) => guns_words(guns),
        Play::Underwrite => Said::from(words::UNDERWRITE),
        Play::House { site, line } => {
            let line = match line {
                Line::Judgement => words::HOUSE_JUDGEMENT,
                Line::Kin => words::HOUSE_KIN,
            };
            let site = match site {
                HouseSite::Core => words::AT_THE_CORE,
                HouseSite::QuietestVouched => words::AT_THE_QUIETEST,
            };
            said!("{}{}", line, site)
        }
        Play::Scan(ScanSite::Core) => Said::from(words::SCAN_CORE),
        Play::Scan(ScanSite::Benches) => Said::from(words::SCAN_BENCHES),
        Play::Scan(ScanSite::Doubted) => Said::from(words::SCAN_DOUBTED),
        Play::StripSentry => Said::from(words::STRIP_SENTRY),
    }
}

/// A play that offers candidates, outside a pool: what it places, and which
/// of its candidates it funds.
fn lone_words(lone: Lone) -> Said {
    let chosen = |goal: Goal, choose: Choose| said!("{}, {}", goal_words(goal), chooser(choose));
    match lone {
        Lone::Guard | Lone::Survey | Lone::Raid => {
            said!("{}, {}", goal_words(lone.goal()), words::CHOSEN_BY_WORTH)
        }
        Lone::CoverSeam(choose)
        | Lone::CoverVent(choose)
        | Lone::Tap(choose)
        | Lone::Stone(choose) => chosen(lone.goal(), choose),
    }
}

/// What a play that offers candidates does.
fn goal_words(goal: Goal) -> Said {
    Said::from(match goal {
        Goal::Guard => words::GUARD,
        Goal::Survey => words::SURVEY,
        Goal::Raid => words::RAID,
        Goal::CoverSeam => words::COVER_SEAM,
        Goal::CoverVent => words::COVER_VENT,
        Goal::Tap => words::TAP,
        Goal::Stone => words::STONE,
    })
}

/// Which candidate a lone card funds.
fn chooser(choose: Choose) -> &'static str {
    match choose {
        Choose::Nearest => words::CHOSEN_NEAREST,
        Choose::Richest => words::CHOSEN_RICHEST,
        Choose::BestWorthForTime => words::CHOSEN_BY_WORTH,
    }
}

/// The Sentry and its rote at each grade the card lists, lowest first. A
/// rote runs from its grade until the next grade the card lists
/// (`pharmakos_proto::doctrine::rote_at`: the highest listed at or below the
/// grade in force), so each is said from its grade and the next follows it
/// with "then": `sentry.basic from the start, then sentry.kin once vouched`.
fn sentry_words(rotes: &[(Grade, String)]) -> Said {
    match running(rotes) {
        Some(all) => said!("{}{}", words::SENTRY, all),
        None => Said::from(words::SENTRY),
    }
}

/// The guns an `arm_guns` card arms, each kind with its rote at each grade
/// it lists, as a Sentry's are said: `the core's gun, running core.basic
/// from the start, then core.kin once vouched`, the kinds in the card's
/// order, then Easy's traffic rule, which the play keeps whatever the card
/// lists ([`words::STAND_DOWN_OVER_TRAFFIC`], M3's `site`). A card that
/// lists no gun, which the doctrine's check refuses, is said as arming
/// none.
fn guns_words(guns: &[(Gun, Vec<(Grade, String)>)]) -> Said {
    let gun = |(gun, rotes): &(Gun, Vec<(Grade, String)>)| {
        let kind = match gun {
            Gun::Core => words::CORE_GUN,
            Gun::Autocannon => words::AUTOCANNONS,
            Gun::Mortar => words::MORTARS,
        };
        match running(rotes) {
            Some(all) => said!("{}{}", kind, all),
            None => Said::from(kind),
        }
    };
    let mut listed = guns.iter().map(gun);
    let Some(first) = listed.next() else {
        return Said::from(words::ARM_NO_GUNS);
    };
    let all = listed.fold(first, |head, gun| {
        said!("{}{}{}", head, words::NEXT_GUN, gun)
    });
    said!(
        "{}{}{}",
        words::ARM_GUNS,
        all,
        words::STAND_DOWN_OVER_TRAFFIC
    )
}

/// `, running` and each rote with its grade, lowest first, or `None` for no
/// rote. A rote runs from its grade until the next grade listed, so the next
/// follows it with "then"; a grade listed again waits on an alg its rote
/// names, and takes the place of the one before once the seat holds it
/// (`pharmakos_proto::doctrine::rote_at`; M5's `study3`).
fn running(rotes: &[(Grade, String)]) -> Option<Said> {
    let mut before: Option<Grade> = None;
    let mut at = |(grade, rote): &(Grade, String)| {
        let again = before == Some(*grade);
        before = Some(*grade);
        if again {
            said!("{} {}", escaped(rote), words::ONCE_HELD)
        } else {
            said!("{} {}", escaped(rote), grade_words(*grade))
        }
    };
    let mut listed = rotes.iter().map(&mut at);
    let first = listed.next()?;
    let all = listed.fold(first, |head, rote| said!("{}{}{}", head, words::THEN, rote));
    Some(said!("{}{}", words::RUNNING, all))
}

/// From when a Sentry's rote runs.
fn grade_words(grade: Grade) -> &'static str {
    match grade {
        Grade::Unkeyed => words::FROM_THE_START,
        Grade::Vouched => words::ONCE_VOUCHED,
        Grade::Commissioned => words::ONCE_COMMISSIONED,
    }
}

/// When a card acts, or `None` for a card that always does.
fn reading_words(reading: Reading) -> Option<Said> {
    match reading {
        Reading::Always => None,
        Reading::ThreatAtCore => Some(Said::from(words::THREAT_AT_CORE)),
        Reading::SightingsStale => Some(Said::from(words::SIGHTINGS_STALE)),
        Reading::Holds(licence) => Some(Said::from(match licence {
            Licence::ResonanceSpire => words::SPIRE_LICENCE,
            Licence::Arming => words::HOLDS_ARMING,
            Licence::ClearLine => words::HOLDS_CLEAR_LINE,
            Licence::ClearBlast => words::HOLDS_CLEAR_BLAST,
            Licence::TargetChoice => words::HOLDS_TARGET_CHOICE,
            Licence::KinTag => words::HOLDS_KIN_TAG,
            Licence::KinNetwork => words::HOLDS_KIN_NETWORK,
            Licence::SensorSpire => words::SENSOR_SPIRE_LICENCE,
            Licence::RadioMast => words::RADIO_MAST_LICENCE,
        })),
        Reading::HouseStands(line) => Some(Said::from(match line {
            Line::Judgement => words::HOUSE_STANDS_JUDGEMENT,
            Line::Kin => words::HOUSE_STANDS_KIN,
        })),
        Reading::StakeInDoubt => Some(Said::from(words::STAKE_IN_DOUBT)),
        Reading::OwnFire(compare) => Some(said!(
            "{}{} {}",
            words::OWN_FIRE,
            op_words(compare),
            compare.value
        )),
        Reading::Treasury(compare) => Some(said!(
            "{}{} {}{}",
            words::TREASURY,
            op_words(compare),
            words::DOLLARS,
            compare.value
        )),
        Reading::KwHeadroom(compare) => Some(said!(
            "{}{} {}{}",
            words::KW_HEADROOM,
            op_words(compare),
            compare.value,
            words::KW
        )),
        Reading::Round(compare) => Some(said!(
            "{}{} {}",
            words::ROUND,
            op_words(compare),
            compare.value
        )),
    }
}

/// A comparison's words.
const fn op_words(compare: Compare) -> &'static str {
    match compare.op {
        Op::Lt => words::BELOW,
        Op::Le => words::AT_MOST,
        Op::Eq => words::EXACTLY,
        Op::Ne => words::NOT,
        Op::Ge => words::AT_LEAST,
        Op::Gt => words::ABOVE,
    }
}

#[cfg(test)]
mod tests {
    use super::{CHOOSERS, guns_words, render_doctrine, rows};

    /// Check `cards` as a doctrine's.
    fn checked(cards: &str) -> pharmakos_proto::doctrine::Checked {
        let text = format!(
            r#"{{"schema_version": {{"major": 1}}, "id": "t", "title": "T", "cards": [{cards}]}}"#
        );
        let doctrine: pharmakos_proto::gp::v1::Doctrine =
            pharmakos_proto::json::decode(&text).expect("the doctrine decodes");
        pharmakos_proto::doctrine::check(&doctrine).expect("the doctrine is checked")
    }

    fn sentences(cards: &str) -> Vec<String> {
        render_doctrine(&checked(cards))
            .into_iter()
            .map(pharmakos_proto::json::grammar::Said::into_string)
            .collect()
    }

    #[test]
    fn a_card_is_its_name_its_play_and_its_reading() {
        assert_eq!(
            sentences(
                r#"{"label": "rich", "when": {"treasury": {"dollars": {"op": "GE", "value": 500}}},
                    "play": {"cover_seam": {"choose": {"kind": "NEAREST"}}}},
                   {"when": {"always": {}}, "play": {"raise_spire": {}}}"#
            ),
            [
                "1, \"rich\": place a Mine beacon on a seam no beacon of yours covers, the \
                 nearest, while your treasury is at least $500.",
                "2: queue the Resonance Spire at the core.",
            ]
        );
    }

    #[test]
    fn a_pools_cards_follow_its_own_sentence() {
        assert_eq!(
            sentences(
                r#"{"label": "worth", "when": {"round": {"round": {"op": "LT", "value": 3}}},
                    "pool": {"order": "BEST_WORTH_FOR_TIME", "cards": [
                      {"label": "guard", "when": {"always": {}}, "play": {"guard_core": {}}},
                      {"when": {"threat_at_core": {}}, "play": {"raid": {"target": "FRESH_OR_LAST_SEEN"}}}
                    ]}}"#
            ),
            [
                "1, \"worth\": fund the cards below together, the one worth most for its time \
                 first, while the round is below 3.",
                "1.1, \"guard\": place a Defend post beside the core.",
                "1.2: place an Attack post beside the core to raid an enemy beacon you know of, \
                 or an enemy commander you see, while an enemy you see threatens your core.",
            ]
        );
    }

    #[test]
    fn a_sentry_names_its_rote_at_each_grade() {
        assert_eq!(
            sentences(
                r#"{"when": {"always": {}}, "play": {"raise_sentry": {"site": {"kind": "CORE"},
                    "rotes": [{"grade": "UNKEYED", "rote": "sentry.basic"},
                              {"grade": "VOUCHED", "rote": "sentry.kin"},
                              {"grade": "COMMISSIONED", "rote": "sentry.mark"}]}}},
                   {"when": {"always": {}}, "play": {"vouch": {"site": {"kind": "CORE"}}}}"#
            ),
            [
                "1: raise a Sentry at the core, running sentry.basic from the start, then \
                 sentry.kin once vouched, then sentry.mark once commissioned.",
                "2: vouch for the core by hand, at the visits that install rotes there.",
            ]
        );
    }

    #[test]
    fn the_guns_name_their_rotes_at_each_grade() {
        assert_eq!(
            sentences(
                r#"{"when": {"always": {}}, "play": {"arm_guns": {"site": {"kind": "CORE"},
                    "guns": [{"machine": "core", "rotes": [
                               {"grade": "UNKEYED", "rote": "core.basic"},
                               {"grade": "VOUCHED", "rote": "core.kin"}]},
                             {"machine": "mortar", "rotes": [
                               {"grade": "UNKEYED", "rote": "mortar.basic"},
                               {"grade": "COMMISSIONED", "rote": "mortar.mark"}]}]}}}"#
            ),
            [
                "1: arm the guns at the core: the core's gun, running core.basic from the start, \
              then core.kin once vouched; its mortars, running mortar.basic from the start, then \
              mortar.mark once commissioned. A kind whose rote may fire on your own units stands \
              down while a way of yours runs inside one of its guns' danger area, the view tells \
              no reach for one, or the Ledger warns that one fires on them."
            ]
        );
    }

    /// A card that lists no gun, which the doctrine's check refuses, is
    /// said as arming none, never as a sentence left open.
    #[test]
    fn a_card_with_no_gun_is_said_as_arming_none() {
        assert_eq!(guns_words(&[]).as_str(), "arm no gun at the core");
    }

    /// A rote runs from its grade until the next grade listed, whichever
    /// grades the card skips.
    #[test]
    fn a_sentrys_rote_runs_until_the_next_grade_listed() {
        let sentry = |rotes: &str| {
            sentences(&format!(
                r#"{{"when": {{"always": {{}}}}, "play": {{"raise_sentry": {{"site": {{"kind": "CORE"}}, "rotes": [{rotes}]}}}}}}"#
            ))
        };
        assert_eq!(
            sentry(r#"{"grade": "UNKEYED", "rote": "sentry.mark"}"#),
            ["1: raise a Sentry at the core, running sentry.mark from the start."]
        );
        assert_eq!(
            sentry(
                r#"{"grade": "UNKEYED", "rote": "sentry.basic"},
                   {"grade": "COMMISSIONED", "rote": "sentry.mark"}"#
            ),
            [
                "1: raise a Sentry at the core, running sentry.basic from the start, then \
                 sentry.mark once commissioned."
            ]
        );
        assert_eq!(
            sentry(r#"{"grade": "VOUCHED", "rote": "sentry.kin"}"#),
            ["1: raise a Sentry at the core, running sentry.kin once vouched."]
        );
    }

    /// A label's own quote marks and backslashes are escaped inside the
    /// quotes around it, so one label never reads as two.
    #[test]
    fn a_label_is_quoted_and_never_laid_bare() {
        let said = sentences(
            r#"{"label": "x\", \"y\\", "when": {"always": {}}, "play": {"network": {}}}"#,
        );
        assert_eq!(
            said,
            [
                "1, \"x\\\", \\\"y\\\\\": put the core and the Stake nearest it on your roll, \
                 joined by buried cable."
            ]
        );
    }

    /// Each Spire's card names its Spire, and names no chooser (M7's
    /// `sense3-spire`).
    #[test]
    fn each_spires_card_names_its_spire() {
        let cards = r#"{"when": {"always": {}}, "play": {"raise_spire": {}}},
                       {"label": "eyes", "when": {"licence_held": {"licence": "SENSOR_SPIRE"}},
                        "play": {"raise_sensor_spire": {}}}"#;
        assert_eq!(
            sentences(cards),
            [
                "1: queue the Resonance Spire at the core.",
                "2, \"eyes\": queue the Sensor Spire at the core, while you hold the Sensor \
                 Spire's licence.",
            ]
        );
        assert!(
            rows(&checked(cards))
                .iter()
                .all(|row| row.chooser.is_none())
        );
    }

    /// A switched-off card is said in its place, and says so; the cards
    /// after it keep their numbers.
    #[test]
    fn a_switched_off_card_is_said_in_its_place() {
        assert_eq!(
            sentences(
                r#"{"when": {"always": {}}, "play": {"raise_spire": {}}, "off": true},
                   {"label": "worth", "when": {"always": {}},
                    "pool": {"order": "BEST_WORTH_FOR_TIME", "cards": [
                      {"when": {"always": {}}, "play": {"guard_core": {}}, "off": true},
                      {"when": {"always": {}}, "play": {"survey_post": {}}}
                    ]}}"#
            ),
            [
                "1: queue the Resonance Spire at the core. Switched off.",
                "2, \"worth\": fund the cards below together, the one worth most for its time \
                 first.",
                "2.1: place a Defend post beside the core. Switched off.",
                "2.2: place a Survey post beside the core.",
            ]
        );
    }

    /// A row's spans are the words they name, counted in code points: the
    /// card's name from the start, and a lone card's chooser, for every
    /// chooser and every play that names one, a label of quote marks and
    /// letters past ASCII included.
    #[test]
    fn a_rows_spans_are_the_words_they_name() {
        let plays = ["cover_seam", "cover_vent", "tap_vent", "stepping_stone"];
        for play in plays {
            for (_, value, chooser_words) in CHOOSERS {
                for label in ["", "ünder \\\"the\\\" ash"] {
                    let card = format!(
                        r#"{{"label": "{label}", "when": {{"round": {{"round": {{"op": "GE", "value": 2}}}}}}, "play": {{"{play}": {{"choose": {{"kind": {value}}}}}}}, "off": true}},
                           {{"when": {{"always": {{}}}}, "play": {{"network": {{}}}}}}"#
                    );
                    let listed = rows(&checked(&card));
                    let row = listed.first().expect("a row");
                    let chars: Vec<char> = row.sentence.as_str().chars().collect();
                    let span = |start: usize, end: usize| -> String {
                        chars
                            .get(start..end)
                            .expect("in the sentence")
                            .iter()
                            .collect()
                    };
                    let name = span(0, row.name_end);
                    assert!(name.starts_with('1'), "{name}");
                    assert_eq!(&span(row.name_end, row.name_end + 2), ": ");
                    let chosen = row.chooser.expect("a lone card names its chooser");
                    assert_eq!(chosen.play, play);
                    assert_eq!(
                        span(chosen.start, chosen.end),
                        chooser_words,
                        "{play} {value}"
                    );
                    assert!(row.off);
                    let network = listed.get(1).expect("a second row");
                    assert!(network.chooser.is_none());
                    assert!(!network.off);
                }
            }
        }
    }
}
