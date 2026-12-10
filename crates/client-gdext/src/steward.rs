// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The player's own Steward in the rule list (M4's `stew1`; `docs/design/s4-plan.md` section
//! 8.6; decisions-log items 313 and 318).
//!
//! The gateway holds the seat's own Steward: the doctrine it advises by, as the player left it
//! (`get_steward`). Each card is one row, its sentence in the player's words and its chips at
//! the spans the gateway placed: the switch (`off_chip`, plays or switched off) and, on a lone
//! card that names a chooser, the chooser (`StewardCardRow.chips`). Each card is also a member
//! of its list, the doctrine's cards or its pool's, with the `before` and `after` the gateway
//! sent, so Earlier, Later, Copy and Remove compose one JSON Patch from a click, as a rote
//! card's do (decisions-log item 255). The patched doctrine, whether the doctrine may be left
//! that way, and the patch that undoes it are `patch_doctrine`'s answer; saving a copy under a
//! name is `save_doctrine`'s.
//!
//! **Nothing here reads a doctrine.** The client parses no card, composes no pointer of its
//! own and checks nothing a doctrine says: the doctrine's one check is
//! `pharmakos_proto::doctrine::check`, which the gateway runs on every patch. The client's
//! refusals here are of the answer's shape, never of a value: a card standing outside the
//! prose, a member naming another card or another line, a card with no switch, a switch or a
//! chooser that is not a choice, or a doctrine with no fingerprint is not one the gateway
//! sends, so the answer is refused whole rather than drawn wrong.

use pharmakos_proto::gp::api::v1::{
    GetStewardResponse, PatchDoctrineResponse, SaveDoctrineResponse, StewardDoctrine,
};
use pharmakos_proto::json::{self, Json};

use crate::enums;
use crate::error::BridgeError;
use crate::rule_list::{self, ChipEditor, RuleChip, RuleMember, Segment, SlotOp};
use crate::view::split_footer;

/// One card of the Steward, as the rule list draws it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StewardCard {
    /// Its JSON Pointer in the doctrine, as sent.
    pub pointer: String,
    /// Its place as the player reads it ("4", or a pool's card "2.1"), as sent.
    pub place: String,
    /// The line of the prose that is its sentence.
    pub line: usize,
    /// The card as a member of its list, as sent: what Earlier, Later, Copy and Remove name.
    pub member: RuleMember,
    /// Whether it is switched off now, as sent.
    pub off: bool,
    /// Its switch, by its index in [`StewardList::chips`].
    pub off_chip: usize,
    /// Its other choices (a lone card's chooser), each by its index in [`StewardList::chips`].
    pub chips: Vec<usize>,
}

/// The seat's own Steward, as `get_steward` or `patch_doctrine` answered.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StewardList {
    /// The doctrine's text, JSONC, as sent: what the pointers name.
    pub doctrine_jsonc: String,
    /// Its id, the name the match recorded it under, as sent.
    pub doctrine_id: String,
    /// Its title, as sent.
    pub title: String,
    /// Its fingerprint, as sent: what a patch is made against.
    pub fingerprint: String,
    /// The prose, one line a card, as sent.
    pub lines: Vec<String>,
    /// Each line cut at the chips on it.
    pub segments: Vec<Vec<Segment>>,
    /// Every chip, the switches and the choosers, in the order the rows list them.
    pub chips: Vec<RuleChip>,
    /// The cards, in the order the answer lists them.
    pub cards: Vec<StewardCard>,
}

/// A `get_steward` answer as the Steward's rule list.
///
/// # Errors
///
/// [`BridgeError::Schema`] when the answer is not a `GetStewardResponse`, and
/// [`BridgeError::Rpc`] for an answer of a shape the gateway does not send ([`steward_of`]).
pub fn steward_list_of(result: &Json) -> Result<StewardList, BridgeError> {
    let (answer, _) = split_footer(result);
    let canonical = enums::canonical("gp.api.v1.GetStewardResponse", &answer);
    let response: GetStewardResponse = json::decode_json(&canonical)?;
    steward_of(response.steward)
}

/// A `patch_doctrine` answer: the Steward as the patch left it, and the patch that undoes it.
///
/// # Errors
///
/// As [`steward_list_of`], and [`BridgeError::Rpc`] for an answer with no undoing patch.
pub fn patched_of(result: &Json) -> Result<(StewardList, String), BridgeError> {
    let (answer, _) = split_footer(result);
    let canonical = enums::canonical("gp.api.v1.PatchDoctrineResponse", &answer);
    let response: PatchDoctrineResponse = json::decode_json(&canonical)?;
    if response.inverse_json_patch.is_empty() {
        return Err(BridgeError::Rpc(
            "a patch of the Steward came back with no patch that undoes it".to_owned(),
        ));
    }
    Ok((steward_of(response.steward)?, response.inverse_json_patch))
}

