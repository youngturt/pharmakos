// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A Steward's draft of one round (M4's `draft1`; S4's plan, section 8.6):
//! the whole playbook the seat's own Steward would seal, and the card behind
//! each part of it.
//!
//! The advisor plays the seat's doctrine through the same planner a built-in
//! seat seals by ([`crate::easy`]), at the draft's door: where a built-in seat
//! submits, the advisor verifies at FULL depth, and nothing is sealed, saved
//! or made ready. What comes back is text and plain values, which the gateway
//! checks once more when it is filed.
//!
//! **A part** is one route step a card of the doctrine wrote, found in the
//! drafted text by the label the planner gave it, so a repair that took a
//! step out leaves no part behind for it: each Spire's, the Sentry's, the
//! post's, each goal a walk funded, the guns' and the network's. The core's
//! dig depth is the engine's and the template's own steps are the library's;
//! no card wrote them, so they are no part.
//!
//! **Each part's line is written into the text as a comment** above its step,
//! `// <card>: <line>`, so a file the player saves keeps it (S4's plan, the
//! `draft1` row). A comment changes no value: the parts' pointers name the
//! same nodes in the text with its comments as without.

use pharmakos_proto::json::Json;

use crate::wire::strip_comments;

/// A Steward's draft of one round.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Draft {
    /// The drafted playbook, JSONC, each part's line a comment above it.
    pub playbook_jsonc: String,
    /// Each part a card wrote, in route order.
    pub parts: Vec<DraftPart>,
    /// The id of the doctrine the Steward played.
    pub doctrine_id: String,
}

/// One part of a Steward's draft.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DraftPart {
    /// The part's JSON Pointer in the draft's playbook: a route step,
    /// `/declarative/route/<n>`.
    pub pointer: String,
    /// The card that wrote it, by its name (`2.4, "cover seams"`).
    pub card: String,
    /// Why, in one sentence of English.
    pub line: String,
}

/// One step a card wrote, by its label, as the planner names it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Written {
    /// The step's label.
    pub(crate) label: String,
    /// The card's name.
    pub(crate) card: String,
    /// Why, in one sentence.
    pub(crate) line: String,
}

/// What a seat's own Steward made of its round (M4's `draft1`): one of
/// three, so an advice never both carries a draft and says it could not
/// make one.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Drafting {
    /// No draft: the advice drafts nothing (the seat has no Steward of its
    /// own), the round composed nothing of its own, or no card wrote a step.
    #[default]
    Nothing,
    /// The round the Steward drafted.
    Drafted(Draft),
    /// Why the round could not be drafted.
    Undrafted(Undrafted),
}

/// Why a round its planner took was not drafted: each a fault in the
/// planner's own text, an answer of the gateway's that verified, so none is
/// expected; each is said rather than read as a round with no draft.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Undrafted {
    /// The drafted text does not read as JSON once its comments are gone.
    Unread,
    /// It carries no `/declarative/route` array.
    NoRoute,
    /// No step of its route carries a label a card wrote, though the round
    /// says cards wrote steps of it.
    NoParts,
    /// A part's step was not found by the scan that places its comment.
    Unplaced,
    /// A step's claim names no card for its kind.
    NoCard,
    /// A call the draft needed was refused for a reason no round plans for
    /// (a rate, a size, a phase, the gateway's own fault, an answer that did
    /// not read), so its own plan was never taken
    /// ([`crate::wire::EXPECTED_CODES`]).
    Refused(crate::Refused),
}

