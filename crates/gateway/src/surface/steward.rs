// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A seat's own Steward (M4, "your own Steward"; `docs/design/s4-plan.md`
//! section 8.6; M4's `stew0`): the doctrine a seat's advisor drafts by, held
//! by the surface as the seat's own, as its notebook is.
//!
//! `get_steward` reads it, `patch_doctrine` changes it one JSON Patch at a
//! time, and `save_doctrine` writes a copy to the player's own library. The
//! host seats it ([`Surface::seat_steward`]) when a match opens or resumes,
//! reads it back before each Lull's advice ([`Surface::steward_of`]), so the
//! advisor drafts by the doctrine as the player left it, and records it in
//! every save, so a resume advises by it too. A patch is applied to the text
//! the last patch left, read back through the library's own reader and the
//! doctrine's one check, and kept only whole: a patch the check refuses, or
//! one that renames the doctrine, changes nothing.
//!
//! The three are the seat's own: no advisor's token calls them
//! (`crate::serve::ADVISOR_METHODS`), and a seat no Steward advises by a
//! doctrine has none to read. None of them steps or seals anything, and
//! none reads the world.

use pharmakos_plan_core::doctrine::Row;
use pharmakos_plan_core::library::{DoctrineRefusal, Refusal};
use pharmakos_plan_core::render::{Chip, PickOp};
use pharmakos_plan_core::shape::{Choice, Shape};
use pharmakos_proto::doctrine::Place;
use pharmakos_proto::json::Json;
use pharmakos_proto::json::grammar::{Said, quoted};
use pharmakos_proto::said;

use super::Surface;
use crate::doctrine::SeatDoctrine;
use crate::error::Error;
use crate::rpc::Request;
use pharmakos_sim::tables::SeatId;

/// A seat's own Steward, as the surface holds it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Steward {
    /// The doctrine it advises by now, checked, written canonically and
    /// fingerprinted: what a save records and the advisor plays.
    doctrine: SeatDoctrine,
    /// The text the rule list patches: the doctrine as the last patch left
    /// it, comments and spacing kept, or its canonical text before any.
    text: String,
}

impl Steward {
    /// A Steward advising by `doctrine`, its text the canonical one.
    #[must_use]
    pub fn new(doctrine: SeatDoctrine) -> Steward {
        let text = doctrine.canonical.clone();
        Steward { doctrine, text }
    }

    /// The doctrine it advises by now.
    #[must_use]
    pub const fn doctrine(&self) -> &SeatDoctrine {
        &self.doctrine
    }
}

impl Surface {
    /// Seat `doctrine.seat`'s own Steward, advising by `doctrine` (M4's
    /// `stew0`): what `get_steward` reads and `patch_doctrine` changes.
    /// **Host-side**, as [`Surface::keep_player_library`] is: the host loop
    /// calls it when a match opens or resumes, for each seat a Steward
    /// advises by a doctrine, and no handler does.
    pub fn seat_steward(&mut self, doctrine: SeatDoctrine) {
        let seat = SeatId::new(doctrine.seat);
        self.stewards.insert(seat, Steward::new(doctrine));
    }

    /// The doctrine seat `seat`'s own Steward advises by now, as the last
    /// `patch_doctrine` left it, or `None` for a seat it never seated one
    /// for. **Host-side**: the host loop reads it before each Lull's advice
    /// and for every save.
    #[must_use]
    pub fn steward_of(&self, seat: SeatId) -> Option<&SeatDoctrine> {
        self.stewards.get(&seat).map(Steward::doctrine)
    }

    /// The calling seat's own Steward, through its own client's token: a
    /// token the host minted (an advisor's, the external seat's) is refused,
    /// as `save_doctrine` refuses it.
    fn own_steward(
        &self,
        subject: crate::token::Subject,
        host_minted: bool,
    ) -> Result<(SeatId, &Steward), Error> {
        let seat = Surface::seat_of(subject, "a Steward")?;
        if host_minted {
            return Err(Error::forbidden(
                "a seat's own Steward is read and changed through its own client's token",
            ));
        }
        let steward = self.stewards.get(&seat).ok_or_else(|| {
            Error::not_found("no Steward advises this seat by a doctrine in this match")
        })?;
        Ok((seat, steward))
    }

