// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The doctrine each seat's Steward plays (S4's `seat1`, decisions-log item
//! 294; the human seat's, which its Steward advises by, from M4's `draft0`):
//! read once from the shipped library when a match opens, as the config line
//! names it, and recorded with its canonical text and fingerprint in
//! `match.json` and the save, so the bytes a match plays are those it
//! recorded. A resume plays the saved text, never the library's again: a
//! library changed between the two does not change a match already begun.
//!
//! A recorded doctrine is read back through the one check
//! ([`pharmakos_proto::doctrine::check`]) and its fingerprint taken again
//! ([`pharmakos_sim::hash::doctrine_fingerprint`]); a text that is not the
//! doctrine its fingerprint names is refused, never played.

use pharmakos_proto::doctrine::Checked;
use pharmakos_proto::gp::v1::Doctrine;
use pharmakos_proto::said;

use crate::error::Error;

/// One seat's doctrine, as a match plays and records it: a built-in seat's
/// Steward plays the seat by it, and the human seat's advises by it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SeatDoctrine {
    /// The seat.
    pub seat: u8,
    /// Its id, the library file's name less `.jsonc`, as the config line names
    /// it.
    pub id: String,
    /// Its canonical JSON
    /// ([`pharmakos_proto::fingerprint::doctrine_canonical_input`]): what the
    /// match plays and records.
    pub canonical: String,
    /// The fingerprint of [`SeatDoctrine::canonical`].
    pub fingerprint: u64,
    /// The doctrine, checked.
    pub checked: Checked,
}

impl SeatDoctrine {
    /// The doctrine `id` of the shipped library at `library`, for `seat`.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::InvalidArgument`] for a doctrine the library
    /// does not hold or refuses, said with its reason: a lobby named a
    /// doctrine this host cannot seat, and the match does not open.
    pub fn from_library(
        library: &std::path::Path,
        seat: u8,
        id: &str,
    ) -> Result<SeatDoctrine, Error> {
        let read = pharmakos_plan_core::library::doctrine(library, id).map_err(|refused| {
            let reason = pharmakos_proto::scope::wire_name(
                "gp.api.v1.RefusedTemplates.Reason",
                refused.reason().wire().as_str_name(),
            );
            Error::invalid(said!(
                "seat {}'s doctrine `{}` is not one the library seats: {}",
                seat,
                pharmakos_proto::json::grammar::quoted(id),
                pharmakos_proto::json::grammar::quoted(&reason)
            ))
        })?;
        let doctrine: Doctrine =
            pharmakos_proto::json::decode_json(&read.canonical).map_err(|error| {
                Error::internal(said!(
                    "seat {}'s doctrine, read and checked, does not decode again: {}",
                    seat,
                    pharmakos_proto::json::grammar::Said::engine_error(&error)
                ))
            })?;
        let canonical = canonical_text(&doctrine, seat)?;
        let fingerprint = pharmakos_sim::hash::doctrine_fingerprint(canonical.as_bytes());
        Ok(SeatDoctrine {
            seat,
            id: id.to_owned(),
            canonical,
            fingerprint,
            checked: read.checked,
        })
    }

    /// A doctrine a save or `match.json` recorded for `seat`: its text read,
    /// checked, written again and fingerprinted, and held to the recorded id
    /// and fingerprint.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::InvalidArgument`] for a text that does not decode
    /// or that the check refuses, whose id is not the recorded one, that is
    /// not written canonically, or whose fingerprint is not the recorded one.
    pub fn from_record(
        seat: u8,
        id: &str,
        canonical: &str,
        fingerprint: u64,
    ) -> Result<SeatDoctrine, Error> {
        let damaged = |why: pharmakos_proto::json::grammar::Said| {
            Error::invalid(said!(
                "seat {}'s recorded doctrine `{}` is not one this host plays: {}",
                seat,
                pharmakos_proto::json::grammar::quoted(id),
                why
            ))
        };
        let doctrine: Doctrine = pharmakos_proto::json::decode(canonical)
            .map_err(|error| damaged(pharmakos_proto::json::grammar::Said::engine_error(&error)))?;
        let checked = pharmakos_proto::doctrine::check(&doctrine)
            .map_err(|error| damaged(pharmakos_proto::json::grammar::Said::engine_error(&error)))?;
        if checked.id() != id {
            return Err(damaged(said!(
                "its text is the doctrine `{}`",
                pharmakos_proto::json::grammar::quoted(checked.id())
            )));
        }
        if canonical_text(&doctrine, seat)? != canonical {
            return Err(damaged(said!("its text is not written canonically")));
        }
        let taken = pharmakos_sim::hash::doctrine_fingerprint(canonical.as_bytes());
        if taken != fingerprint {
            let recorded = pharmakos_sim::hex(fingerprint);
            let found = pharmakos_sim::hex(taken);
            return Err(damaged(said!(
                "its fingerprint is {}, and its text's is {}",
                pharmakos_proto::json::grammar::quoted(&recorded),
                pharmakos_proto::json::grammar::quoted(&found)
            )));
        }
        Ok(SeatDoctrine {
            seat,
            id: id.to_owned(),
            canonical: canonical.to_owned(),
            fingerprint,
            checked,
        })
    }
}

/// The doctrines the config's `doctrines` name, from the shipped library at
/// `library`, by seat.
///
/// # Errors
///
/// [`crate::error::Code::InvalidArgument`] when a doctrine is named and the
/// host has no library, and as [`SeatDoctrine::from_library`].
pub fn from_library(
    library: Option<&std::path::Path>,
    named: &[(u8, String)],
) -> Result<Vec<SeatDoctrine>, Error> {
    if named.is_empty() {
        return Ok(Vec::new());
    }
    let Some(library) = library else {
        return Err(Error::invalid(
            "the config line names a seat's doctrine, and this host has no library to read it \
             from",
        ));
    };
    named
        .iter()
        .map(|(seat, id)| SeatDoctrine::from_library(library, *seat, id))
        .collect()
}

/// A doctrine's canonical text.
fn canonical_text(doctrine: &Doctrine, seat: u8) -> Result<String, Error> {
    let bytes =
        pharmakos_proto::fingerprint::doctrine_canonical_input(doctrine).map_err(|error| {
            Error::internal(said!(
                "seat {}'s doctrine cannot be written as canonical JSON: {}",
                seat,
                pharmakos_proto::json::grammar::Said::engine_error(&error)
            ))
        })?;
    String::from_utf8(bytes).map_err(|_| {
        Error::internal(said!(
            "seat {}'s doctrine's canonical JSON is not UTF-8",
            seat
        ))
    })
}