/// `text` drafted: each route step whose label one of `written` names is a
/// part, in route order, each of `written` used at most once (the first step
/// that carries its label), and each part's line is written as a `//`
/// comment on a line of its own above its step, at that step's indentation.
///
/// # Errors
///
/// The [`Undrafted`] fault that kept it from being drafted.
pub(crate) fn drafted(
    text: &str,
    written: &[Written],
) -> Result<(String, Vec<DraftPart>), Undrafted> {
    let body = pharmakos_proto::json::read(&strip_comments(text)).map_err(|_| Undrafted::Unread)?;
    let Some(Json::Array(route)) = body
        .get("declarative")
        .and_then(|declarative| declarative.get("route"))
    else {
        return Err(Undrafted::NoRoute);
    };
    let mut used = vec![false; written.len()];
    let mut parts: Vec<(usize, DraftPart)> = Vec::new();
    for (index, step) in route.iter().enumerate() {
        let Some(Json::String(label)) = step.get("label") else {
            continue;
        };
        let found = written
            .iter()
            .zip(used.iter_mut())
            .find(|(by, taken)| !**taken && by.label == *label);
        if let Some((by, taken)) = found {
            *taken = true;
            parts.push((
                index,
                DraftPart {
                    pointer: format!("/declarative/route/{index}"),
                    // On one line here, so the part the gateway files is
                    // the comment's own words.
                    card: one_line(&by.card),
                    line: one_line(&by.line),
                },
            ));
        }
    }
    if parts.is_empty() {
        return Err(Undrafted::NoParts);
    }
    let commented = with_comments(text, &parts).ok_or(Undrafted::Unplaced)?;
    Ok((commented, parts.into_iter().map(|(_, part)| part).collect()))
}

/// `text` with each part's line written as a comment above its step, the
/// step named by its index in the route. `None` when a step is not found.
///
/// A step that shares its line with what stands before it (a route the
/// operator wrote whole is one compact line) is moved to a line of its own
/// first, so every comment has one too.
fn with_comments(text: &str, parts: &[(usize, DraftPart)]) -> Option<String> {
    let starts = route_starts(text)?;
    let mut at: Vec<(usize, String)> = Vec::with_capacity(parts.len());
    for (index, part) in parts {
        let offset = starts.iter().find(|(n, _)| n == index)?.1;
        let line_start = match text.get(..offset)?.rfind('\n') {
            Some(newline) => newline.checked_add(1)?,
            None => 0,
        };
        let indent: String = text
            .get(line_start..)?
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        // The text's own line ending, so a CRLF file stays one.
        let ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let shares_its_line = !text.get(line_start..offset)?.trim().is_empty();
        let own_line = if shares_its_line {
            format!("{ending}{indent}")
        } else {
            String::new()
        };
        at.push((
            offset,
            format!("{own_line}// {}: {}{ending}{indent}", part.card, part.line),
        ));
    }
    // From the end, so each offset still names the text it was read from.
    at.sort_by_key(|(offset, _)| std::cmp::Reverse(*offset));
    let mut out = text.to_owned();
    for (offset, comment) in at {
        out.insert_str(offset, &comment);
    }
    Some(out)
}