    /// `get_steward`: the calling seat's own Steward, as the rule list draws
    /// it (`gp.api.v1.GetStewardResponse`).
    ///
    /// # Errors
    ///
    /// As [`Surface::seat_of`]; `FORBIDDEN_SCOPE` for a token the host
    /// minted; `NOT_FOUND` for a seat no Steward advises by a doctrine.
    pub(super) fn get_steward(
        &self,
        subject: crate::token::Subject,
        host_minted: bool,
    ) -> Result<Json, Error> {
        let (_, steward) = self.own_steward(subject, host_minted)?;
        Ok(Json::Object(vec![(
            String::from("steward"),
            steward_json(steward)?,
        )]))
    }

    /// `patch_doctrine`: one JSON Patch to the calling seat's own Steward's
    /// doctrine, kept only when the patched text is one doctrine the check
    /// takes, under the same id, and its undo could be sent back
    /// (`gp.api.v1.PatchDoctrineResponse`).
    ///
    /// # Errors
    ///
    /// As [`Surface::get_steward`]; `STALE_SNAPSHOT`, changing nothing, for
    /// a patch made against another fingerprint than the Steward's now;
    /// `INVALID_ARGUMENT`, changing nothing, for a patch plan-core refuses, a
    /// text past a doctrine file's size, a text that is not one doctrine, a
    /// doctrine renamed, one the check refuses (its words name the card), and
    /// an undo that could not be sent back in one message.
    pub(super) fn patch_doctrine(
        &mut self,
        subject: crate::token::Subject,
        host_minted: bool,
        request: &Request,
    ) -> Result<Json, Error> {
        let (seat, steward) = self.own_steward(subject, host_minted)?;
        let patch = request.string_param("json_patch")?.ok_or_else(|| {
            Error::invalid(said!(
                "`json_patch` is a JSON Patch, as text: RFC 6902's operations at the \
                 doctrine's pointers, or an undo `patch_doctrine` returned"
            ))
        })?;
        let against = request.string_param("fingerprint")?.ok_or_else(|| {
            Error::invalid(
                "`fingerprint` is the Steward's fingerprint the patch was made against, as \
                 `get_steward` answers it",
            )
        })?;
        if against != pharmakos_sim::hex(steward.doctrine.fingerprint) {
            return Err(Error::stale_snapshot(
                "this patch was made against another version of your Steward than it holds \
                 now, so it is not applied: read it again with `get_steward`",
            ));
        }
        let (patched, inverse) = pharmakos_plan_core::patch_text(&steward.text, patch)
            .map_err(|error| Error::invalid(error.shown()))?;
        let most = pharmakos_plan_core::library::MAX_DOCTRINE_FILE_BYTES;
        if patched.len() > most {
            return Err(Error::invalid(said!(
                "this patch is not applied: the doctrine would be {} bytes, past the {} a \
                 doctrine holds",
                patched.len(),
                most
            )));
        }
        let id = steward.doctrine.id.clone();
        let read = pharmakos_plan_core::library::doctrine_text(&id, &patched)
            .map_err(|refusal| refused_patch(&refusal))?;
        let doctrine = SeatDoctrine::from_file(seat.raw(), &id, read)?;
        undo_travels(&inverse)?;
        let kept = Steward {
            doctrine,
            text: patched,
        };
        let answer = Json::Object(vec![
            (String::from("steward"), steward_json(&kept)?),
            (String::from("inverse_json_patch"), Json::String(inverse)),
        ]);
        self.stewards.insert(seat, kept);
        Ok(answer)
    }