/// A `save_doctrine` answer: the name the doctrine was saved under, as sent.
///
/// # Errors
///
/// [`BridgeError::Schema`] when the answer is not a `SaveDoctrineResponse`, and
/// [`BridgeError::Rpc`] for one that names no doctrine.
pub fn saved_of(result: &Json) -> Result<String, BridgeError> {
    let (answer, _) = split_footer(result);
    let canonical = enums::canonical("gp.api.v1.SaveDoctrineResponse", &answer);
    let response: SaveDoctrineResponse = json::decode_json(&canonical)?;
    if response.doctrine_id.is_empty() {
        return Err(BridgeError::Rpc(
            "a saved doctrine came back with no name".to_owned(),
        ));
    }
    Ok(response.doctrine_id)
}

/// The Steward's rule list from one answer's text: a whole JSON-RPC answer, or its result.
///
/// # Errors
///
/// [`BridgeError::Schema`] for text that is not JSON, [`BridgeError::Rpc`] for a refusal, and
/// whatever [`steward_list_of`] refuses.
pub fn steward_list_of_text(text: &str) -> Result<StewardList, BridgeError> {
    let frame = json::read(text)?;
    if frame.get("error").is_some() {
        return Err(BridgeError::Rpc(
            "the Steward's read was refused".to_owned(),
        ));
    }
    match frame.get("result") {
        Some(result) => steward_list_of(result),
        None => steward_list_of(&frame),
    }
}

/// One `StewardDoctrine` as the rule list holds it.
fn steward_of(steward: Option<StewardDoctrine>) -> Result<StewardList, BridgeError> {
    let steward =
        steward.ok_or_else(|| BridgeError::Rpc("the answer holds no Steward".to_owned()))?;
    if steward.fingerprint.is_empty() {
        return Err(BridgeError::Rpc(
            "the Steward came with no fingerprint, so no patch could name it".to_owned(),
        ));
    }
    let lines = steward.prose;
    let mut chips = Vec::new();
    let mut cards = Vec::with_capacity(steward.cards.len());
    // One row a line of the prose, in its order (`StewardDoctrine.cards`), so no line goes
    // undrawn and no two cards share one.
    if steward.cards.len() != lines.len() {
        return Err(BridgeError::Rpc(format!(
            "the Steward came with {} cards for {} lines",
            steward.cards.len(),
            lines.len()
        )));
    }
    for (number, row) in steward.cards.iter().enumerate() {
        let line = rule_list::index(row.line, "a card's line")?;
        if line != number {
            return Err(BridgeError::Rpc(format!(
                "the card {} stands on line {line}, not its own {number}",
                row.pointer
            )));
        }
        let member = row.member.as_ref().ok_or_else(|| {
            BridgeError::Rpc(format!("the card {} is no member of a list", row.pointer))
        })?;
        if member.pointer != row.pointer
            || rule_list::index(member.line, "a member's line")? != line
        {
            return Err(BridgeError::Rpc(format!(
                "the card {} names the member {} on line {}",
                row.pointer, member.pointer, member.line
            )));
        }
        let off_chip = row
            .off_chip
            .as_ref()
            .ok_or_else(|| BridgeError::Rpc(format!("the card {} has no switch", row.pointer)))?;
        let off_chip = choice_on(off_chip, line, &lines, &mut chips)?;
        let mut own = Vec::with_capacity(row.chips.len());
        for chip in &row.chips {
            own.push(choice_on(chip, line, &lines, &mut chips)?);
        }
        cards.push(StewardCard {
            pointer: row.pointer.clone(),
            place: row.place.clone(),
            line,
            member: RuleMember {
                pointer: member.pointer.clone(),
                list: member.list.clone(),
                line,
                place: member.place,
                before: member.before.clone(),
                after: member.after.clone(),
                title: member.title.clone(),
                rule: number,
            },
            off: row.off,
            off_chip,
            chips: own,
        });
    }
    let segments = rule_list::cut(&lines, &chips)?;
    Ok(StewardList {
        doctrine_jsonc: steward.doctrine_jsonc,
        doctrine_id: steward.doctrine_id,
        title: steward.title,
        fingerprint: steward.fingerprint,
        lines,
        segments,
        chips,
        cards,
    })
}

