// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The player's own Steward's draft, as the editor reads it (M4's `draft2`;
//! `docs/design/s4-plan.md` section 8.6; decisions-log item 290 (3)).
//!
//! Each Lull the seat's own Steward drafts the round, and the gateway files the draft:
//! a whole playbook, and for each part of it the JSON Pointer of the part, the card that
//! wrote it and one sentence of why (`gp.api.v1.GetStewardDraftResponse`). The editor
//! asks for it with `get_steward_draft` as the Lull opens, opens on it unless the player
//! switched that off in the lobby, and draws each part's line as sent. Nothing here reads a
//! value: the playbook goes on screen byte for byte, and the card and the line are drawn as
//! the gateway wrote them. The checks of the drafted text are the gateway's, as they are of
//! any text.
//!
//! The client's refusals here are of the answer's shape, never of a value: an answer with
//! no part, or a part naming no card or giving no line, is not one the gateway files
//! (the schema's comment), so it is refused whole rather than drawn short.

use pharmakos_proto::gp::api::v1::GetStewardDraftResponse;
use pharmakos_proto::json::{self, Json};

use crate::enums;
use crate::error::BridgeError;
use crate::view::split_footer;

/// The gateway's code when the seat's Steward drafted nothing this Lull: the answer of the
/// read, drawn as the Steward's words, never counted as a refused call (as `estimate_route`'s
/// own `NOT_FOUND` is the route's answer).
pub const UNDRAFTED_CODE: &str = "NOT_FOUND";

/// One part of the draft, and the card that wrote it, as sent.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DraftPart {
    /// The part's JSON Pointer in the drafted playbook.
    pub pointer: String,
    /// The card that wrote it, named as the gateway names one (`4, "raid"`).
    pub card: String,
    /// Why, in one sentence, as the editor draws it beside the part.
    pub line: String,
}

/// A draft the gateway filed this Lull.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Drafted {
    /// The whole drafted playbook, JSONC, byte for byte.
    pub playbook_jsonc: String,
    /// The parts, in the order the Steward gave them.
    pub parts: Vec<DraftPart>,
    /// The doctrine the Steward played, as the gateway names it.
    pub doctrine_id: String,
}

/// What the editor knows of this Lull's draft.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum StewardDraft {
    /// Not read this Lull yet: the round's text waits on it.
    #[default]
    Unread,
    /// The Steward drafted the round.
    Drafted(Drafted),
    /// The Steward drafted nothing this Lull: the gateway's sentence, as sent.
    Undrafted(String),
    /// The read did not come: why, as the editor says of any read
    /// ([`crate::editor::ReadFailed`]).
    Failed(crate::editor::ReadFailed),
}

impl StewardDraft {
    /// The name GDScript draws the state by.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Unread => "unread",
            Self::Drafted(_) => "drafted",
            Self::Undrafted(_) => "undrafted",
            Self::Failed(_) => "failed",
        }
    }

    /// Whether the read is settled this Lull, one way or another.
    #[must_use]
    pub const fn settled(&self) -> bool {
        !matches!(self, Self::Unread)
    }
}

/// How each round's Lull opens the editor: the lobby's switch (decisions-log item 290 (3),
/// "with a lobby switch to start blank").
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum RoundOpens {
    /// On the Steward's draft, when it drafted one; otherwise as without it.
    #[default]
    StewardDraft,
    /// Without the Steward's draft: as the editor opened before M4 (round 1 with no text, a
    /// later round on last round's orders, spec section 13's continuity). The draft is still
    /// read, drawn and one click away (Redraft).
    WithoutDraft,
}

/// A `get_steward_draft` result as a [`Drafted`].
///
/// # Errors
///
/// [`BridgeError::Schema`] when the result is not a `gp.api.v1.GetStewardDraftResponse`,
/// or is not one the gateway files: no playbook, no doctrine, no part, or a part naming no
/// card or giving no line.
pub fn drafted_of(result: &Json) -> Result<Drafted, BridgeError> {
    let (answer, _) = split_footer(result);
    let response: GetStewardDraftResponse = json::decode_json(&enums::canonical(
        "gp.api.v1.GetStewardDraftResponse",
        &answer,
    ))?;
    if response.playbook_jsonc.is_empty() {
        return Err(unfiled("/playbook_jsonc", "a draft with no playbook"));
    }
    if response.doctrine_id.is_empty() {
        return Err(unfiled("/doctrine_id", "a draft naming no doctrine"));
    }
    if response.parts.is_empty() {
        return Err(unfiled("/parts", "a draft with no part"));
    }
    let mut parts = Vec::with_capacity(response.parts.len());
    for (index, part) in response.parts.into_iter().enumerate() {
        // A pointer is read as sent: the empty one names the whole playbook (RFC 6901).
        let missing = if part.card.is_empty() {
            Some(("card", "a part naming no card"))
        } else if part.line.is_empty() {
            Some(("line", "a part with no line"))
        } else {
            None
        };
        if let Some((field, message)) = missing {
            return Err(unfiled(&format!("/parts/{index}/{field}"), message));
        }
        parts.push(DraftPart {
            pointer: part.pointer,
            card: part.card,
            line: part.line,
        });
    }
    Ok(Drafted {
        playbook_jsonc: response.playbook_jsonc,
        parts,
        doctrine_id: response.doctrine_id,
    })
}