    /// `save_doctrine`: the calling seat's own Steward, as it advises now,
    /// written to the player's own library under a new name and title
    /// (`gp.api.v1.SaveDoctrineResponse`). As `save_rote`: the seat played at
    /// this machine only, through its own client's token, a new file only.
    ///
    /// # Errors
    ///
    /// `PERMISSION_DENIED` for any other seat or a token the host minted;
    /// `INVALID_ARGUMENT` for a match that keeps no player's library, a name
    /// off the grammar or held by a shipped or a saved doctrine, a title off
    /// the doctrine's rule, a library already listing as many doctrines as
    /// the vocabulary lists, and a file past a doctrine file's size;
    /// `NOT_FOUND` as [`Surface::get_steward`]; `INTERNAL` for a write the
    /// filesystem refused.
    pub(super) fn save_doctrine(
        &mut self,
        subject: crate::token::Subject,
        host_minted: bool,
        request: &Request,
    ) -> Result<Json, Error> {
        let seat = Surface::seat_of(subject, "a doctrine to save")?;
        if host_minted || Some(seat) != self.human_seat() {
            return Err(Error::forbidden(
                "only the seat played at this machine saves doctrines to the player's library",
            ));
        }
        let Some(library) = self
            .player_library_for(subject, host_minted)
            .map(std::path::Path::to_path_buf)
        else {
            return Err(Error::invalid(
                "this match keeps no player's library: a Steward is saved from a match the \
                 lobby started",
            ));
        };
        let (_, steward) = self.own_steward(subject, host_minted)?;
        let doctrine_id = request.string_param("doctrine_id")?.ok_or_else(|| {
            Error::invalid("`doctrine_id` is the name the doctrine is saved under")
        })?;
        let title = request
            .string_param("title")?
            .ok_or_else(|| Error::invalid("`title` is the saved doctrine's title"))?;
        let message = steward.doctrine.message()?;
        let (file, read) =
            pharmakos_plan_core::library::doctrine_save_file(&message, doctrine_id, title)
                .map_err(|error| Error::invalid(error.shown()))?;
        // A name a shipped doctrine file holds, or a library already listing
        // as many doctrines as the vocabulary lists, is refused before
        // anything is written; a name a saved doctrine holds is refused by
        // the write itself.
        let listed = pharmakos_plan_core::library::doctrines_in(
            self.host()?.library(),
            Some(library.as_path()),
        )
        .map_err(|error| {
            Error::internal(said!(
                "the shipped doctrines could not be read: {}",
                error.said()
            ))
        })?;
        // Every name a shipped file holds, listed or refused: one name never
        // means two doctrines.
        if listed
            .taken
            .binary_search_by(|taken| taken.as_str().cmp(doctrine_id))
            .is_ok()
        {
            return Err(Error::invalid(said!(
                "`{}` is a shipped doctrine's name: save this one under a name of its own",
                quoted(doctrine_id)
            )));
        }
        let count = listed
            .shipped
            .len()
            .checked_add(listed.own.len())
            .ok_or_else(|| Error::internal("the library's doctrines counted past a `usize`"))?;
        let most = pharmakos_plan_core::library::MAX_LISTED_DOCTRINES;
        if count >= most {
            return Err(Error::invalid(said!(
                "the library already lists {} doctrines, the most the lobby offers: remove one \
                 of your saved doctrines' files first",
                most
            )));
        }
        match crate::cache::write_new_doctrine(&library, doctrine_id, &file) {
            Ok(()) => Ok(Json::Object(vec![
                (
                    String::from("doctrine_id"),
                    Json::String(doctrine_id.to_owned()),
                ),
                (
                    String::from("doctrine"),
                    super::planning::doctrine_summary_json(&read, true),
                ),
            ])),
            Err(crate::cache::NotWritten::Taken) => Err(Error::invalid(said!(
                "a doctrine is already saved as `{}`: save this one under another name",
                quoted(doctrine_id)
            ))),
            Err(crate::cache::NotWritten::Failed(error)) => Err(error),
        }
    }
}

