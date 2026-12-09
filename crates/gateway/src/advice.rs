// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the built-in operator advises a seat it does not play, in plain
//! gateway types.
//!
//! Spec section 14 gives the built-in operator three jobs, and two of them
//! reach a seat a person plays: it files **the safe playbook** when that seat
//! seals nothing verified before the Lull ends, and its suggestion pre-fills
//! the editor's **template wizard** (spec section 13). Decisions-log item 111
//! (decisions C2 and C5) puts both behind one seam, [`crate::serve::Advisor`]:
//! at the start of every Lull the host asks the operator for an [`Advice`] for
//! each seat it does not play, through that seat's own in-process token, and
//! files what comes back with
//! [`crate::surface::Surface::file_advice`] -- a **host-side** call that no
//! method handler reaches (`tests/confinement.rs`).
//!
//! The types here are the whole of what crosses: text and plain values, no
//! token, no surface and no `pharmakos-sim` type, so the operator's crate
//! never names one (AGENTS.md section 3 rule 3).
//!
//! # What the gateway does with it
//!
//! * The safe playbook is **verified FULL and compiled when it is filed**,
//!   against the frozen snapshot the whole Lull plans against. One that does
//!   not qualify, or will not compile, is replaced by the gateway's fallback
//!   ([`crate::host::safe_playbook`]) with an audit line saying so -- never
//!   silently. `get_safe_plan` answers what would be filed, and
//!   [`crate::surface::Surface::begin_push`] files it.
//! * The suggestions are stored per seat and answered only to that seat, by
//!   `instantiate_template{suggested: true}`, and the one the operator says
//!   to start with is marked on that seat's `list_templates` in a Probation
//!   match's first Lull ([`Advice::start_here`]; S3's plan, E25).
//! * The Steward's draft ([`Advice::draft`]) is kept only when each of its
//!   parts' pointers names a part of it, and answered to that seat alone by
//!   `get_steward_draft`; one that fails is dropped with a `file advice
//!   draft` audit line, never shown half-checked, and a round the operator
//!   says it could not draft ([`Advice::undrafted`]) leaves the same line.
//! * All of it is the **round's**: a Lull opening forgets the last one.

/// One suggested value for one declared template parameter.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SuggestedValue {
    /// The `gp.v1.TemplateParameter` pointer it fills.
    pub pointer: String,
    /// The JSON to put there, as text.
    pub value: String,
}

/// The operator's suggestion for one template.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Suggestion {
    /// Which template: a file stem in the library, as `list_templates`
    /// answers it.
    pub template_id: String,
    /// The values it would fill in. A pointer the template does not declare
    /// is not applied (`pharmakos_plan_core::library::instantiate`).
    pub parameters: Vec<SuggestedValue>,
    /// Why, in one sentence of English (spec section 13's "why" note).
    pub why: String,
    /// The card of the advising Steward's doctrine the suggestion came from,
    /// by its name (`2.4, "cover seams"`), as
    /// `InstantiateTemplateResponse.why_card` sends it. Empty for a
    /// suggestion no card gave.
    pub why_card: String,
}

/// What the operator advises one seat for one round.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Advice {
    /// The seat's own safe playbook, JSONC (spec section 14).
    pub safe_playbook_jsonc: String,
    /// One suggestion per template it has one for, in any order.
    pub suggestions: Vec<Suggestion>,
    /// The template the operator says a newcomer starts with, and why: the
    /// guided first pick (spec section 13; S3's plan, decision 5 and E25). It
    /// names a template it has a suggestion for, or nothing. In a Probation
    /// match's first Lull `list_templates` marks it for the seat it was filed
    /// for, with its reason.
    pub start_here: Option<StartHere>,
    /// The round the seat's own Steward drafted for it, if it drafted one
    /// (M4, "your own Steward"; S4's plan section 8.6). Answered to that
    /// seat alone by `get_steward_draft`; never sealed and never saved.
    pub draft: Option<Draft>,
    /// Why the Steward's round, which composed a plan of its own, was not
    /// drafted, in one sentence of English: the operator's fault, never
    /// expected, audited as a refused `file advice draft` rather than read as
    /// a round with no draft, and told to the seat, quoted, by
    /// `get_steward_draft`'s `NOT_FOUND` when it is one line within
    /// [`MAX_DRAFT_LINE_CHARS`].
    pub undrafted: Option<String>,
}

