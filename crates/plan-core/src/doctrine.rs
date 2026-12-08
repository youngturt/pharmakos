// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A doctrine in words (S4's plan, section 8.4, `doc2`): each card one
//! sentence a player reads, as `gp.api.v1.DoctrineSummary.cards` sends them
//! and `gamectl docs` prints them.
//!
//! A sentence leads with the card's name
//! ([`pharmakos_proto::doctrine::card_name`]: its place, then its label,
//! quoted and escaped), then says what the card does and when. A pool's own
//! sentence comes first and each of its cards follows it. The words claim
//! only what the doctrine says: what a card plays and the reading it waits
//! for, never what a round will do with it. Every phrase is the string
//! table's ([`crate::strings`]).

use pharmakos_proto::doctrine::{
    Card, Checked, Choose, Compare, Entry, Goal, Grade, Gun, Lone, Member, Op, Play, PoolOrder,
    Reading, card_name,
};
use pharmakos_proto::json::grammar::{Said, escaped};
use pharmakos_proto::said;

use crate::strings::doctrine as words;

/// The doctrine's cards in words, one sentence a card in list order, a
/// pool's cards after the pool's own sentence.
#[must_use]
pub fn render_doctrine(doctrine: &Checked) -> Vec<Said> {
    let mut sentences = Vec::new();
    for entry in doctrine.cards() {
        match entry {
            Entry::Play(card) => sentences.push(card_sentence(card)),
            Entry::Pool {
                place,
                label,
                when,
                order,
                cards,
            } => {
                sentences.push(sentence(
                    card_name(*place, label),
                    pool_words(*order),
                    *when,
                ));
                sentences.extend(cards.iter().map(member_sentence));
            }
        }
    }
    sentences
}

/// A doctrine as a listing sends it (`gp.api.v1.DoctrineSummary`): its id,
/// title and note, and its cards in words ([`render_doctrine`]). The one
/// builder the gateway's vocabulary and `gamectl doctrines` both use.
#[must_use]
pub fn summary(doctrine: &Checked) -> pharmakos_proto::gp::api::v1::DoctrineSummary {
    pharmakos_proto::gp::api::v1::DoctrineSummary {
        id: doctrine.id().to_owned(),
        title: doctrine.title().to_owned(),
        note: doctrine.note().to_owned(),
        cards: render_doctrine(doctrine)
            .into_iter()
            .map(Said::into_string)
            .collect(),
    }
}

/// One card outside a pool.
fn card_sentence(card: &Card) -> Said {
    sentence(
        card_name(card.place, &card.label),
        play_words(&card.play),
        card.when,
    )
}

/// One card of a pool.
fn member_sentence(member: &Member) -> Said {
    sentence(
        card_name(member.place, &member.label),
        goal_words(member.goal),
        member.when,
    )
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
        Play::Spire => Said::from(words::SPIRE),
        Play::Lone(lone) => lone_words(*lone),
        Play::Sentry(rotes) => sentry_words(rotes),
        Play::Vouch => Said::from(words::VOUCH),
        Play::Network => Said::from(words::NETWORK),
        Play::Guns(guns) => guns_words(guns),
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
/// follows it with "then".
fn running(rotes: &[(Grade, String)]) -> Option<Said> {
    let at = |(grade, rote): &(Grade, String)| said!("{} {}", escaped(rote), grade_words(*grade));
    let mut listed = rotes.iter().map(at);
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
        Reading::SpireLicence => Some(Said::from(words::SPIRE_LICENCE)),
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
    use super::{guns_words, render_doctrine};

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
}
