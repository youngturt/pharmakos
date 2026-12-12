// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The reads a round shares (M3's `gun3`): the library's rotes, each with its
//! install row (`get_vocabulary`, the same files a player opens), and the
//! core's own detail (`get_beacon`, its Build list and its mandate). The
//! Sentry, the guns and the network each want one or both; a Lull's world is
//! frozen, so each is asked at most once a round, by the first step that
//! wants it, and the answer is kept for the rest of the round, refusal
//! included. One Lull never asks the same read twice, and Easy's call budget
//! counts each once (`crate::easy`'s `KIN_CALLS` and `CORE_LIST_CALLS`).
//!
//! Each rote is read with the grades of holdfast at which it spares the
//! seat's own units (`spares`, M3's `site`; decisions-log items 299 (12) and
//! 305 (6)), through the schema's one reader,
//! [`pharmakos_proto::vocabulary::spares`]: a list that does not rise, holds a
//! grade twice or the unset grade, or names one this build does not know,
//! and `spares` on any entry that is not a rote's, make the whole answer
//! `MALFORMED`, since what the Ledger would read of a rote is then not known.
//!
//! A rote that names an alg the seat does not hold yet is listed **locked**
//! (M5's `study2`), with its reason and no install row: it is read as locked
//! by its id ([`Reads::locked`]), never as an answer that does not read, and a
//! play that installs rotes passes it over (M5's `study3`;
//! [`pharmakos_proto::doctrine::rote_at`]).

use pharmakos_proto::doctrine::Grade;
use pharmakos_proto::gp::api::v1::VocabularyEntry;
use pharmakos_proto::gp::api::v1::view_entity::Grade as WireGrade;
use pharmakos_proto::json::Json;
use pharmakos_proto::vocabulary::SparesFault;

use crate::wire::{Refused, Wire, array_of, malformed, object, string, text_of};

/// The full name of the view's grade enum, whose wire names `spares` uses.
const GRADE_ENUM: &str = "gp.api.v1.ViewEntity.Grade";

/// The answer's lists of `gp.api.v1.VocabularyEntry` other than the rotes,
/// besides each family's `predicates`: none may carry `spares`.
const NOT_ROTES: [&str; 5] = [
    "mandates",
    "steps",
    "blueprints",
    "queue_blueprints",
    "groups",
];

/// One rote the library lists.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Listed {
    /// Its id, `core.kin` say.
    id: String,
    /// The machine it names (`gp.v1.Rote.machine`).
    machine: String,
    /// Its install row, as `get_vocabulary` sends it.
    row: Json,
    /// The grades of holdfast in force at which it spares the seat's own
    /// units, rising; empty for a rote that may fire on them at every grade.
    spares: Vec<Grade>,
}

/// The library's rotes as one `get_vocabulary` lists them: those the seat
/// may install, and the ids of those listed locked.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Rotes {
    /// Each rote the seat may install, with its row.
    listed: Vec<Listed>,
    /// Each rote listed locked, by its id: one naming an alg the seat does
    /// not hold yet.
    locked: Vec<String>,
}

/// The round's shared reads, each made at most once.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Reads {
    /// The library's rotes, once read.
    rotes: Option<Result<Rotes, Refused>>,
    /// A beacon's detail, once read, by its `b_NN`: the core's, the one
    /// beacon a round's steps read.
    beacon: Option<(String, Result<Json, Refused>)>,
}

impl Reads {
    /// The install row of the library's rote `id` for `machine`: `None` when
    /// the library lists no such rote.
    ///
    /// # Errors
    ///
    /// The gateway's refusal of `get_vocabulary`, or `MALFORMED` for an
    /// answer whose rotes, or a rote's row, do not read: the same refusal
    /// each time it is asked in the round.
    pub(crate) fn rote_row(
        &mut self,
        wire: &mut Wire<'_, '_>,
        id: &str,
        machine: &str,
    ) -> Result<Option<Json>, Refused> {
        match self.rotes.get_or_insert_with(|| read_rotes(wire)) {
            Ok(rotes) => Ok(rotes
                .listed
                .iter()
                .find(|rote| rote.id == id && rote.machine == machine)
                .map(|rote| rote.row.clone())),
            Err(refused) => Err(refused.clone()),
        }
    }

    /// The ids of the rotes the library lists locked to the seat: each names
    /// an alg it does not hold yet (M5's `study3`).
    ///
    /// # Errors
    ///
    /// As [`Reads::rote_row`]: the same read.
    pub(crate) fn locked(&mut self, wire: &mut Wire<'_, '_>) -> Result<Vec<String>, Refused> {
        match self.rotes.get_or_insert_with(|| read_rotes(wire)) {
            Ok(rotes) => Ok(rotes.locked.clone()),
            Err(refused) => Err(refused.clone()),
        }
    }