/// The most parts a Steward's draft gives (M4's `draft1`): one a route step,
/// so at most the sim's own route ceiling.
pub const MAX_DRAFT_PARTS: usize = pharmakos_sim::interpreter::MAX_ROUTE_STEPS;

/// The longest pointer a part gives, in bytes: the Ledger's own room for a
/// pointer it names (`pharmakos_verifier::MAX_POINTER_BYTES`).
pub const MAX_DRAFT_POINTER_BYTES: usize = pharmakos_verifier::MAX_POINTER_BYTES;

/// The longest name of a part's card, in characters: a card's place, at most
/// `16.16` ([`pharmakos_proto::doctrine::MAX_STEWARD_CARDS`] a list), and its
/// label quoted ([`pharmakos_proto::doctrine::card_name`]), each of the
/// label's [`pharmakos_proto::doctrine::MAX_LABEL_CHARS`] characters written
/// in at most two (a quote or a backslash, escaped).
pub const MAX_DRAFT_CARD_CHARS: usize = 16 + 2 * pharmakos_proto::doctrine::MAX_LABEL_CHARS;

/// The longest reason a part gives, in characters: a doctrine's note's room
/// ([`pharmakos_proto::doctrine::MAX_NOTE_CHARS`]), which a sentence of the
/// operator's fills nowhere near.
pub const MAX_DRAFT_LINE_CHARS: usize = pharmakos_proto::doctrine::MAX_NOTE_CHARS;

/// A Steward's draft of one round: a whole playbook, and the card behind
/// each part of it (`gp.api.v1.GetStewardDraftResponse`). Filed only within
/// [`MAX_DRAFT_PARTS`], each its pointer within [`MAX_DRAFT_POINTER_BYTES`], its card's name within
/// [`MAX_DRAFT_CARD_CHARS`] and its reason within [`MAX_DRAFT_LINE_CHARS`],
/// each one line holding no character the quoting rule escapes, and its
/// doctrine named by a doctrine's id, so the answer that carries it is
/// bounded by its playbook's size and those (`tests/outgoing.rs` holds it
/// within the answer's cap).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Draft {
    /// The drafted playbook, JSONC.
    pub playbook_jsonc: String,
    /// Each part the Steward wrote, in file order.
    pub parts: Vec<DraftPart>,
    /// The id of the doctrine the Steward played, as `DoctrineSummary.id`
    /// names it.
    pub doctrine_id: String,
}

/// One part of a Steward's draft (`gp.api.v1.StewardDraftPart`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DraftPart {
    /// The part's JSON Pointer in the draft's playbook.
    pub pointer: String,
    /// The card that wrote it, by its name (`4, "raid"`), as
    /// [`Suggestion::why_card`] names one.
    pub card: String,
    /// Why, in one sentence of English.
    pub line: String,
}

/// The guided first pick: which template, and the one sentence a newcomer is
/// told about it -- the operator's own, from its string table, and not a
/// suggestion's `why`, which records the operator's bookkeeping.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StartHere {
    /// Which template: a file stem in the library, as `list_templates`
    /// answers it.
    pub template_id: String,
    /// Why to start with it, in one sentence of English.
    pub why: String,
}

impl Advice {
    /// The suggestion for one template, if there is one. The last one wins
    /// when an advice names a template twice, as the last explicit value does.
    #[must_use]
    pub fn suggestion(&self, template_id: &str) -> Option<&Suggestion> {
        self.suggestions
            .iter()
            .rev()
            .find(|suggestion| suggestion.template_id == template_id)
    }
}