/// `said` on one line: every control character and every character the
/// quoting rule escapes ([`pharmakos_proto::json::grammar::hidden`]: line and
/// paragraph separators among them, each of which would end a `//` comment
/// or start a line a reader takes for another), put as a space. The gateway
/// files no part whose line holds one.
fn one_line(said: &str) -> String {
    said.chars()
        .map(|c| {
            if c.is_control() || pharmakos_proto::json::grammar::hidden(c) {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// Where a container in the text's structure is, as the scan reads it.
enum Frame {
    /// An object, and the member it is in: its key, once read, and whether
    /// the next string is a key.
    Object { key: Option<String>, want_key: bool },
    /// An array, and the element it is in.
    Array { index: usize },
}

/// The byte offset of each element of `/declarative/route` that is an
/// object, with its index: a scan of the JSONC text that skips strings and
/// comments and keeps the path it stands at. It reads only the planner's own
/// text, an answer of the gateway's `patch_plan` or `instantiate_template`,
/// to place comments, and judges nothing.
///
/// `None` past `usize`'s count of elements, which no text holds.
fn route_starts(text: &str) -> Option<Vec<(usize, usize)>> {
    let mut starts = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => {
                let begin = at.checked_add(1)?;
                let mut end = text.len();
                while let Some((inner, d)) = chars.next() {
                    if d == '\\' {
                        let _ = chars.next();
                    } else if d == '"' {
                        end = inner;
                        break;
                    }
                }
                if let Some(Frame::Object { key, want_key }) = stack.last_mut()
                    && *want_key
                {
                    *key = text.get(begin..end).map(str::to_owned);
                    *want_key = false;
                }
            }
            '/' if chars.peek().is_some_and(|(_, d)| *d == '/') => {
                for (_, d) in chars.by_ref() {
                    if d == '\n' {
                        break;
                    }
                }
            }
            '/' if chars.peek().is_some_and(|(_, d)| *d == '*') => {
                let _ = chars.next();
                let mut last = ' ';
                for (_, d) in chars.by_ref() {
                    if last == '*' && d == '/' {
                        break;
                    }
                    last = d;
                }
            }
            '{' => {
                if let [
                    Frame::Object {
                        key: Some(outer), ..
                    },
                    Frame::Object {
                        key: Some(inner), ..
                    },
                    Frame::Array { index },
                ] = stack.as_slice()
                    && outer == "declarative"
                    && inner == "route"
                {
                    starts.push((*index, at));
                }
                stack.push(Frame::Object {
                    key: None,
                    want_key: true,
                });
            }
            '[' => stack.push(Frame::Array { index: 0 }),
            '}' | ']' => {
                let _ = stack.pop();
            }
            ',' => match stack.last_mut() {
                Some(Frame::Object { want_key, .. }) => *want_key = true,
                Some(Frame::Array { index }) => *index = index.checked_add(1)?,
                None => {}
            },
            _ => {}
        }
    }
    Some(starts)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "{\n  // a playbook\n  \"meta\": {\"note\": \"a [ { , \\\" ]\"},\n  \"declarative\": {\n    \"route\": [{\"label\":\"deepen_core\",\"hold\":{\"ms\":1}},\n      /* a step */ {\"label\": \"place_power\", \"hold\": {\"ms\": 2}},\n      {\"label\": \"hold\", \"hold\": {\"ms\": 3}}\n    ]\n  }\n}\n";

    fn written(label: &str, card: &str) -> Written {
        Written {
            label: label.to_owned(),
            card: card.to_owned(),
            line: format!("Why {label}."),
        }
    }

    #[test]
    fn each_written_step_is_a_part_at_its_route_index() {
        let (_, parts) = drafted(
            TEXT,
            &[
                written("place_power", "2.5, \"cover vents\""),
                written("gone", "1"),
            ],
        )
        .expect("the text drafts");
        assert_eq!(
            parts,
            vec![DraftPart {
                pointer: String::from("/declarative/route/1"),
                card: String::from("2.5, \"cover vents\""),
                line: String::from("Why place_power."),
            }]
        );
    }

    #[test]
    fn a_comment_goes_above_each_part_and_changes_no_value() {
        let by = [
            written("deepen_core", "1, \"the Spire\""),
            written("hold", "3"),
        ];
        let (commented, parts) = drafted(TEXT, &by).expect("the text drafts");
        assert!(commented.contains(
            "[\n    // 1, \"the Spire\": Why deepen_core.\n    {\"label\":\"deepen_core\""
        ));
        assert!(commented.contains("      // 3: Why hold.\n      {\"label\": \"hold\""));
        let read = |text: &str| pharmakos_proto::json::read(&strip_comments(text)).expect("reads");
        assert_eq!(read(&commented), read(TEXT));
        // The parts read again from the commented text are the same parts.
        assert_eq!(drafted(&commented, &by).expect("drafts").1, parts);
    }

    #[test]
    fn a_draft_that_cannot_be_made_says_why() {
        assert_eq!(drafted("{", &[]), Err(Undrafted::Unread));
        assert_eq!(drafted("{}", &[]), Err(Undrafted::NoRoute));
        assert_eq!(
            drafted(TEXT, &[written("gone", "1")]),
            Err(Undrafted::NoParts)
        );
    }

    #[test]
    fn a_line_is_written_on_one_line() {
        assert_eq!(one_line("a\nb\r\u{2028}c\u{0}"), "a b  c ");
    }

    #[test]
    fn a_route_step_is_found_past_strings_and_comments_that_look_like_structure() {
        assert_eq!(
            route_starts(TEXT)
                .expect("the scan counts")
                .into_iter()
                .map(|(index, _)| index)
                .collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
    }
}