    /// The grades at which the library's rote `id` for `machine` spares the
    /// seat's own units, rising: `None` when the library lists no such rote.
    ///
    /// # Errors
    ///
    /// As [`Reads::rote_row`]: the same read.
    pub(crate) fn spares(
        &mut self,
        wire: &mut Wire<'_, '_>,
        id: &str,
        machine: &str,
    ) -> Result<Option<Vec<Grade>>, Refused> {
        match self.rotes.get_or_insert_with(|| read_rotes(wire)) {
            Ok(rotes) => Ok(rotes
                .listed
                .iter()
                .find(|rote| rote.id == id && rote.machine == machine)
                .map(|rote| rote.spares.clone())),
            Err(refused) => Err(refused.clone()),
        }
    }

    /// `get_beacon`'s answer for the beacon `id`, read once a round: asked
    /// again only for another beacon, which no step of a round does.
    ///
    /// # Errors
    ///
    /// The gateway's refusal of `get_beacon`, the same each time it is asked
    /// in the round.
    pub(crate) fn beacon(&mut self, wire: &mut Wire<'_, '_>, id: &str) -> Result<Json, Refused> {
        if let Some((read_for, answer)) = &self.beacon
            && read_for == id
        {
            return answer.clone();
        }
        let answer = wire.call("get_beacon", object(vec![("beacon_id", string(id))]));
        self.beacon = Some((id.to_owned(), answer.clone()));
        answer
    }
}

/// Every rote `get_vocabulary` lists, with the machine its row names.
fn read_rotes(wire: &mut Wire<'_, '_>) -> Result<Rotes, Refused> {
    rotes_of(&wire.call("get_vocabulary", object(Vec::new()))?)
}

/// Every rote a `get_vocabulary` answer lists: each the seat may install,
/// with the machine its row names and the grades it spares the seat's own
/// at, and the ids of those listed locked.
///
/// # Errors
///
/// `MALFORMED` for an answer whose rotes, a rote's row or its `spares` do not
/// read, that says what an entry spares on one that is no rote, or whose
/// locked rote carries a row or no reason.
fn rotes_of(answer: &Json) -> Result<Rotes, Refused> {
    let misread = |misread: crate::wire::Misread| misread.refused("get_vocabulary");
    let mut others = Vec::new();
    for family in array_of(answer, "families").map_err(misread)? {
        others.extend(array_of(family, "predicates").map_err(misread)?);
    }
    for list in NOT_ROTES {
        others.extend(array_of(answer, list).map_err(misread)?);
    }
    if let Some(other) = others.iter().find(|entry| entry.get("spares").is_some()) {
        let name = text_of(other, "name").map_err(misread)?;
        return Err(malformed(
            "get_vocabulary",
            &format!("`{name}` is no rote and says what it spares"),
        ));
    }
    let mut listed = Vec::new();
    let mut locked = Vec::new();
    for entry in array_of(answer, "rotes").map_err(misread)? {
        let id = text_of(entry, "name").map_err(misread)?;
        let row_text = text_of(entry, "skeleton_json").map_err(misread)?;
        // A locked rote carries its reason and no row (M5's `study2`).
        if entry.get("locked").is_some() {
            if text_of(entry, "locked").map_err(misread)?.is_empty() || !row_text.is_empty() {
                return Err(malformed(
                    "get_vocabulary",
                    &format!("locked rote `{id}` carries a row or no reason"),
                ));
            }
            locked.push(id.to_owned());
            continue;
        }
        let row = pharmakos_proto::json::read(row_text)
            .map_err(|_| malformed("get_vocabulary", "a rote's row is not JSON"))?;
        let machine = match row
            .get("install_rote")
            .and_then(|install| install.get("rote"))
            .and_then(|rote| rote.get("machine"))
        {
            Some(Json::String(machine)) => machine.clone(),
            _ => {
                return Err(malformed("get_vocabulary", "a rote's row names no machine"));
            }
        };
        let spares = spares_of(entry, id)?;
        listed.push(Listed {
            id: id.to_owned(),
            machine,
            row,
            spares,
        });
    }
    Ok(Rotes { listed, locked })
}