/// A patched text the library's reader refused, in words.
fn refused_patch(refusal: &DoctrineRefusal) -> Error {
    match refusal {
        DoctrineRefusal::File(Refusal::DoctrineNamedOtherwise) => Error::invalid(
            "this patch is not applied: it renames the doctrine, which keeps the name the match \
             recorded it under; `save_doctrine` saves a copy under a new one",
        ),
        DoctrineRefusal::File(_) => Error::invalid(
            "this patch is not applied: the text it leaves is not one doctrine this build reads",
        ),
        DoctrineRefusal::Shape(error) => Error::invalid(said!(
            "this patch is not applied: {}",
            Said::engine_error(error)
        )),
    }
}

/// Refuses a patch whose undo could not be sent back in one message: a
/// `patch_doctrine` request carrying `inverse` as its patch.
fn undo_travels(inverse: &str) -> Result<(), Error> {
    let request = crate::rpc::request_text(
        &Json::Number(u64::MAX.to_string()),
        "patch_doctrine",
        Json::Object(vec![(
            String::from("json_patch"),
            Json::String(inverse.to_owned()),
        )]),
    );
    if crate::frame::travels(request.len()) {
        return Ok(());
    }
    Err(Error::invalid(said!(
        "this patch is not applied: the patch that would undo it could not be issued (its \
         request would be {} bytes, past the {} one message carries)",
        request.len(),
        crate::frame::MAX_MESSAGE_BYTES
    )))
}

/// One `gp.api.v1.StewardDoctrine`, every field written.
fn steward_json(steward: &Steward) -> Result<Json, Error> {
    let checked = &steward.doctrine.checked;
    let rows = pharmakos_plan_core::doctrine::rows(checked);
    let prose: Vec<Json> = rows
        .iter()
        .map(|row| Json::String(row.sentence.as_str().to_owned()))
        .collect();
    let cards = rows
        .iter()
        .enumerate()
        .map(|(line, row)| row_json(checked, row, line))
        .collect::<Result<Vec<Json>, Error>>()?;
    Ok(Json::Object(vec![
        (
            String::from("doctrine_jsonc"),
            Json::String(steward.text.clone()),
        ),
        (
            String::from("doctrine_id"),
            Json::String(steward.doctrine.id.clone()),
        ),
        (
            String::from("title"),
            Json::String(checked.title().to_owned()),
        ),
        (String::from("prose"), Json::Array(prose)),
        (String::from("cards"), Json::Array(cards)),
        (
            String::from("fingerprint"),
            Json::String(pharmakos_sim::hex(steward.doctrine.fingerprint)),
        ),
    ]))
}

/// A line or a span of a row as the wire's `uint32`: a doctrine holds at most
/// 16 cards and a sentence a few hundred characters, so past it is a fault.
fn wire_count(value: usize) -> Result<u32, Error> {
    u32::try_from(value).map_err(|_| {
        Error::internal(said!(
            "a doctrine's row counted {} past what the wire carries",
            value
        ))
    })
}

/// The zero-based index of a one-based place.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a place 0, which the check never
/// gives.
fn index_of(place: usize) -> Result<usize, Error> {
    place
        .checked_sub(1)
        .ok_or_else(|| Error::internal("the doctrine placed a card at 0, and places count from 1"))
}

/// The pointer of the card at `place` in the doctrine's text.
///
/// # Errors
///
/// As [`index_of`].
fn card_pointer(place: Place) -> Result<String, Error> {
    let card = index_of(place.card)?;
    Ok(match place.member {
        Some(member) => format!("/cards/{card}/pool/cards/{}", index_of(member)?),
        None => format!("/cards/{card}"),
    })
}

/// The list the card at `place` stands in, and how many cards it holds.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a member of a card that is no pool:
/// the check lists a pool's members under their pool alone.
fn list_of(
    checked: &pharmakos_proto::doctrine::Checked,
    place: Place,
) -> Result<(String, usize), Error> {
    if place.member.is_none() {
        return Ok((String::from("/cards"), checked.listed().len()));
    }
    let index = index_of(place.card)?;
    match checked.listed().get(index) {
        Some(pharmakos_proto::doctrine::Entry::Pool { cards, .. }) => {
            Ok((format!("/cards/{index}/pool/cards"), cards.len()))
        }
        Some(pharmakos_proto::doctrine::Entry::Play(_)) | None => Err(Error::internal(said!(
            "the doctrine lists a member of its card {}, which is no pool",
            place.card
        ))),
    }
}

