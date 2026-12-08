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

use pharmakos_proto::json::Json;

use crate::wire::{Refused, Wire, array_of, malformed, object, string, text_of};

/// One rote the library lists.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Listed {
    /// Its id, `core.kin` say.
    id: String,
    /// The machine it names (`gp.v1.Rote.machine`).
    machine: String,
    /// Its install row, as `get_vocabulary` sends it.
    row: Json,
}

/// The round's shared reads, each made at most once.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Reads {
    /// The library's rotes, once read.
    rotes: Option<Result<Vec<Listed>, Refused>>,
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
            Ok(listed) => Ok(listed
                .iter()
                .find(|rote| rote.id == id && rote.machine == machine)
                .map(|rote| rote.row.clone())),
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
fn read_rotes(wire: &mut Wire<'_, '_>) -> Result<Vec<Listed>, Refused> {
    let misread = |misread: crate::wire::Misread| misread.refused("get_vocabulary");
    let answer = wire.call("get_vocabulary", object(Vec::new()))?;
    let mut listed = Vec::new();
    for entry in array_of(&answer, "rotes").map_err(misread)? {
        let id = text_of(entry, "name").map_err(misread)?;
        let row_text = text_of(entry, "skeleton_json").map_err(misread)?;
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
        listed.push(Listed {
            id: id.to_owned(),
            machine,
            row,
        });
    }
    Ok(listed)
}