/// The grades a rote's entry spares the seat's own units at, read through
/// the schema's one reader.
///
/// # Errors
///
/// `MALFORMED` for a list that is not one of grade names, or that the
/// schema's reader refuses.
fn spares_of(entry: &Json, id: &str) -> Result<Vec<Grade>, Refused> {
    let refused = |why: String| {
        malformed(
            "get_vocabulary",
            &format!("rote `{id}` says the grades it spares the seat's own at with {why}"),
        )
    };
    let values = match entry.get("spares") {
        None => Vec::new(),
        Some(Json::Array(values)) => values.clone(),
        Some(_) => return Err(refused(String::from("no list"))),
    };
    let mut wire = VocabularyEntry::default();
    for (index, value) in values.iter().enumerate() {
        let name = Wire::enum_name(GRADE_ENUM, Some(value))
            .ok_or_else(|| refused(format!("no grade name at index {index}")))?;
        let grade = WireGrade::from_str_name(&name).ok_or_else(|| {
            refused(format!(
                "a grade this build has no name for at index {index}"
            ))
        })?;
        wire.spares.push(i32::from(grade));
    }
    let grades = pharmakos_proto::vocabulary::spares(&wire).map_err(|fault| {
        refused(match fault {
            SparesFault::Unset(at) => format!("no grade at index {at}"),
            SparesFault::Unknown(at) => format!("a grade this build has no name for at index {at}"),
            SparesFault::Repeated(at) => format!("the grade at index {at} given twice"),
            SparesFault::OutOfOrder(at) => {
                format!("the grade at index {at} lower than the one before it")
            }
        })
    })?;
    grades
        .into_iter()
        .map(|grade| match grade {
            WireGrade::Unkeyed => Ok(Grade::Unkeyed),
            WireGrade::Vouched => Ok(Grade::Vouched),
            WireGrade::Commissioned => Ok(Grade::Commissioned),
            WireGrade::Unspecified => Err(refused(String::from("the unset grade"))),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Grade, rotes_of};
    use pharmakos_proto::json::read;

    /// A vocabulary answer listing one Sentry rote whose entry carries
    /// `spares` as `spares` (a JSON fragment, or nothing), and `extra` fields.
    fn answer(spares: Option<&str>, extra: &str) -> pharmakos_proto::json::Json {
        let row = r#"{\"install_rote\":{\"rote\":{\"machine\":\"sentry\"}}}"#;
        let spares = spares.map_or_else(String::new, |list| format!(r#","spares":{list}"#));
        read(&format!(
            r#"{{"rotes":[{{"name":"sentry.kin","skeleton_json":"{row}"{spares}}}]{extra}}}"#
        ))
        .expect("the test's answer is JSON")
    }

    /// M3's `site`: a rote's `spares` reads rising, and an entry with none
    /// spares the seat's own at no grade.
    #[test]
    fn a_rotes_spares_read_rising_and_none_is_none() {
        let read = |spares| {
            rotes_of(&answer(spares, ""))
                .map(|rotes| rotes.listed.first().map(|rote| rote.spares.clone()))
        };
        assert_eq!(read(None), Ok(Some(Vec::new())));
        assert_eq!(read(Some("[]")), Ok(Some(Vec::new())));
        assert_eq!(
            read(Some(r#"["unkeyed","vouched","commissioned"]"#)),
            Ok(Some(vec![
                Grade::Unkeyed,
                Grade::Vouched,
                Grade::Commissioned
            ]))
        );
        assert_eq!(read(Some(r#"["vouched"]"#)), Ok(Some(vec![Grade::Vouched])));
    }

    /// A list that falls, repeats, holds the unset grade or a name this build
    /// does not know, or is no list, makes the whole answer malformed; so does
    /// `spares` on an entry that is no rote's (decisions-log items 299 (12)
    /// and 305 (6)).
    #[test]
    fn a_spares_list_off_its_rules_or_off_a_rote_is_refused() {
        for spares in [
            r#"["vouched","unkeyed"]"#,
            r#"["vouched","vouched"]"#,
            r#"["unspecified"]"#,
            r#"["sideways"]"#,
            r#""vouched""#,
            "[7]",
        ] {
            let refused = rotes_of(&answer(Some(spares), "")).expect_err(spares);
            assert_eq!(refused.code, "MALFORMED", "{spares}");
            assert!(
                refused.message.contains("sentry.kin"),
                "{}",
                refused.message
            );
        }
        for extra in [
            r#","blueprints":[{"name":"mortar","spares":[]}]"#,
            r#","families":[{"family":"f","predicates":[{"name":"seen","spares":["vouched"]}]}]"#,
        ] {
            let refused = rotes_of(&answer(None, extra)).expect_err(extra);
            assert_eq!(refused.code, "MALFORMED", "{extra}");
            assert!(
                refused.message.contains("is no rote"),
                "{}",
                refused.message
            );
        }
    }

    /// M5's `study3`: a rote listed locked, with its reason and no row, is
    /// read as locked by its id, never as an answer that does not read; one
    /// locked with a row, or with no reason, is.
    #[test]
    fn a_locked_rote_is_read_as_locked() {
        let answer =
            read(r#"{"rotes":[{"name":"sentry.armed","title":"t","locked":"needs arming"}]}"#)
                .expect("JSON");
        let rotes = rotes_of(&answer).expect("a locked rote reads");
        assert_eq!(rotes.locked, vec![String::from("sentry.armed")]);
        assert!(rotes.listed.is_empty());
        for bad in [
            r#"{"rotes":[{"name":"sentry.armed","locked":""}]}"#,
            r#"{"rotes":[{"name":"sentry.armed","locked":"x","skeleton_json":"{}"}]}"#,
        ] {
            let refused = rotes_of(&read(bad).expect("JSON")).expect_err(bad);
            assert_eq!(refused.code, "MALFORMED", "{bad}");
        }
    }
}