/// One `gp.api.v1.StewardCardRow`, on line `line` of the prose.
fn row_json(
    checked: &pharmakos_proto::doctrine::Checked,
    row: &Row,
    line: usize,
) -> Result<Json, Error> {
    let pointer = card_pointer(row.place)?;
    let line_number = wire_count(line)?;
    let number = |value: usize| Json::Number(value.to_string());
    let (list, held) = list_of(checked, row.place)?;
    // A pool's member is placed in its pool, any other card in the doctrine.
    let in_list = match row.place.member {
        Some(member) => member,
        None => row.place.card,
    };
    // A neighbour's pointer by its one-based place, the empty string where
    // there is no card on that side (proto3's absence).
    let neighbour = |at: Option<usize>| -> String {
        match at
            .and_then(|place| place.checked_sub(1))
            .filter(|index| *index < held)
        {
            Some(index) => format!("{list}/{index}"),
            None => String::new(),
        }
    };
    let member = Json::Object(vec![
        (String::from("pointer"), Json::String(pointer.clone())),
        (String::from("list"), Json::String(list.clone())),
        (String::from("line"), number(line)),
        (String::from("place"), number(in_list)),
        (
            String::from("before"),
            Json::String(neighbour(in_list.checked_sub(1))),
        ),
        (
            String::from("after"),
            Json::String(neighbour(in_list.checked_add(1))),
        ),
        (
            String::from("title"),
            Json::String(format!(
                "{}{}{}",
                pharmakos_plan_core::strings::doctrine::CARD,
                row.place,
                pharmakos_plan_core::strings::doctrine::OF_YOUR_STEWARD
            )),
        ),
    ]);
    let off_chip = Chip {
        pointer: format!("{pointer}/off"),
        line: line_number,
        start: 0,
        end: wire_count(row.name_end)?,
        shape: Shape::Choice {
            options: vec![
                Choice::new(
                    "false",
                    pharmakos_plan_core::strings::doctrine::SWITCH_PLAYS,
                ),
                Choice::new("true", pharmakos_plan_core::strings::doctrine::SWITCH_OFF),
            ],
        },
        value_json: String::from(if row.off { "true" } else { "false" }),
        value_text: String::new(),
        outside: false,
        value_title: None,
        // `false` is the proto3 default a file may leave out; an `add` of an
        // object member writes it, or replaces it where it is written.
        pick: if row.off {
            PickOp::Replace
        } else {
            PickOp::Add
        },
    };
    let mut chips = Vec::new();
    if let Some(chosen) = &row.chooser {
        chips.push(super::planning::chip_json(&Chip {
            pointer: format!("{pointer}/play/{}/choose/kind", chosen.play),
            line: line_number,
            start: wire_count(chosen.start)?,
            end: wire_count(chosen.end)?,
            shape: Shape::Choice {
                options: pharmakos_plan_core::doctrine::CHOOSERS
                    .iter()
                    .map(|(_, value, words)| Choice::new(*value, words))
                    .collect(),
            },
            value_json: pharmakos_plan_core::doctrine::chooser_value(chosen.choose).to_owned(),
            value_text: String::new(),
            outside: false,
            value_title: None,
            pick: PickOp::Replace,
        }));
    }
    Ok(Json::Object(vec![
        (String::from("pointer"), Json::String(pointer)),
        (String::from("place"), Json::String(row.place.to_string())),
        (String::from("line"), number(line)),
        (String::from("member"), member),
        (String::from("off"), Json::Bool(row.off)),
        (
            String::from("off_chip"),
            super::planning::chip_json(&off_chip),
        ),
        (String::from("chips"), Json::Array(chips)),
    ]))
}
