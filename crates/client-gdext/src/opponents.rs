// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The lobby's opponents (S4's `seat1b`, decisions-log item 295): the shipped
//! doctrines `gamectl doctrines` prints, read as sent. The lobby offers each
//! at its built-in seats beside Easy's own, and "Open" draws its cards as the
//! sentences sent; which doctrine plays, and what it does, is the host's.
//!
//! The listing is a `gp.api.v1.GetVocabularyResponse` whose `doctrines` and
//! `doctrines_refused` alone are set: the same summaries the gateway's
//! vocabulary sends, decoded by the same codec. The client refuses only a
//! listing whose shape it cannot draw as sent: one that is not that message,
//! a doctrine with no id, or two doctrines under one id; a refused-files
//! entry is read as the template list reads one ([`crate::wizard`]).

use pharmakos_proto::gp::api::v1::GetVocabularyResponse;
use pharmakos_proto::json;

use crate::error::BridgeError;
use crate::wizard::RefusedRow;

/// One shipped doctrine, as sent.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Opponent {
    /// Its id, which the config line names it by.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Its note, in its author's words.
    pub note: String,
    /// Its cards, one sentence a card, as sent.
    pub cards: Vec<String>,
}

/// The listing: the doctrines in the order sent, and the files left out.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Opponents {
    /// The shipped doctrines.
    pub doctrines: Vec<Opponent>,
    /// The doctrine files the listing left out, by reason and count.
    pub refused: Vec<RefusedRow>,
}

/// `gamectl doctrines`' output, as the lobby draws it.
///
/// # Errors
///
/// [`BridgeError::Schema`] for text that is not the listing, a doctrine with
/// no id, two doctrines under one id, or a refused entry this client cannot
/// read; the JSON reader's own refusal for text that is not JSON.
pub fn opponents_of_text(text: &str) -> Result<Opponents, BridgeError> {
    let listing: GetVocabularyResponse = json::decode_json(&json::read(text)?)?;
    let refused = crate::wizard::refused_of(&listing.doctrines_refused)?;
    let mut doctrines: Vec<Opponent> = Vec::with_capacity(listing.doctrines.len());
    for (index, summary) in listing.doctrines.into_iter().enumerate() {
        if summary.id.is_empty() {
            return Err(schema(
                &format!("/doctrines/{index}/id"),
                "a doctrine is listed with no id, and the lobby cannot name it",
            ));
        }
        if doctrines.iter().any(|known| known.id == summary.id) {
            return Err(schema(
                &format!("/doctrines/{index}/id"),
                "two doctrines are listed under one id",
            ));
        }
        doctrines.push(Opponent {
            id: summary.id,
            title: summary.title,
            note: summary.note,
            cards: summary.cards,
        });
    }
    Ok(Opponents { doctrines, refused })
}

/// A listing this client cannot draw as sent: a schema refusal at `pointer`.
fn schema(pointer: &str, message: &str) -> BridgeError {
    BridgeError::Schema {
        pointer: pointer.to_owned(),
        message: message.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = r#"{
      "doctrines": [
        {"id": "easy", "title": "Easy", "note": "A note.", "cards": ["1, \"the Spire\": queue the Resonance Spire at the core."]},
        {"id": "bastion", "title": "Bastion", "cards": []}
      ],
      "doctrinesRefused": [{"reason": "NOT_A_DOCTRINE", "count": 1}]
    }"#;

    #[test]
    fn a_listing_is_read_as_sent() {
        let read = opponents_of_text(LISTING).expect("a listing");
        assert_eq!(
            read.doctrines
                .iter()
                .map(|doctrine| doctrine.id.as_str())
                .collect::<Vec<_>>(),
            ["easy", "bastion"]
        );
        let (Some(easy), Some(bastion)) = (read.doctrines.first(), read.doctrines.get(1)) else {
            panic!("two doctrines");
        };
        assert_eq!(easy.title, "Easy");
        assert_eq!(easy.note, "A note.");
        assert_eq!(
            easy.cards,
            ["1, \"the Spire\": queue the Resonance Spire at the core."]
        );
        assert_eq!(bastion.note, "", "an empty note, as sent");
        assert_eq!(read.refused.len(), 1);
    }

    /// `gamectl doctrines`' committed output, which its own test writes and
    /// holds (`crates/gamectl/tests/docs.rs`), reads as the lobby draws it:
    /// the two never drift.
    #[test]
    fn gamectls_own_listing_reads() {
        const COMMITTED: &str =
            include_str!("../../../tests/golden/docs/doctrines/expected.listing.json");
        let read = opponents_of_text(COMMITTED).expect("gamectl's listing");
        let easy = read
            .doctrines
            .iter()
            .find(|doctrine| doctrine.id == "easy")
            .expect("Easy's doctrine");
        assert_eq!(easy.title, "Easy");
        assert_eq!(
            easy.cards.first().map(String::as_str),
            Some("1, \"the Spire\": queue the Resonance Spire at the core.")
        );
    }

    /// The refused files under the field's own name, as `gamectl doctrines`
    /// writes it, and its upper-case reason.
    #[test]
    fn the_refused_files_read_under_the_fields_own_name() {
        let read = opponents_of_text(
            r#"{"doctrines": [], "doctrines_refused": [{"reason": "OVER_THE_COUNT", "count": 2}]}"#,
        )
        .expect("a listing");
        assert_eq!(read.refused.len(), 1);
        assert_eq!(read.refused.first().map(|row| row.count), Some(2));
    }

    #[test]
    fn a_listing_the_lobby_cannot_draw_is_refused() {
        for (text, at) in [
            (r#"{"doctrines": [{"title": "No id"}]}"#, "/doctrines/0/id"),
            (
                r#"{"doctrines": [{"id": "a"}, {"id": "a"}]}"#,
                "/doctrines/1/id",
            ),
        ] {
            match opponents_of_text(text) {
                Err(BridgeError::Schema { pointer, .. }) => assert_eq!(pointer, at, "{text}"),
                other => panic!("{text}: {other:?}"),
            }
        }
        assert!(opponents_of_text("not JSON").is_err());
        assert!(opponents_of_text(r#"{"doctrines": 7}"#).is_err());
    }
}
