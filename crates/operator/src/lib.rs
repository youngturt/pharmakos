// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The built-in operator (spec section 14): Easy, and the safe playbook.
//!
//! Every commander is run by the built-in operator. It does three jobs: it
//! **generates** a playbook with the rudimentary tool (templates plus utility
//! scoring), it has the **safe playbook** filed when a seat submits nothing
//! verified before the Lull ends, and it **executes** whatever playbook the
//! seat sealed. This crate is the first job and the making of each seat's
//! own safe playbook (a built-in seat submits its own; an advisor returns a
//! human seat's). The filing itself is the gateway's, at `begin_push`, and
//! the executing is the sim's playbook interpreter (AGENTS.md section 3's
//! operator row).
//!
//! # An ordinary client, by construction
//!
//! "Same snapshot, same verifier, same submit path, no privileged reads"
//! (spec section 14; AGENTS.md section 3 rule 3). This crate depends on
//! `pharmakos-proto` **alone** (decisions-log item 111, decision C4): it names
//! no gateway type and no sim type, because it cannot. It reaches the match
//! through one thing, a **call closure** ([`Call`]) -- a JSON-RPC method name
//! and its params in, the response out -- which `gamectl host` binds to the
//! seat's own in-process token and adapts twice: as a built-in seat for each
//! seat the operator plays ([`Easy::play`]) and as an advisor for each seat a
//! person plays ([`Easy::advise`]). Every read, estimate, verify and submit is
//! a wire call through the gateway's door, its audit and its fog.
//!
//! The one input that is not a call is the **public rules text** (decision
//! C17): [`Easy::new`] reads its costs, kW ratings, yields and interface times
//! from the same `rules/rules.v1.json` the host and every client pin.
//!
//! # Deterministic, and budgeted in evaluation units
//!
//! Its seed is (match, seat, round), and at Easy it draws nothing with it
//! (decision C15): candidates are enumerated in a total order and ties go to
//! the lowest id, so the seed is recorded in the playbook's note and unused
//! until S5. It reads no clock, never the `_status` footer's timer, and keys
//! nothing on a viewer-scoped handle. Its budget is Easy's evaluation units --
//! 30 candidates, one estimate each, 1 + 4 verifies -- and the call budget is
//! derived from them ([`easy::EASY_CALL_BUDGET`]).
//!
//! # Names, not places (S1's targeting)
//!
//! Easy's row says "fixed targets only", and since S1 a fixed target is a
//! name (decisions-log item 127 (12); `docs/design/targeting.md`): Easy plans
//! from `get_map_summary`'s named vents and seams, asks `estimate_route` for
//! the site the sim's own `covering` rule would choose, and writes
//! `{"feature_id": "vent_324_16"}` where the templates' descriptions stand.
//! It derives no id and keeps no site algorithm of its own.
//!
//! **No lookahead at any level**: barred by "no dry runs" (AGENTS.md section 3
//! rule 2), which is also why this crate has no `[features]` and can never
//! reach the sim's `research` feature.
//!
//! # What Easy does not do yet
//!
//! Spec section 14's chatter and target spread are not built at Easy
//! (decisions-log item 111, section A6). Its Survey post is, from S3 (S3's
//! plan, decision 3): when it holds no sighting of an enemy beacon inside the
//! reach window, the trigger as the spec words it, it places a Survey beacon
//! beside its core whose scouts look over the half of the ground away from
//! it, worth the raid it buys (S3's `opr3`, fix pass 2) and, from M7's
//! `sense3-scouts`, funded before its pool of goals, so a raid has a target in
//! a later Lull. Its Defend guard is: S2's plan,
//! decision 35, moved it from S5 to S2, and `oprd` built it (a guard post
//! scored by decision 12's threat estimate; [`easy`]'s Defend the Core; its
//! other half, a post in the round after a Push in which the commander died,
//! left with the defeat rule, decisions-log items 235 and 236). So are its raids, S2's
//! `opra`: an Attack beacon beside the core raiding the nearest fixed target
//! the seat knows of, an enemy beacon or an enemy commander in sight, scored
//! alike (Raid an Enemy Beacon). And from S3 it queues the Resonance Spire
//! at its core once its seat holds the licence, funded ahead of the round's
//! ranked goals (S3's plan, `opr3`; [`easy`]'s plan; a doctrine with the card
//! queues the Sensor Spire there too, M7's `sense3-spire`), and it
//! reaches past its first sphere with stepping stones placed `toward` a
//! feature no site of its spheres covers (the register's S5-04). From S4's
//! slice 1 it raises one Sentry beside its core, facing away from its
//! holdings, funded from what the round leaves ([`sentry`]; decisions-log
//! item 245).
//!
//! PLACEHOLDER: Easy's chatter and target spread — owner, S5, with Normal and Hard