/// A `get_steward_draft` answer's text (a whole JSON-RPC answer, or its result) read with no
/// gateway behind it, as [`drafted_of`] reads one: what the client check draws.
///
/// # Errors
///
/// As [`drafted_of`], and [`BridgeError::Rpc`] for a refusal in place of an answer.
pub fn drafted_of_text(text: &str) -> Result<Drafted, BridgeError> {
    let frame = json::read(text)?;
    if frame.get("error").is_some() {
        return Err(BridgeError::Rpc(
            "the answer is a refusal, not a draft".to_owned(),
        ));
    }
    match frame.get("result") {
        Some(result) => drafted_of(result),
        None => drafted_of(&frame),
    }
}

fn unfiled(pointer: &str, what: &str) -> BridgeError {
    BridgeError::Schema {
        pointer: pointer.to_owned(),
        message: format!("{what} is not a draft the gateway files"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(parts: &str) -> String {
        format!(
            r#"{{"playbook_jsonc":"{{}}","doctrine_id":"first.watch","parts":{parts},"_status":{{}}}}"#
        )
    }

    #[test]
    fn a_draft_is_read_as_sent() {
        let drafted = drafted_of_text(&answer(
            r#"[{"pointer":"/route/0","card":"4, \"raid\"","line":"B2 is entered."}]"#,
        ))
        .expect("a filed draft");
        assert_eq!(drafted.playbook_jsonc, "{}");
        assert_eq!(drafted.doctrine_id, "first.watch");
        assert_eq!(
            drafted.parts,
            vec![DraftPart {
                pointer: "/route/0".to_owned(),
                card: "4, \"raid\"".to_owned(),
                line: "B2 is entered.".to_owned(),
            }]
        );
    }

    #[test]
    fn a_draft_the_gateway_does_not_file_is_refused_whole() {
        for (parts, at) in [
            ("[]", "/parts"),
            (r#"[{"pointer":"/a","line":"x"}]"#, "/parts/0/card"),
            (r#"[{"pointer":"/a","card":"1"}]"#, "/parts/0/line"),
            (
                r#"[{"pointer":"/a","card":"1","line":"x"},{"pointer":"/b","card":"2"}]"#,
                "/parts/1/line",
            ),
        ] {
            match drafted_of_text(&answer(parts)) {
                Err(BridgeError::Schema { pointer, .. }) => assert_eq!(pointer, at, "{parts}"),
                other => panic!("{parts}: {other:?}"),
            }
        }
        for (text, at) in [
            (
                r#"{"doctrine_id":"d","parts":[{"pointer":"/a","card":"1","line":"x"}]}"#,
                "/playbook_jsonc",
            ),
            (
                r#"{"playbook_jsonc":"{}","parts":[{"pointer":"/a","card":"1","line":"x"}]}"#,
                "/doctrine_id",
            ),
        ] {
            match drafted_of_text(text) {
                Err(BridgeError::Schema { pointer, .. }) => assert_eq!(pointer, at, "{text}"),
                other => panic!("{text}: {other:?}"),
            }
        }
    }

    #[test]
    fn a_part_at_the_whole_playbook_is_read_as_sent() {
        let drafted = drafted_of_text(&answer(r#"[{"pointer":"","card":"1","line":"x"}]"#))
            .expect("the empty pointer names the whole playbook");
        assert_eq!(
            drafted.parts.first().map(|part| part.pointer.as_str()),
            Some("")
        );
    }

    #[test]
    fn a_refusal_is_not_a_draft() {
        assert!(matches!(
            drafted_of_text(r#"{"error":{"code":-32004,"message":"drafted nothing"}}"#),
            Err(BridgeError::Rpc(_))
        ));
    }

    #[test]
    fn a_field_this_build_does_not_know_is_refused() {
        assert!(
            drafted_of_text(&answer(
                r#"[{"pointer":"/a","card":"1","line":"x","weight":3}]"#
            ))
            .is_err()
        );
    }
}
