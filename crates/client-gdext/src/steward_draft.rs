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
    /// On the Steward's draft, when it drafted one; otherwise on last round's orders, as the
    /// editor opened before M4 (spec section 13's continuity).
    #[default]
    StewardDraft,
    /// Blank: each round opens with no text. The Steward's draft is still read and drawn, and
    /// it and last round's orders are each one click away (Redraft, Last round's orders).
    Blank,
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

    /// Cases the damage property plays.
    const DAMAGE_CASES: u64 = 4_000;

    /// xorshift64*, std-only and seeded per case (`crates/gateway/tests/last_push.rs`'s).
    struct Rng(u64);

    impl Rng {
        const fn new(case: u64) -> Self {
            Self(case.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03)
        }

        const fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            self.0 = x;
            x.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        fn below(&mut self, bound: usize) -> usize {
            let bound = u64::try_from(bound.max(1)).expect("a small bound");
            usize::try_from(self.next() % bound).expect("below a usize bound")
        }
    }

    fn pick<'a>(items: &[&'a str], rng: &mut Rng) -> &'a str {
        items
            .get(rng.below(items.len()))
            .copied()
            .expect("a pick from a list that is not empty")
    }

    fn nodes(value: &Json) -> usize {
        1 + match value {
            Json::Array(items) => items.iter().map(nodes).sum(),
            Json::Object(entries) => entries.iter().map(|(_, entry)| nodes(entry)).sum(),
            _ => 0,
        }
    }

    /// `value` with its `at`th node (pre-order) damaged one way `rng` picks.
    fn damage(value: &Json, at: &mut usize, rng: &mut Rng) -> Json {
        if *at == 0 {
            *at = usize::MAX;
            return damaged_node(value, rng);
        }
        *at = at.saturating_sub(1);
        match value {
            Json::Array(items) => {
                Json::Array(items.iter().map(|item| damage(item, at, rng)).collect())
            }
            Json::Object(entries) => Json::Object(
                entries
                    .iter()
                    .map(|(key, entry)| (key.clone(), damage(entry, at, rng)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// One node, damaged: replaced by a value of another type, emptied, cut or grown, a
    /// member dropped, renamed or added, a string made long or odd.
    fn damaged_node(value: &Json, rng: &mut Rng) -> Json {
        const STRINGS: [&str; 6] = ["", "\u{0}", "\u{202e}x", "\"", "lull", "NOT_FOUND"];
        const NUMBERS: [&str; 4] = ["0", "-1", "1e400", "18446744073709551616"];
        let long = || Json::String("x".repeat(70_000));
        match (value, rng.below(6)) {
            (_, 0) => Json::Null,
            (_, 1) => Json::Number(pick(&NUMBERS, rng).to_owned()),
            (_, 2) => Json::String(pick(&STRINGS, rng).to_owned()),
            (Json::Array(items), 3) => {
                let mut items = items.clone();
                if items.is_empty() || rng.below(2) == 0 {
                    items.extend(items.clone());
                    items.push(Json::Object(Vec::new()));
                } else {
                    items.truncate(rng.below(items.len()));
                }
                Json::Array(items)
            }
            (Json::Object(entries), 4) => {
                let mut entries = entries.clone();
                match rng.below(3) {
                    0 if !entries.is_empty() => {
                        let at = rng.below(entries.len());
                        entries.remove(at);
                    }
                    1 if !entries.is_empty() => {
                        let at = rng.below(entries.len());
                        if let Some(entry) = entries.get_mut(at) {
                            entry.0.push('_');
                        }
                    }
                    _ => entries.push(("weight".to_owned(), Json::Number("3".to_owned()))),
                }
                Json::Object(entries)
            }
            (Json::String(_), _) => long(),
            (_, _) => Json::Array(vec![value.clone()]),
        }
    }

    /// The decoder of an answer from outside the client, under damage: only the typed error
    /// escapes, never a panic, and what it does read keeps the shape the gateway files: a
    /// playbook, a doctrine and parts each with a card and a line (the global verification
    /// rule for a decoder of outside input).
    #[test]
    fn only_the_typed_error_escapes_the_drafts_decoder() {
        let whole = json::read(&answer(
            r#"[{"pointer":"/route/0","card":"4, \"raid\"","line":"B2 is entered."},{"pointer":"","card":"2","line":"Cover it."}]"#,
        ))
        .expect("a whole answer");
        let mut read = 0_u64;
        let mut refused = 0_u64;
        for case in 0..DAMAGE_CASES {
            let mut rng = Rng::new(case);
            let mut at = rng.below(nodes(&whole));
            let damaged = damage(&whole, &mut at, &mut rng);
            match drafted_of(&damaged) {
                Ok(drafted) => {
                    read += 1;
                    assert!(
                        !drafted.playbook_jsonc.is_empty()
                            && !drafted.doctrine_id.is_empty()
                            && !drafted.parts.is_empty()
                            && drafted
                                .parts
                                .iter()
                                .all(|part| !part.card.is_empty() && !part.line.is_empty()),
                        "case {case}: a draft the gateway does not file was read: {drafted:?}"
                    );
                }
                Err(BridgeError::Schema { .. }) => refused += 1,
                Err(other) => panic!("case {case}: an error of another kind: {other:?}"),
            }
        }
        assert!(read > 0 && refused > 0, "read {read}, refused {refused}");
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