pub mod doctrine;
pub mod easy;
pub mod wire;

mod candidates;
mod compose;
mod draft;
mod guns;
mod house;
mod network;
mod playbook;
mod price;
mod reads;
mod safe;
mod sentry;
mod site;
mod situation;
mod surety;
mod tamper;
mod tuning;

pub use compose::START_HERE_WHY;

/// The steps Easy writes into a route outside a template's own, as it writes
/// them, so a test outside this crate can price them through the verifier
/// and hold the operator's price to it (`crates/gamectl/tests/pricing.rs`;
/// [`Easy::on_site_ms`]).
pub mod steps {
    use pharmakos_proto::doctrine::SpireKind;
    use pharmakos_proto::json::Json;

    /// A tap: a Generator `on` a named vent added to a beacon's Build list.
    #[must_use]
    pub fn tap(beacon: &str, vent: &str) -> Json {
        crate::candidates::tap_step("add_generator", beacon, vent)
    }

    /// The core's dig depth.
    #[must_use]
    pub fn deepen_core(core: &str) -> Json {
        crate::compose::deepen_core(core)
    }

    /// A Spire of `kind` queued at the core.
    #[must_use]
    pub fn spire(core: &str, kind: SpireKind) -> Json {
        crate::compose::spire_step(core, kind)
    }

    /// The Sentry raised at the core, its Build target as the gateway's
    /// `compose_build_target` answered it.
    #[must_use]
    pub fn sentry(core: &str, target: Json) -> Json {
        crate::sentry::raise_step(core, target, &[], None)
    }

    /// The Sentry standing at `tower` turned at the core to `facing`, quarter
    /// turns clockwise from north.
    #[must_use]
    pub fn turn_sentry(core: &str, tower: [i32; 3], facing: u32) -> Json {
        crate::sentry::turn_step(core, tower, facing, None)
    }

    /// A stepping stone `toward` a named feature, with a timeout.
    #[must_use]
    pub fn stone(feature: &str, timeout_ms: i64) -> Json {
        crate::compose::stone_step("stone", feature, Some(timeout_ms))
    }
}
pub use candidates::TapsUnread;
pub use draft::{Draft, DraftPart, Drafting, Undrafted};
pub use easy::{
    Advice, Door, Easy, FailedStones, Played, StartHere, StonesUnread, Submitted, SuggestedValue,
    Suggestion,
};
pub use guns::{GunsRound, LastWord, OverTraffic, StoodDown, Unarmed, Warning};
pub use house::{HOUSE_OFFSET_COLUMNS, HouseRound, ScanRound};
pub use network::{JoinRound, NetworkRound};
pub use sentry::{
    SEAM_DISC_COLUMNS, SENTRY_OFFSET_COLUMNS, SENTRY_SIDE_MARGIN_COLUMNS, SentryFault, SentryRound,
};
pub use situation::PushUnread;
pub use surety::SuretyRound;
pub use tamper::{DoubtRound, StripRound};
pub use tuning::RulesError;
pub use wire::{Call, Refused};

/// Whether the operator reads a view entity of this kind (`UNIT` or
/// `STRUCTURE`, as the proto spells them) and subtype as an asset whose
/// threat it can weigh. `crates/gamectl/tests/operator_host.rs` holds it to
/// every subtype the gateway writes, so a kind added later cannot turn every
/// round that sees one into a refused read.
#[must_use]
pub fn reads_view_subtype(kind: &str, subtype: &str) -> bool {
    matches!(situation::Asset::of(Some(kind), subtype), Ok(Some(_)))
}