/// A card's chip, kept in `chips`, and its index there: a choice on the card's own line.
fn choice_on(
    chip: &pharmakos_proto::gp::api::v1::Chip,
    line: usize,
    lines: &[String],
    chips: &mut Vec<RuleChip>,
) -> Result<usize, BridgeError> {
    let read = rule_list::rule_chip(chip, lines)?;
    if read.line != line {
        return Err(BridgeError::Rpc(format!(
            "the chip {} stands on line {}, not its card's {line}",
            read.pointer, read.line
        )));
    }
    if !matches!(read.editor, ChipEditor::Choice { .. }) {
        return Err(BridgeError::Rpc(format!(
            "the chip {} is no choice",
            read.pointer
        )));
    }
    // A Steward's chip always names its op (`Chip.pick_op`), so a click can always be sent.
    if read.op == SlotOp::None {
        return Err(BridgeError::Rpc(format!(
            "the chip {} names no op",
            read.pointer
        )));
    }
    let at = chips.len();
    chips.push(read);
    Ok(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `get_steward`'s answer for a seat advised by First Watch, with a lone card that chooses
    /// and a card switched off: the gateway's golden, which the client check draws too.
    const ANSWER: &str = include_str!("../../../godot/fixtures/own_steward.json");

    /// The answer's `result`, as the editor is handed it.
    fn answer() -> Json {
        json::read(ANSWER)
            .expect("JSON")
            .get("result")
            .cloned()
            .expect("a result")
    }

    /// The member `key` of an object.
    fn member<'a>(value: &'a mut Json, key: &str) -> &'a mut Json {
        match value {
            Json::Object(entries) => entries
                .iter_mut()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value)
                .expect("the member"),
            other => panic!("no object: {other:?}"),
        }
    }

    /// The item `index` of an array.
    fn item(value: &mut Json, index: usize) -> &mut Json {
        match value {
            Json::Array(items) => items.get_mut(index).expect("the item"),
            other => panic!("no array: {other:?}"),
        }
    }

    /// A change to an answer, and what it makes of it.
    type Bend = (&'static str, fn(&mut Json));

    /// The answer's card `index`.
    fn card(answer: &mut Json, index: usize) -> &mut Json {
        item(member(member(answer, "steward"), "cards"), index)
    }

    #[test]
    fn a_steward_is_read_as_sent() {
        let list = steward_list_of(&answer()).expect("a Steward");
        assert_eq!(list.doctrine_id, "first.watch");
        assert_eq!(list.title, "First Watch");
        assert_eq!(list.cards.len(), list.lines.len());
        let first = list.cards.first().expect("a first card");
        assert_eq!(first.member.after, "/cards/1");
        assert!(!first.off);
        assert!(first.chips.is_empty());
        assert_eq!(
            list.chips
                .get(first.off_chip)
                .map(|chip| chip.pointer.as_str()),
            Some("/cards/0/off")
        );
        assert_eq!(
            list.segments
                .first()
                .and_then(|line| line.first())
                .and_then(|run| run.chip),
            Some(first.off_chip)
        );
        assert!(
            list.cards
                .iter()
                .any(|card| card.pointer == "/cards/3" && card.off)
        );
        let chooser = list
            .cards
            .iter()
            .find(|card| card.pointer == "/cards/4")
            .and_then(|card| card.chips.first())
            .and_then(|chip| list.chips.get(*chip))
            .expect("the lone card's chooser");
        assert_eq!(chooser.pointer, "/cards/4/play/cover_seam/choose/kind");
        assert_eq!(chooser.op, SlotOp::Replace);
    }

    #[test]
    fn an_answer_of_a_shape_the_gateway_does_not_send_is_refused_whole() {
        let bends: [Bend; 7] = [
            ("no fingerprint", |answer| {
                *member(member(answer, "steward"), "fingerprint") = Json::String(String::new());
            }),
            ("a card off its own line", |answer| {
                *member(card(answer, 1), "line") = Json::Number("2".to_owned());
            }),
            ("a member that is not its card's", |answer| {
                *member(member(card(answer, 1), "member"), "pointer") =
                    Json::String("/cards/0".to_owned());
            }),
            ("a card with no switch", |answer| {
                if let Json::Object(entries) = card(answer, 1) {
                    entries.retain(|(name, _)| name != "off_chip");
                }
            }),
            ("a chooser that is not a choice", |answer| {
                let chooser = item(member(card(answer, 10), "chips"), 0);
                *member(chooser, "shape") = json::read(r#"{"integer":{}}"#).expect("JSON");
            }),
            ("a chooser that names no op", |answer| {
                let chooser = item(member(card(answer, 10), "chips"), 0);
                *member(chooser, "pick_op") = Json::String("unspecified".to_owned());
            }),
            ("a line with no card", |answer| {
                if let Json::Array(cards) = member(member(answer, "steward"), "cards") {
                    cards.pop();
                }
            }),
        ];
        for (what, bend) in bends {
            let mut bent = answer();
            bend(&mut bent);
            let refused = steward_list_of(&bent);
            assert!(
                matches!(refused, Err(BridgeError::Rpc(_))),
                "{what}: {refused:?}"
            );
        }
    }

    #[test]
    fn a_patch_with_no_undoing_patch_is_refused() {
        let mut with = answer();
        if let Json::Object(entries) = &mut with {
            entries.push((
                "inverse_json_patch".to_owned(),
                Json::String("[]".to_owned()),
            ));
        }
        assert!(patched_of(&with).is_ok());
        assert!(patched_of(&answer()).is_err());
    }
}
