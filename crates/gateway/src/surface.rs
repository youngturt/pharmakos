// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The surface: authenticate, limit, check the scope, check the phase, answer,
//! log.
//!
//! This is the shape the whole roadmap inherits (skeleton plan T9, risk R8), so
//! it is built before a single gameplay method hangs off it. Every call goes
//! through exactly these steps, in exactly this order:
//!
//! 1. **Authenticate.** No token, or a token this match never minted, revoked,
//!    or expired: [`crate::error::Code::Unauthenticated`].
//! 2. **Rate limit**, per token, counted in the host's ticks
//!    ([`crate::limit`]).
//! 3. **Resolve the method** against the schema's own list
//!    ([`crate::scopes`]). An unknown name never reaches a handler.
//! 4. **Check the scope** the schema's annotation names for that method. Not a
//!    table in this file -- T1's annotation, read back from the descriptor set.
//! 5. **Check the phase.** Planning is closed during the Push and the recap
//!    (spec section 12), and "a planning method" means one whose scope is `plan`
//!    or `plan.submit` -- derived from the same annotation rather than from a
//!    second list.
//! 6. **Answer**, with a `_status` footer on every result.
//! 7. **Log** the attempt, whatever the answer was ([`crate::audit`]).
//!
//! # The method slice
//!
//! T9 built the security surface with no match behind it; T13 puts one there
//! and hangs every method the skeleton's clients call off the same seven steps.
//! The handlers live in two submodules, and **neither of them may step the
//! match** -- that is [`crate::host`]'s, in four calls, and
//! `tests/confinement.rs` asserts it over this crate's own source text
//! (AGENTS.md section 3 rule 2, "no dry runs"). A handler may **compile** a
//! playbook, which is a pure function of the playbook and the rules table
//! ([`planning::compile_canonical`]); sealing the result into the match is the
//! host's.
//!
//! # A sealed playbook reaches the match
//!
//! T13 stopped at [`Sealed`]: a verified submission went into the seat's own
//! private store and the hosted world never heard of it, so a Push played out
//! with every commander standing still. T13b closes that (decisions-log item
//! 103 (1)). `submit_plan` compiles the playbook at the door and holds the
//! compiled [`Plan`] with the seal; [`Surface::begin_push`] files the safe
//! playbook for any seat that sealed nothing and then seals **every** seat's
//! plan into the runner, in ascending seat id, while the match is still in its
//! Lull.
//!
//! | Module | Methods |
//! |---|---|
//! | here | `get_status`, `wait_for`, `save_notes`, `set_ready`, `get_segment_feed` |
//! | [`knowledge`] | `get_briefing`, `get_recap`, `list_beacons`, `get_beacon`, `get_map_summary`, `get_economy_forecast`, `estimate_route` |
//! | [`planning`] | `get_schema`, `list_templates`, `instantiate_template`, `verify_plan`, `render_plan`, `patch_plan`, `save_draft`, `list_drafts`, `get_draft`, `get_safe_plan`, `resolve_refs`, `set_value_text`, `new_rule`, `compose_wall_box`, `compose_build_target`, `compose_recycle_structure`, `compose_turn_sentry`, `compose_tamper`, `submit_plan` |
//! | [`watch`] | `get_view` |
//! | [`control`] | `end_lull`, `advance_push`, `end_recap`, `report_host_clock`, `set_unreported_view` |
//!
//! [`control`] is the **one** exception to the paragraph above, and T16a
//! changed the rule to say so rather than working around it (decisions-log
//! item 107 (4)): four of the five `admin` methods it serves drive the live match,
//! because the gateway reads no clock and something has to. They may reach the
//! match only through this module's own three driving methods, and
//! `tests/confinement.rs` holds that line.
//!
//! Read methods take spec section 12's `detail` budget ([`crate::detail`]). The
//! parameter, its three rungs, its wire spelling and the two salience rules are
//! T9's; the per-method order is each method's own and is stated at the method.
//!
//! Every method `gateway.proto` gives a request/response pair is served, S1's
//! `resolve_refs` and S3's `get_vocabulary` included. Four methods of the
//! schema still answer
//! [`crate::error::Code::Internal`] -- `query_area`, `list_known_enemies`,
//! `get_reports` and `get_capabilities` -- and that is not an omission: they
//! are exactly the four `gateway.proto` gives no request/response pair at all,
//! because no client calls them yet and the stage that introduces what each
//! reports on (S3's knowledge store, S4's licences) is the stage that will
//! know what the request takes. The reading of
//! the closed error set is T9's and is unchanged: the set has no
//! `NOT_IMPLEMENTED`, `INVALID_ARGUMENT` would tell a client to fix a request
//! that is perfectly well formed, and `INTERNAL` is the one code whose
//! definition -- "the gateway failed; never used to report anything the caller
//! could have avoided" -- is true of a method this build does not serve.
//!
//! # Advice, and the tokens the host minted for itself
//!
//! T18a (decisions-log item 111). The built-in operator advises each seat it
//! does not play at the start of every Lull, through [`crate::serve`], and
//! [`Surface::file_advice`] files what it said into that seat's own store: its
//! safe playbook, verified FULL and compiled there, and its suggestions for the
//! editor's wizard. `get_safe_plan` and `instantiate_template{suggested}`
//! answer from that store and only to that seat; [`Surface::begin_push`] files
//! that seat's own safe playbook, or the gateway's fallback with an audit line
//! saying why. Tokens the host minted for itself are registered with
//! [`Surface::register_in_process`]: their own rate, and for an advisor a
//! scratch view feed. Both methods are host-side, and `tests/confinement.rs`
//! holds that no handler names either.
//!
//! # Saves, resumes and the private replay (T17)
//!
//! Decisions-log item 84; the wave-6 notes, decisions C8 to C11 and section
//! A2. The surface never touches the disk: [`Surface::begin_push`] builds a
//! `sealed` save, every seat's seal and, at each segment's end
//! ([`Surface::step`]), that segment's hash chain into a pending slot, and the
//! host loop takes it with [`Surface::take_persistence`] and writes it through
//! [`crate::cache`]. A Lull quit is saved by [`Surface::lull_save`], asked by
//! the host loop on end of file. [`Surface::resume`] builds a surface over a
//! save. All three are host-side, and no method handler names any of them
//! (`tests/confinement.rs`).
//!
//! What a resume rebuilds, field by field (the notes, A2):
//!
//! * **saved** -- every seat's notebook, drafts and seal, and `lull_offset`;
//!   and, from format version 4, the last Push (lane `opsave`,
//!   [`last_push`]): in a `lull` save the segment feed (`feed`, its anchor
//!   `feed_anchor` and the drops since the segment's end), and in every save
//!   the recap's record (`recap` and `recap_lost`), so a resumed Lull reads
//!   the last Push and its recap as the live one did;
//! * **derived** -- `time` (round and phase from the restored runner),
//!   `host`, `lulls` (the Lulls' lengths, from the rules table), the fog
//!   policy's eliminations (from the restored seat table), `views` (the
//!   generated map re-encoded from the pristine world, every chunk an edit
//!   touched re-marked, the stamp restarting, and the view's id minted with
//!   the resume's generation folded in, so every cursor and handle from the
//!   dead process is stale), and draft continuity (the carried draft
//!   re-verified against the same snapshot);
//! * **reset** -- `tokens` (a new process, a new announce line: spec section
//!   3's "seat tokens are reissued"), `limits` and `limiters`,
//!   `lull_remaining_ms`, `reported_elapsed_ms` and `phase_elapsed` (the
//!   client re-reports its clock), every ready flag, the operator's advice
//!   (the advisor re-runs at a resumed Lull), and `feed` in a `sealed` save,
//!   whose Push replays it. A version-3 save carries no last Push, and its
//!   Lull's feed shows none, as before.
//!
//! # Secrecy
//!
//! [`Surface::seat_state`] is the **only** way to a seat's notebook, drafts or
//! ready flag, and it takes the [`Subject`] asking. A subject that is not that
//! seat is refused, every time, for every method -- so `admin` cannot read
//! another seat's draft, and neither can another seat, and neither can a
//! spectator. There is no second path to the private store for a handler to
//! reach for.

pub mod control;
mod heard;
pub mod knowledge;
pub mod last_push;
pub mod plan_words;
pub mod planning;
mod sealed;
mod seen;
mod standing;
pub mod steward;
pub mod watch;

pub use sealed::{Sealed, Unfiled};

use crate::advice::Advice;
use crate::audit::{AuditLog, Outcome};
use crate::error::Error;
use crate::feed::{Event, Kind, SegmentFeed, Witnesses};
use crate::fog::{Audience, FogPolicy, Viewer, Vision};
use crate::held::{Bearer, Credit, HeldLine, HeldLines, Of, Part, Placing, Telling};
use crate::host::{EverySensor, Host, LiveVision, WorldSight};
use crate::limit::{Limits, RateLimiter};
use crate::probation::{Memo, Preset};
use crate::rpc::{self, Request};
use crate::save::{
    Boundary, Continuation, Persistence, SavedMatch, SavedSeal, SavedSeat, SealedFile, SegmentChain,
};
use crate::scopes::{self, Scope};
use crate::time::{LullLengths, MatchTime};
use crate::token::{Grant, Handle, Subject, Token, TokenStore};
use crate::unreported::UnreportedView;
use crate::viewfeed::ViewFeed;
use pharmakos_proto::gp::api::v1::status::Phase;
use pharmakos_proto::gp::api::v1::verify_plan::Depth;
use pharmakos_proto::gp::api::v1::{Method, VerifyReport};
use pharmakos_proto::json::Json;
use pharmakos_proto::said;
use pharmakos_sim::interpreter::Plan;
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::quantity::{Kw, Money, Ms, Tick};
use pharmakos_sim::rules::RulesTable;
use pharmakos_sim::runner::{MatchPhase, TickReport};
use pharmakos_sim::sight::rows::Height;
use pharmakos_sim::tables::{BeaconId, SeatId};
use pharmakos_verifier::Scope as VerifierScope;

/// One saved draft: the summary `gp.api.v1.DraftSummary` carries, and the
/// playbook it is a draft of.
///
/// The three summary fields are the schema's names verbatim, which is what the
/// `struct_field_names` allowance below is for: the schema is the contract and
/// renaming a field here to please a lint would put a translation table between
/// this struct and the JSON it becomes. `playbook_jsonc` is **not** in that
/// message and never travels in a listing -- a draft's body leaves the gateway
/// only for the seat that saved it, and only when that seat asks for it.
#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(
    clippy::struct_field_names,
    reason = "the names are gp.api.v1.DraftSummary's own"
)]
pub struct Draft {
    /// The draft's id, as the client names it.
    pub draft_id: String,
    /// What the seat called it.
    pub label: String,
    /// Which round it was saved in. A draft is bound to a match.
    pub round: u32,
    /// The playbook, as the author wrote it: JSONC, comments and all.
    pub playbook_jsonc: String,
}

/// The footer's `(untimed, untimed_by_rule)` pair (`gp.api.v1.Status`) for a
/// match in `phase` whose preset gives its Lulls no countdown when
/// `untimed_lulls`, the host's last countdown for the Lull being `reported`.
///
/// A pure function of the three, so [`Surface::sync_time`] holds no rule of
/// its own: a Push is timed by game time; a recap and an ended match have no
/// countdown; a Lull is untimed by rule under such a preset, and then untimed
/// whatever was reported, and otherwise untimed until a countdown is
/// reported (S1-11; S3's plan, E7; S3's `gwu`).
const fn untimed_pair(
    phase: MatchPhase,
    untimed_lulls: bool,
    reported: Option<Ms>,
) -> (bool, bool) {
    match phase {
        MatchPhase::Push => (false, false),
        MatchPhase::Lull => (untimed_lulls || reported.is_none(), untimed_lulls),
        MatchPhase::Recap | MatchPhase::Ended => (true, false),
    }
}

/// The feed kind of the line a seat reads when the gateway filed its playbook
/// (one of [`crate::strings::SAFE_PLAYBOOK_FILED`], its `_ON_READY` and its
/// `_RAN_OUT`, as [`Surface::announce_filings`] picks). A gateway kind, beside the sim's
/// bus: filing is the gateway's act, not the match's.
pub const SAFE_PLAYBOOK_FILED_KIND: &str = "safe_playbook_filed";

/// Last round's playbook, pre-loaded as a draft and **re-verified against the
/// new snapshot**.
///
/// Spec section 13, "Draft continuity": "each Lull opens with last round's
/// playbook pre-loaded as an editable draft, re-verified against the new
/// snapshot so anything the round invalidated shows as a diagnostic straight
/// away". The re-verification happens when the Lull opens, not when the editor
/// asks, which is what "straight away" means.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Continuity {
    /// The draft the playbook was pre-loaded as.
    pub draft_id: String,
    /// Whether it still qualifies against the new snapshot.
    pub qualifies: bool,
    /// How many diagnostics the re-verification's report **lists**: at most
    /// `pharmakos_verifier::MAX_PER_CODE` of one code, the rest of a code
    /// counted by the report's closing `I0007`, one per code, which are among
    /// them (S3's `vcap`).
    pub diagnostics: u32,
    /// `report_hash` of that re-verification.
    pub report_hash: Vec<u8>,
}

/// The longest `wait_for` timeout a caller may name, in game milliseconds.
///
/// `gateway.proto` says "the gateway caps it", so it does -- and the cap is a
/// refusal rather than a silent clamp, because a client that asked to wait ten
/// minutes and was told "fine" would then read a `fired: false` at ten seconds
/// as the answer to a ten-minute question.
///
/// Sixty seconds is one digest window ([`crate::feed::DIGEST_PERIOD`]), which
/// is the longest a `feed_digest` wait can sensibly be, and well over a Lull's
/// longest useful poll.
///
/// PLACEHOLDER: the longest wait, 60 000 ms — owner, at hardening, with the rate limits,
/// which is where the question of how often a client may poll actually lives.
pub const MAX_WAIT_MS: i32 = 60_000;

/// The draft id last round's playbook is pre-loaded under.
///
/// A fixed name rather than a counter: there is exactly one carried draft per
/// Lull and a seat that saved its own draft called `carried` in the round
/// before would otherwise find two.
pub const CARRIED_DRAFT_ID: &str = "carried";

/// What the built-in operator advised a seat this round, as the gateway
/// filed it ([`Surface::file_advice`]).
///
/// Private to the seat like everything else in [`SeatState`]: a seat is told
/// its own suggestions and its own safe playbook and nobody else's
/// (`advice_for_one_seat_never_reaches_another`).
///
/// Every field is private: an `Advised` is made and placed only by
/// [`Surface::file_advice`], for the seat it was qualified for, and nothing
/// outside the surface can move one into another seat's store (S3's
/// `fpstream`, part 2, fix pass 3).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Advised {
    /// Which round it is for. A Lull opening forgets it
    /// ([`Surface::open_lull`]), and every reader checks the round as well.
    round: u32,
    /// What the operator said, as it said it, less any suggestion that would
    /// not instantiate ([`Surface::file_advice`] drops and audits those).
    advice: Advice,
    /// The operator's safe playbook, verified FULL, compiled and priced when
    /// it was filed, and not yet filed for a round: it is filed for this
    /// advice's `round`, the one home of that round. `None` when it did not
    /// qualify, compile or price, in which case the gateway's fallback is what
    /// this seat is shown and filed, and the audit log says why.
    safe: Option<Unfiled>,
}

impl Advised {
    /// Which round it is for.
    #[must_use]
    pub const fn round(&self) -> u32 {
        self.round
    }

    /// What the operator said, less any suggestion that would not instantiate.
    #[must_use]
    pub const fn advice(&self) -> &Advice {
        &self.advice
    }

    /// The operator's safe playbook, as it was qualified when it was filed.
    #[must_use]
    pub const fn safe(&self) -> Option<&Unfiled> {
        self.safe.as_ref()
    }
}

/// How the host treats a token it minted for itself: a built-in seat's or an
/// advisor's ([`crate::serve`]).
///
/// Registered by the host with [`Surface::register_in_process`], which no
/// method handler reaches (`tests/confinement.rs`), because a client that
/// could register its own token would give itself a rate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InProcess {
    /// The token's own rate limit, [`crate::limit::IN_PROCESS_LIMITS`] in the
    /// host. Counted exactly as a socket's is; only the numbers differ.
    pub limits: Limits,
    /// Answer this token's `get_view` from a **scratch copy** of the view
    /// feed, thrown away afterwards.
    ///
    /// An advisor calls as the seat it advises, and the view feed keeps its
    /// derived state per viewer rather than per token: entity handles minted
    /// in the order a viewer first sees each thing, and the stamp a sight
    /// change moves (decisions-log item 111, H15). An advisor's `get_view` on
    /// the real feed would therefore write into the human's own feed state.
    /// On a scratch copy it reads exactly what that seat may see and leaves
    /// the human's next answer byte for byte as it would have been
    /// (`the_advisor_leaves_the_humans_view_feed_as_it_found_it`).
    pub scratch_view: bool,
}

/// One seat's private state.
///
/// Read through [`Surface::seat_state`], which takes the subject asking, and
/// written only inside the surface ([`Surface::seat_state_mut`] is
/// `pub(crate)`). Every field is private, read by a getter, so code outside
/// this crate can neither write a field nor assign a whole store: one seat's
/// seal or advice cannot be moved into another's (S3's `fpstream`, part 2,
/// fix pass 3).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SeatState {
    /// Which seat this is.
    seat: SeatId,
    /// The private seat notebook (spec section 12, "Memory").
    notebook: String,
    /// Saved drafts, in the order they were saved.
    drafts: Vec<Draft>,
    /// Whether the seat has said it is ready.
    ready: bool,
    /// The latest verified submission, if there is one: only the makers in
    /// `surface/sealed.rs`, filed by the surface, put a seal here.
    sealed: Option<Sealed>,
    /// What the carried draft's re-verification found, if there is one.
    continuity: Option<Continuity>,
    /// What the built-in operator advised this seat this round, if it
    /// advises this seat at all.
    advice: Option<Advised>,
    /// The Ledger's memos issued to this seat, in the order they were issued,
    /// each with the round whose Push issued it: each at most once a match,
    /// and saved, so a resume never repeats one (S3's plan, E5;
    /// [`crate::probation`]).
    memos: Vec<crate::probation::Issued>,
}

impl SeatState {
    /// An empty private store for a seat.
    #[must_use]
    pub(crate) const fn new(seat: SeatId) -> SeatState {
        SeatState {
            seat,
            notebook: String::new(),
            drafts: Vec::new(),
            ready: false,
            sealed: None,
            continuity: None,
            advice: None,
            memos: Vec::new(),
        }
    }

    /// The draft with this id, if the seat saved one.
    #[must_use]
    pub fn draft(&self, draft_id: &str) -> Option<&Draft> {
        self.drafts.iter().find(|draft| draft.draft_id == draft_id)
    }

    /// The latest verified submission, if there is one.
    #[must_use]
    pub const fn sealed(&self) -> Option<&Sealed> {
        self.sealed.as_ref()
    }

    /// Which seat this is.
    #[must_use]
    pub const fn seat(&self) -> SeatId {
        self.seat
    }

    /// The private seat notebook.
    #[must_use]
    pub fn notebook(&self) -> &str {
        &self.notebook
    }

    /// Saved drafts, in the order they were saved.
    #[must_use]
    pub fn drafts(&self) -> &[Draft] {
        &self.drafts
    }

    /// Whether the seat has said it is ready.
    #[must_use]
    pub const fn ready(&self) -> bool {
        self.ready
    }

    /// What the carried draft's re-verification found, if there is one.
    #[must_use]
    pub const fn continuity(&self) -> Option<&Continuity> {
        self.continuity.as_ref()
    }

    /// What the built-in operator advised this seat this round, if it did.
    #[must_use]
    pub const fn advice(&self) -> Option<&Advised> {
        self.advice.as_ref()
    }

    /// The Ledger's memos issued to this seat, in the order they were issued.
    #[must_use]
    pub fn memos(&self) -> &[crate::probation::Issued] {
        &self.memos
    }
}

/// The token a call was made with, as its handler reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Caller {
    /// Who the token speaks for.
    subject: Subject,
    /// The token, by its handle.
    handle: Handle,
    /// Whether the host minted it for itself: a built-in seat, an advisor or
    /// the external seat.
    host_minted: bool,
}

/// The gateway surface for one match.
#[derive(Debug)]
pub struct Surface {
    match_id: String,
    match_seed: u64,
    rules: RulesTable,
    /// The Lulls' declared lengths, read from `rules` once and typed
    /// ([`LullLengths`]): round 1's is `match.first_lull_ms`, every later
    /// one's `match.lull_ms`.
    lulls: LullLengths,
    time: MatchTime,
    tokens: TokenStore,
    fog: FogPolicy,
    feed: SegmentFeed,
    audit: AuditLog,
    limits: Limits,
    /// The largest answer this surface sends: `MAX_ANSWER_BYTES`, or less for a
    /// test ([`Surface::lower_answer_cap`]).
    answer_cap: usize,
    limiters: Vec<(Handle, RateLimiter)>,
    /// The tokens the host minted for itself, and how each is treated. In
    /// handle order, like `limiters`.
    in_process: Vec<(Handle, InProcess)>,
    seats: Vec<SeatState>,
    /// The match, when one is hosted. `None` in the lobby, and in the tests
    /// that exercise the security surface without a world behind it.
    host: Option<Host>,
    /// The tick the current segment's feed was opened at. An event's `at_ms`
    /// is game milliseconds since this, which is what `gp.api.v1.Event.at_ms`
    /// means.
    feed_anchor: Tick,
    /// What the client last said was left of the Lull, in game milliseconds.
    /// The gateway never counts it down (decisions-log item 99).
    ///
    /// `None` until a client says: a host that has reported nothing is not the
    /// same as one reporting a Lull that has run out, and treating it as the
    /// second would put the gateway's tick a whole Lull ahead of the runner's
    /// before anybody had planned anything.
    lull_remaining_ms: Option<Ms>,
    /// Host time spent in the **current** phase, as `report_host_clock` last
    /// reported it. `None` until a client says, and cleared when the phase
    /// ends.
    ///
    /// Phase-neutral where `lull_remaining_ms` is a Lull's alone: a recap and
    /// an ended match spend no sim tick either, and a gateway whose tick stood
    /// still through both would hand every token
    /// [`crate::limit::CALLS_PER_TICK`] calls for the whole of each -- which
    /// is exactly where the full-map unlock lands (decisions-log item
    /// 107 (3)).
    reported_elapsed_ms: Option<Ms>,
    /// How much of **this** phase the client has reported spending, in ticks,
    /// as a high-water mark. A client that reports a *larger* remaining than
    /// before has not un-spent the time it already spent, so this never goes
    /// down within a phase. Reset to zero when the phase ends.
    phase_elapsed: u32,
    /// The ticks of host time that no sim tick covers: the sum of every Lull
    /// and every recap this match has finished. Added to the runner's tick for
    /// as long as the match lasts, which is what makes [`MatchTime::tick`]
    /// **monotonic** across a phase boundary. See [`Surface::sync_time`].
    lull_offset: u32,
    /// The view feed's derived, unhashed state ([`crate::viewfeed`]).
    views: ViewFeed,
    /// The Push view's test switch (M7's `sense2-push`; `crate::unreported`),
    /// or `None` in a match whose host was not started with it.
    unreported: Option<UnreportedView>,
    /// What each seat was last told in this Push of its own things
    /// ([`crate::own::LastTold`]). Opened with each Push, brought up to every
    /// tick, and never saved.
    last_told: crate::own::LastTold,
    /// The standings as each seat was last told them in this Push
    /// ([`standing::ToldStanding`]). Opened, brought up and never saved, as
    /// `last_told` is.
    told_standing: standing::ToldStanding,
    /// What the host loop has still to write into the private match cache
    /// ([`Surface::take_persistence`]).
    pending: Persistence,
    /// The current segment's per-tick chain, as it is played: the private
    /// replay's third input, written at the segment's end.
    chain: Vec<(Tick, u64)>,
    /// What the last segment's end left for its recap, read off the sim's own
    /// events as they arrive ([`Surface::absorb_events`]). `None` until a
    /// segment has ended; a resume puts the saved one back
    /// ([`Surface::restore_last_push`]).
    recap: Option<RecapFacts>,
    /// The `step_failed` events of the segment now being played, as
    /// `(seat, value)` in the order the sim emitted them: moved into the
    /// recap's record when the segment ends ([`Surface::note_for_the_recap`]).
    segment_failures: Vec<(SeatId, i64)>,
    /// The `fired_on_card` events of the segment now being played, counted as
    /// they arrive: for each seat's gun (by where it stands, in whole voxels,
    /// and which machine it is) and card, how often the gun opened on a unit
    /// of its own seat and on another seat's. Moved into the recap's record
    /// when the segment ends ([`Surface::note_for_the_recap`]). Ordered, so
    /// the record is.
    segment_sentry_fire: std::collections::BTreeMap<SentryFireKey, (u32, u32)>,
    /// The `blast_hit_own` events of the segment now being played (M3), by
    /// seat and armament: how many shells' blasts held the seat's own and how
    /// many of its assets they held. Moved into the recap's record as
    /// [`Surface::segment_sentry_fire`] is.
    segment_blast_own: std::collections::BTreeMap<(u8, u8), (u32, u32)>,
    /// The `ward_dropped` events of the segment now being played (M4's
    /// surety; decisions-log item 321), in the order the sim emitted them,
    /// each named as it arrived. Moved into the recap's record as
    /// [`Surface::segment_sentry_fire`] is.
    segment_ward_drops: Vec<WardDrop>,
    /// The segment's study rows (M5's `study4`), gathered as
    /// [`Surface::segment_sentry_fire`] is.
    segment_study: Vec<StudyNote>,
    /// The segment's tampering, each seat's own side (M6's `tamp4a`),
    /// gathered as [`Surface::segment_sentry_fire`] is.
    segment_tampering: Vec<TamperNote>,
    /// The segment's reports told later than they were seen (M7's `sense2`),
    /// gathered as [`Surface::segment_sentry_fire`] is.
    segment_reports: Vec<LateReport>,
    /// The first gunfire each seat was told of in the segment (M8's `ears3`),
    /// gathered as [`Surface::segment_sentry_fire`] is.
    segment_heard: Vec<heard::FirstHeard>,
    /// The closed segment's, for the recap, with what each seat holds of its gunfire:
    /// beside its record and not in it, since a save holds the feed and the world
    /// these are read off again ([`heard::first_of_feed`], [`heard::held_of_the_round`]).
    /// `None` where a resume had no feed to read.
    recap_heard: Option<heard::RoundHeard>,
    /// Each guarantor's own name, its ordinal, by its raw asset id: a
    /// guarantor's row is freed once its death settles, before the tick's
    /// surety pass tells its wards dropped ([`pharmakos_sim::world`]'s
    /// `free_settled_rows`), so its name is read while it stands: every
    /// guarantor standing as a segment begins ([`Surface::begin_segment`]),
    /// and each one the segment adds, as its `stake_underwritten` or a ward's
    /// `ward_covered` names it. Derived from the world and its events, so
    /// never saved: a resume begins a segment, which reads it again.
    guarantor_names: std::collections::BTreeMap<u32, u32>,
    /// The sim tick whose `segment_ended` made [`Surface::recap`]: the
    /// tick's surety pass runs after the segment closes, so a ward that tick
    /// drops is the closed segment's and joins its record.
    recap_tick: Option<pharmakos_sim::math::quantity::Tick>,
    /// Every event the sim's bus reported since the host last took them,
    /// whole, when the host asked for them to be kept
    /// ([`Surface::keep_events`]); `None`, and nothing kept, otherwise.
    kept_events: Option<Vec<pharmakos_sim::events::Event>>,
    /// How many events the sim's bus had dropped, ever, when the host loop
    /// last drained it (`EventBus::dropped`): the mark the next drain's loss
    /// is counted from.
    bus_dropped: u64,
    /// How many events the bus has dropped during the segment now being
    /// played, before its end: moved into the recap's record when it ends.
    segment_dropped: u64,
    /// The events the bus dropped at a segment end whose own `segment_ended`
    /// was among them, so no record of it was opened: `get_recap` refuses
    /// rather than tell the segment before it ([`RecapLoss`]).
    recap_lost: Option<u64>,
    /// The preset the match is played under ([`crate::probation`]): `custom`
    /// unless the host loop says otherwise ([`Surface::with_preset`]).
    preset: Preset,
    /// The seat the person at this machine plays, whom a Probation match's
    /// memos and guided pick are for. `None` with no human seat.
    human_seat: Option<SeatId>,
    /// What captions call each seat a built-in operator plays, as the host
    /// said ([`Surface::set_seat_title`]); a seat not here is "Seat N".
    seat_titles: Vec<(SeatId, crate::strings::SeatTitle)>,
    /// The player's own library (decisions-log item 263), which only the
    /// lobby's host keeps ([`Surface::keep_player_library`]); `None` for every
    /// other host.
    player_library: Option<std::path::PathBuf>,
    /// Each seat's own Steward that advises it by a doctrine (M4's `stew0`):
    /// seated by the host ([`Surface::seat_steward`]), read and patched by
    /// the seat's own `get_steward` and `patch_doctrine`.
    stewards: std::collections::BTreeMap<SeatId, steward::Steward>,
    /// The human seat's beacons recycled in the segment being played: the
    /// sim reports a recycled beacon's death as `beacon_destroyed` too, and a
    /// beacon its own seat recycled is no dark Stake (decision 4's reading).
    /// Cleared with each segment's feed.
    recycled: Vec<pharmakos_sim::knowledge::AssetId>,
    /// The falls of Stakes out of touch, one a Stake, whose memo waits until
    /// their seat is told of them ([`Surface::issue_held_memos`]).
    held_memos: Vec<pharmakos_sim::events::Event>,
    /// The private lines whose machine is out of touch ([`crate::held`]; M7's
    /// `sense1b3`). Kept across a Lull, and saved with it.
    held: HeldLines,
    /// The homecomings captioned on the tick being read, one a seat and Stake.
    homecomings: Vec<(SeatId, BeaconId)>,
    /// True once the match's end has been put in the pending slot as an
    /// `ended` save ([`Surface::persist_end`]), so it is written once.
    end_saved: bool,
}

/// What one segment's end told the recap, as the sim reported it: the round,
/// how many ticks the segment ran (`segment_ended`'s value), what the Ledger
/// credited each seat (`settled`'s value), each seat's held value, which of
/// each seat's beacons were dark when it ended and what their going dark
/// shed, and which of each seat's steps failed during it.
///
/// Derived, unhashed gateway state, like the feed it is read beside. Kept
/// because a recap reads the segment that has **closed**, and once it has
/// closed the match state no longer says how long it ran: the sim moves the
/// segment's start to the closing tick, so a count taken from it reads 0
/// ticks for a round that ran in full (the recap's "Round N ran 0 ticks",
/// found by the `check` lane; decisions-log item 130 (4)).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct RecapFacts {
    /// The round whose segment ended, from 1.
    pub(crate) round: u32,
    /// How many ticks it ran.
    pub(crate) ticks: u32,
    /// What the Ledger credited each seat at this settlement, whole `$`, in
    /// the order the sim settled them (ascending seat).
    pub(crate) settled: Vec<(SeatId, i64)>,
    /// Each seat's own living beacons that were dark when the segment ended;
    /// a seat with none dark is absent.
    pub(crate) dark: Vec<DarkAtEnd>,
    /// Each seat's held value as the world stood once the segment had ended,
    /// the Ledger's credit included, by seat index: `None` for a seat that
    /// is out of the match, which is off the settlement's ladder
    /// ([`RecapFacts::band`]).
    pub(crate) held: Vec<(SeatId, Option<Money>)>,
    /// The segment's `step_failed` events, `(seat, value)`, in the order the
    /// sim emitted them.
    pub(crate) failures: Vec<(SeatId, i64)>,
    /// How many events the sim's bus dropped for want of room during the
    /// segment and at its end (`EventBus::dropped`, a per-tick cap): when it
    /// is not 0, `failures` may be short and a `settled` may be missing.
    pub(crate) dropped: u64,
    /// Every seat's tally as the segment ended, ascending by seat: the sim's
    /// hashed per-seat counters ([`pharmakos_sim::tables::Tally`]; S2's plan,
    /// E15), read off the world at `segment_ended` and never summed from the
    /// feed, so a recap tells the counters of the round it describes in every
    /// phase, a Push included.
    pub(crate) tallies: Vec<(SeatId, pharmakos_sim::tables::Tally)>,
    /// How often each seat's Sentries opened fire during the segment, a row a
    /// Sentry and card, ascending by seat, place and card (S4's slice 1): the
    /// segment's `fired_on_card` events counted as they arrived, so when
    /// `dropped` is not 0 a count may be short. A Sentry that opened on
    /// nothing has no row. `None` when the record was read from a save of
    /// format version 4, which kept no count
    /// ([`crate::save::SENTRY_FIRE_ABSENT`]): not counted, which is not the
    /// same as nothing fired, and the recap says so. From M3 a row is any
    /// gun's, which it names ([`SentryFire::machine`]).
    pub(crate) sentry_fire: Option<Vec<SentryFire>>,
    /// The seat's shells whose blasts held its own, a row a seat and
    /// armament, ascending (M3; decisions-log item 301 (4)). `None` when the
    /// record was read from a save of format version 9 or earlier, which
    /// kept no count ([`crate::save::GUN_FIRE_ABSENT`]).
    pub(crate) blast_own: Option<Vec<BlastOwn>>,
    /// Each ward of a seat that lost its cover during the segment, in the
    /// order the sim told it (M4's surety; decisions-log item 321): the
    /// segment's `ward_dropped` events, so when `dropped` is not 0 one may be
    /// missing. `None` when the record was read from a save of format version
    /// 11 or earlier, which kept none ([`crate::save::WARD_DROPS_ABSENT`]).
    pub(crate) ward_drops: Option<Vec<WardDrop>>,
    /// Each seat's study in the segment and at its settlement (M5's `study4`;
    /// `study.md` section 4), in the order the sim told it, each Stake's
    /// challenges counted on one row ([`StudyNote`]). `None` when the record
    /// was read from a save of format version 12 or earlier
    /// ([`crate::save::STUDY_ABSENT`]), which kept none: not kept, which is
    /// not the same as no study, and the recap says so.
    pub(crate) study: Option<Vec<StudyNote>>,
    /// Each seat's side of tampering in the segment (M6's `tamp4a`;
    /// `study.md` section 4). `None` when the record was read from a save of
    /// format version 14 or earlier ([`crate::save::TAMPERING_ABSENT`]),
    /// which kept none, and the recap says so.
    pub(crate) tampering: Option<Tampering>,
    /// What each seat was told in the segment later than it was seen (M7's
    /// `sense2`; `docs/design/sensing.md`, section 7), in the order it was
    /// told. `None` when the record was read from a save of format version 15
    /// or earlier ([`crate::save::SEEN_ABSENT`]), which kept none, and the
    /// recap says so.
    pub(crate) reports: Option<Vec<LateReport>>,
}

/// One feed line's worth of what a seat was told later than it was seen
/// ([`RecapFacts::reports`]), its two times the line's own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LateReport {
    /// The seat it was told to.
    pub(crate) seat: SeatId,
    /// When the seat was told, on the segment's clock ([`Event::at_ms`]).
    pub(crate) told_ms: Ms,
    /// When it was seen, on the same clock ([`Event::seen_ms`]).
    pub(crate) seen_ms: Ms,
    /// What was reported.
    pub(crate) what: Reported,
}

/// What a [`LateReport`] tells.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Reported {
    /// An enemy beacon, and its voxel where the line told it.
    Found(Option<[i32; 3]>),
    /// Older sightings refreshed, and how many the line stands for.
    Refreshed(core::num::NonZeroU32),
}

/// The tampering of one segment, each row one seat's own to know
/// ([`RecapFacts::tampering`]).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Tampering {
    /// What each seat was told, in the order the sim told it.
    pub(crate) notes: Vec<TamperNote>,
    /// Each Stake in doubt as the segment ended, by its seat and its own
    /// name's ordinal, ascending: one marked in an earlier Push among them.
    pub(crate) doubt: Vec<(SeatId, u32)>,
}

/// One of a seat's tampering events in a segment: the sim's `tamper_done`,
/// `tamper_broken`, `marked_against` or `stake_scanned`, its Stake named as
/// the gateway read it when the event arrived.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TamperNote {
    /// The seat the event is told to.
    pub(crate) seat: SeatId,
    /// When, in ticks since the segment began.
    pub(crate) after: u32,
    /// The Stake, by `seat`'s name for it: its own name's ordinal where the
    /// Stake is the seat's ([`TamperTold::is_own_stake`]), and the number of
    /// its `e_NN` handle otherwise. `None` for a Stake the seat had no name
    /// for then, as one of its own that fell in that tick.
    pub(crate) stake: Option<u32>,
    /// The machine's or the key-core's voxel; for a scan, the Stake's.
    pub(crate) at: [i32; 3],
    /// What was told.
    pub(crate) told: TamperTold,
}

/// What a [`TamperNote`] says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TamperTold {
    /// The seat's commander finished its work at an enemy's.
    Done(pharmakos_sim::tamper::Stripped),
    /// The seat's commander's work at an enemy's broke.
    Broken(pharmakos_sim::tamper::Broken),
    /// A mark was made against the seat's own Stake.
    Marked(pharmakos_sim::tamper::Mark),
    /// The seat's commander scanned its own Stake.
    Scanned(pharmakos_sim::tamper::ScanFound),
}

impl TamperTold {
    /// What `event` told, or `None` for an event that is none of the four or
    /// whose value this build cannot read.
    fn of(event: &pharmakos_sim::events::Event) -> Option<TamperTold> {
        use pharmakos_sim::events::EventKind;
        use pharmakos_sim::tamper::{Broken, Mark, ScanFound, Stripped};
        match event.kind {
            EventKind::TamperDone => Stripped::of_value(event.value).map(Self::Done),
            EventKind::TamperBroken => Broken::of_value(event.value).map(Self::Broken),
            EventKind::MarkedAgainst => Mark::of_value(event.value).map(Self::Marked),
            EventKind::StakeScanned => ScanFound::of_value(event.value).map(Self::Scanned),
            _ => None,
        }
    }

    /// Whether the Stake told of is the told seat's own.
    pub(crate) const fn is_own_stake(self) -> bool {
        matches!(self, Self::Marked(_) | Self::Scanned(_))
    }
}

/// `rows` in the record's order ([`WardDrop::order`]): the sim tells a
/// tick's drops by beacon row, which is neither by seat nor by name.
fn in_record_order(mut rows: Vec<WardDrop>) -> Vec<WardDrop> {
    rows.sort_unstable_by_key(WardDrop::order);
    rows
}

/// When a seat is told what the recap's record notes of it
/// ([`Surface::note_for_the_recap`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Told {
    /// On the tick it happened.
    AsItHappened,
    /// On this later tick, its line having waited ([`crate::held`]).
    Late(pharmakos_sim::math::quantity::Tick),
}

impl Told {
    /// The tick `event` is told on.
    const fn on(self, event: &pharmakos_sim::events::Event) -> pharmakos_sim::math::quantity::Tick {
        match self {
            Self::AsItHappened => event.tick,
            Self::Late(tick) => tick,
        }
    }
}

/// How the sim told the gateway of a guarantor ([`Surface::name_guarantor`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pledge {
    /// Its `stake_underwritten`: the press, made in a tick in whose fighting
    /// it may yet fall.
    Pressed,
    /// A ward's `ward_covered`: it covered a ward at a tick's end, standing.
    Covering,
}

/// One row of a seat's study in a segment ([`RecapFacts::study`]; M5's
/// `study4`, `study.md` section 4): one of the sim's study events, or a
/// Stake's challenges passed counted together, with each Stake named by its
/// ordinal as the gateway read it when the event arrived (`None` for a Stake
/// that no longer stood by then).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StudyNote {
    /// `proof_entered`: the Ledger entered `proof` on `line` at the
    /// settlement and granted `steps` steps by it.
    Entered {
        seat: SeatId,
        line: pharmakos_sim::study::Line,
        proof: u64,
        steps: u8,
    },
    /// `book_clean`: the Ledger's clean book at a Stake; `proof` is what
    /// each of its benches on an open line gained, kept (the event's value,
    /// `study.clean_book_proof`).
    CleanBook {
        seat: SeatId,
        stake: Option<u32>,
        proof: u64,
    },
    /// `challenge_passed`, counted a Stake: how many its machines passed,
    /// and how many of those were kept (the Stake witnessed by the network).
    Challenges {
        seat: SeatId,
        stake: Option<u32>,
        passed: u32,
        kept: u32,
    },
    /// `stake_countersigned`: the commander's countersign at a Stake; `proof`
    /// is what was made kept and gained over its benches together.
    Countersigned {
        seat: SeatId,
        stake: Option<u32>,
        proof: u64,
    },
    /// `bench_lost`, counted a Stake and line: the bench on `line` there
    /// closed `times` times (its last House fell or was relined), losing
    /// `loose` loose proof over them all.
    BenchLost {
        seat: SeatId,
        stake: Option<u32>,
        line: pharmakos_sim::study::Line,
        times: u32,
        loose: u64,
    },
}

impl StudyNote {
    /// The seat whose study the row is.
    pub(crate) const fn seat(&self) -> SeatId {
        match self {
            Self::Entered { seat, .. }
            | Self::CleanBook { seat, .. }
            | Self::Challenges { seat, .. }
            | Self::Countersigned { seat, .. }
            | Self::BenchLost { seat, .. } => *seat,
        }
    }
}

/// One ward that lost its cover during a segment ([`RecapFacts::ward_drops`]):
/// the sim's `ward_dropped`, named as the gateway read it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct WardDrop {
    /// The seat whose ward it was.
    pub(crate) seat: SeatId,
    /// When, in ticks since the segment began.
    pub(crate) after: u32,
    /// The ward's own name, its ordinal.
    pub(crate) ward: u32,
    /// The guarantor that covered it at the tick before, by its ordinal: the
    /// lowest-id one, where there were several.
    pub(crate) guarantor: u32,
    /// Whether that guarantor had fallen by then: `false` when it stood and
    /// its holding no longer reached the ward.
    pub(crate) fell: bool,
}

impl BlastOwn {
    /// What its row is kept by in the record.
    const fn key(&self) -> (u8, u8) {
        (self.seat.raw(), self.armament)
    }
}

impl SentryFire {
    /// What its row is kept by in the record.
    const fn key(&self) -> SentryFireKey {
        (
            self.seat.raw(),
            self.at,
            self.machine,
            self.card,
            self.reading,
        )
    }
}

impl WardDrop {
    /// The record's order: by time, then seat, then guarantor, then ward, so
    /// one guarantor's wards of one moment stand together, each once.
    pub(crate) const fn order(&self) -> (u32, u8, u32, u32) {
        (self.after, self.seat.raw(), self.guarantor, self.ward)
    }
}

/// How often one seat's shells of one armament hit its own during a segment
/// ([`RecapFacts::blast_own`]): the sim's `blast_hit_own`, counted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct BlastOwn {
    /// The seat whose shells they were.
    pub(crate) seat: SeatId,
    /// What fired them, `pharmakos_sim::tables::Armament::id`.
    pub(crate) armament: u8,
    /// How many shells' blasts held the seat's own.
    pub(crate) shells: u32,
    /// How many of the seat's own assets those blasts held, an asset counted
    /// once a blast.
    pub(crate) hits: u32,
}

/// How often one of a seat's Sentries opened fire on one card of its rote
/// during a segment ([`RecapFacts::sentry_fire`]). What is counted is the gun
/// opening on a target, the sim's `fired_on_card`, which it emits each time
/// the gun turns to a new target, and not each shot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SentryFire {
    /// The gun's seat.
    pub(crate) seat: SeatId,
    /// Where the gun stands, in whole voxels, `[x, y, z]`.
    pub(crate) at: [i32; 3],
    /// Which machine it is, `pharmakos_sim::rote::Machine::id` (M3); a
    /// Sentry's in a record read from a save of format version 9 or
    /// earlier, when only a Sentry ran a rote.
    pub(crate) machine: u8,
    /// The card that fired: its place in the rote, from 1.
    pub(crate) card: u8,
    /// The card's reading, `pharmakos_sim::rote::Reading::id` (S4's slice 2):
    /// a card of one rote is told apart from the same place of another
    /// installed later.
    pub(crate) reading: u8,
    /// How many times it opened on a unit of its own seat.
    pub(crate) own: u32,
    /// How many times it opened on another seat's unit.
    pub(crate) other: u32,
}

/// What one count of the recap's gun fire is kept by, as it arrives: the
/// gun's seat, where it stands in whole voxels, its machine
/// (`pharmakos_sim::rote::Machine::id`), the card's place and the card's
/// reading (`pharmakos_sim::rote::Reading::id`).
type SentryFireKey = (u8, [i32; 3], u8, u8, u8);

/// Why [`RecapFacts::band`] tells no band.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum BandError {
    /// The sim's event bus dropped events at this segment, a `settled` among
    /// them, so the ladder the Ledger read cannot be rebuilt: the band is not
    /// told, and the rest of the recap still is.
    FeedLost {
        /// How many events the bus dropped during the segment and at its end.
        dropped: u64,
    },
    /// The sim and this crate disagreeing about the settlement: `INTERNAL`.
    Gateway(Error),
}

impl From<Error> for BandError {
    fn from(error: Error) -> BandError {
        BandError::Gateway(error)
    }
}

/// A segment end whose record was lost with the events the bus dropped
/// ([`Surface::recap_loss`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RecapLoss {
    /// How many events the bus dropped at that segment end.
    pub(crate) dropped: u64,
}

/// One seat's dark beacons at a segment's end ([`RecapFacts::dark`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct DarkAtEnd {
    /// The seat.
    pub(crate) seat: SeatId,
    /// Its living dark beacons, by per-seat ordinal, ascending.
    pub(crate) ordinals: Vec<u32>,
    /// The **shed kW**: the draw the brownout order took off the seat's grid
    /// net of the supply that went dark with it, the sim's own read
    /// ([`pharmakos_sim::power::dark_load`], [`pharmakos_sim::power::DarkLoad::shed`]).
    /// Zero or less when the load has left the dark beacons since the last
    /// settle, or the supply that went dark with them counts again: at least
    /// one of them relights at the next settle unless a gun there arms itself
    /// (decisions-log items 335 (1) and 338 (1)), and the segment ended first.
    pub(crate) shed: Kw,
    /// The seat's headroom as the segment ended, its dark beacons dark
    /// ([`pharmakos_sim::power::DarkLoad::headroom`]): the shed past it is
    /// how far draw would outrun supply with every beacon lit, the recap's
    /// shortfall (decisions-log item 333). `None` for a record read from a
    /// save of format version 13 or older
    /// ([`crate::save::HEADROOM_ABSENT`]), which kept none.
    pub(crate) headroom: Option<Kw>,
}

/// A seat's band at a settlement: its place on the ladder, from 1 for the
/// leader (`gp.api.v1.Settlement.band_rank`), and the band's adjustment to
/// the BMI in whole percent (`band_percent`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Band {
    /// From 1, the leader first.
    pub(crate) rank: u32,
    /// Whole percent, truncated toward zero.
    pub(crate) percent: i32,
}

impl RecapFacts {
    /// The band `seat` was settled at, read through the sim's own
    /// [`pharmakos_sim::economy::ladder_place`] and
    /// [`pharmakos_sim::economy::band_percent`] over the ladder as the Ledger
    /// read it: each living seat's held value less the credit it was then
    /// paid, as `crates/sim/tests/settlement.rs` recovers it (a recap
    /// consumes no tick, and nothing else moves a treasury at that tick's
    /// end). `None` for a seat that was not settled.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when a living seat has no credit or
    /// is missing from the ladder, a subtraction overflows, or the sim's read
    /// refuses: each is the sim and this crate disagreeing about the
    /// settlement it just reported.
    pub(crate) fn band(&self, rules: &RulesTable, seat: SeatId) -> Result<Option<Band>, BandError> {
        if !self.settled.iter().any(|(held, _)| *held == seat) {
            return Ok(None);
        }
        let ladder = self
            .held
            .iter()
            .map(|(held, value)| {
                value
                    .map(|value| {
                        let paid = self
                            .settled
                            .iter()
                            .find(|(settled, _)| settled == held)
                            .map(|(_, credit)| *credit)
                            .ok_or_else(|| match self.dropped {
                                0 => BandError::Gateway(Error::internal(said!(
                                    "seat {} is in the match and the Ledger credited it nothing",
                                    held.raw()
                                ))),
                                dropped => BandError::FeedLost { dropped },
                            })?;
                        value
                            .raw()
                            .checked_sub(paid)
                            .map(Money::new)
                            .ok_or_else(|| {
                                BandError::Gateway(Error::internal(
                                    "a seat's held value less its credit does not fit $",
                                ))
                            })
                    })
                    .transpose()
            })
            .collect::<Result<Vec<Option<Money>>, BandError>>()?;
        let index = self
            .held
            .iter()
            .position(|(held, _)| *held == seat)
            .ok_or_else(|| {
                Error::internal(said!(
                    "the Ledger settled seat {}, which the seat table does not hold",
                    seat.raw()
                ))
            })?;
        let place = ladder_place(&ladder, index)?;
        let rank = place
            .rank
            .checked_add(1)
            .ok_or_else(|| Error::internal("a ladder place does not count from 1"))?;
        let percent = pharmakos_sim::economy::band_percent(rules, place.rank, place.living)
            .map_err(|refused| {
                Error::internal(said!(
                    "the sim's band read refused a settlement: {}",
                    crate::error::engine(&refused)
                ))
            })?;
        Ok(Some(Band { rank, percent }))
    }
}

/// The sim's [`pharmakos_sim::economy::ladder_place`] for the seat at `index`
/// on `ladder`.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the sim's read refuses: the caller
/// built the ladder from the seats in the match and asked of one of them.
pub(crate) fn ladder_place(
    ladder: &[Option<Money>],
    index: usize,
) -> Result<pharmakos_sim::economy::LadderPlace, Error> {
    pharmakos_sim::economy::ladder_place(ladder, index).map_err(|refused| {
        Error::internal(said!(
            "the sim's ladder read refused a seat in the match: {}",
            crate::error::engine(&refused)
        ))
    })
}

impl Surface {
    /// A surface for one match, with one private store per seat.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::InvalidArgument`] for a match id
    /// [`crate::cache::MatchCache::valid_match_id`] refuses -- the same gate the
    /// filesystem uses, applied here so a match whose id could not be written
    /// down never starts -- and for a rules table whose Lull rows are missing
    /// or not positive ([`LullLengths::from_rules`]).
    pub fn new(
        match_id: &str,
        match_seed: u64,
        rules: RulesTable,
        fog: FogPolicy,
        seats: &[SeatId],
    ) -> Result<Surface, Error> {
        if !crate::cache::MatchCache::valid_match_id(match_id) {
            return Err(Error::invalid(said!(
                "`{}` is not a match id this gateway will host",
                pharmakos_proto::json::grammar::quoted(match_id)
            )));
        }
        let lulls = LullLengths::from_rules(&rules)
            .map_err(|why| Error::invalid(crate::error::engine(&why)))?;
        let mut slots: Vec<SeatState> = seats.iter().copied().map(SeatState::new).collect();
        slots.sort_by_key(|slot| slot.seat.raw());
        slots.dedup_by_key(|slot| slot.seat.raw());
        Ok(Surface {
            match_id: match_id.to_owned(),
            match_seed,
            rules,
            lulls,
            time: MatchTime::lobby(),
            tokens: TokenStore::new(),
            fog,
            feed: SegmentFeed::new(match_seed, 0, 0),
            audit: AuditLog::new(),
            limits: Limits::default(),
            answer_cap: pharmakos_proto::transport::MAX_ANSWER_BYTES,
            limiters: Vec::new(),
            in_process: Vec::new(),
            seats: slots,
            host: None,
            feed_anchor: Tick::ZERO,
            lull_remaining_ms: None,
            reported_elapsed_ms: None,
            phase_elapsed: 0,
            lull_offset: 0,
            views: ViewFeed::new(),
            unreported: None,
            last_told: crate::own::LastTold::default(),
            told_standing: standing::ToldStanding::default(),
            pending: Persistence::default(),
            chain: Vec::new(),
            recap: None,
            segment_failures: Vec::new(),
            segment_sentry_fire: std::collections::BTreeMap::new(),
            segment_blast_own: std::collections::BTreeMap::new(),
            segment_ward_drops: Vec::new(),
            segment_study: Vec::new(),
            segment_tampering: Vec::new(),
            segment_reports: Vec::new(),
            segment_heard: Vec::new(),
            recap_heard: None,
            guarantor_names: std::collections::BTreeMap::new(),
            recap_tick: None,
            kept_events: None,
            bus_dropped: 0,
            segment_dropped: 0,
            recap_lost: None,
            preset: Preset::Custom,
            human_seat: None,
            seat_titles: Vec::new(),
            player_library: None,
            stewards: std::collections::BTreeMap::new(),
            recycled: Vec::new(),
            held_memos: Vec::new(),
            held: HeldLines::default(),
            homecomings: Vec::new(),
            end_saved: false,
        })
    }

    /// The same surface, played under `preset`, for a match whose human seat
    /// is `human_seat` -- the config line's (`crate::serve::Config`).
    ///
    /// **Host-side**, and made once, before the surface serves anything: the
    /// host loop calls it on the surface [`Surface::new`] has just built,
    /// before it attaches a match or resumes a save into it ([`crate::serve`]),
    /// and no handler can, since a handler holds the
    /// surface by reference. Every other host -- `gamectl scenario run`, the
    /// bench, the tests -- plays `custom`, which is what [`Surface::new`]
    /// makes.
    #[must_use]
    pub fn with_preset(mut self, preset: Preset, human_seat: Option<SeatId>) -> Surface {
        self.preset = preset;
        self.human_seat = human_seat;
        // Whatever the order a host builds in, the footer is the preset's from
        // here on: `untimed_by_rule` is read from it (`sync_time`), and a
        // surface that already hosts a match is synced again rather than left
        // serving the old preset's footer. No host yet: nothing to sync.
        self.sync_time();
        self
    }

    /// The preset the match is played under.
    #[must_use]
    pub const fn preset(&self) -> Preset {
        self.preset
    }

    /// The seat the person at this machine plays, as the config line said.
    #[must_use]
    pub const fn human_seat(&self) -> Option<SeatId> {
        self.human_seat
    }

    /// Give this match the Push view's test switch, off, for the client
    /// `client` is the token of (M7's `sense2-push`; `crate::unreported`).
    /// **Host-side**, as [`Surface::with_preset`] is: only a host started with
    /// it calls this ([`crate::serve::run_with_unreported_view`]), with the seat
    /// token it minted for its own client, before the surface serves anything.
    /// No handler and no in-process seat reaches it.
    pub fn offer_unreported_view(&mut self, client: Handle) {
        self.unreported = Some(UnreportedView::offered_to(client));
    }

    /// Turn the Push view's test switch on or off, and say so in the audit log,
    /// beside the call's own line, which carries no params.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::NotFound`] in a match that has none.
    fn turn_unreported_view(&mut self, caller: Caller, on: bool) -> Result<(), Error> {
        let switch = self.unreported.as_mut().ok_or_else(|| {
            Error::not_found(
                "this match has no unreported view: its host was not started with the test switch",
            )
        })?;
        switch.turn(on);
        self.audit.record(
            self.time.tick,
            Some(caller.subject),
            Some(caller.handle),
            String::from(if on {
                "turn unreported view on"
            } else {
                "turn unreported view off"
            }),
            Outcome::Ok,
        );
        Ok(())
    }

    /// Keep the player's own library at `folder` (decisions-log item 263):
    /// `save_rote` writes there, and `get_vocabulary` lists its rotes, for the
    /// human seat only. **Host-side**, as [`Surface::with_preset`] is: only
    /// the lobby's host loop calls it ([`crate::serve`]), before the surface
    /// serves anything.
    pub fn keep_player_library(&mut self, folder: std::path::PathBuf) {
        self.player_library = Some(folder);
    }

    /// The seat a feed read is captioned for: the lobby's human seat, read
    /// through its own client's token, and nobody else (the watch pass's W4,
    /// decisions-log item 286). A token the host minted (a built-in seat, an
    /// advisor, the external seat) is never captioned, though an advisor
    /// reads as the human's seat.
    fn captioned(&self, subject: crate::token::Subject, host_minted: bool) -> Option<SeatId> {
        if host_minted {
            return None;
        }
        let seat = subject.seat()?;
        (Some(seat) == self.human_seat).then_some(seat)
    }

    /// Name `seat` in captions by `title`: the host's word for a seat a
    /// built-in operator plays, the title of the doctrine the config line
    /// chose for it, or the operator's own ([`crate::serve::BuiltInSeat::title`]).
    pub fn set_seat_title(&mut self, seat: SeatId, title: crate::strings::SeatTitle) {
        match self.seat_titles.iter_mut().find(|(held, _)| *held == seat) {
            Some((_, held)) => *held = title,
            None => self.seat_titles.push((seat, title)),
        }
    }

    /// `seat`'s name in a caption: its title where the host gave one, else
    /// "Seat N"; a title whose words another seat's title says too is told
    /// apart by the seat's number ("Easy (Seat 2)", "Raider (Seat 1)").
    pub(crate) fn seat_title(&self, seat: SeatId) -> String {
        match self.seat_titles.iter().find(|(held, _)| *held == seat) {
            Some((_, title)) => {
                let shared = self
                    .seat_titles
                    .iter()
                    .any(|(other, held)| *other != seat && held.words() == title.words());
                crate::strings::titled_seat(title, seat, shared)
            }
            None => crate::strings::untitled_seat(seat),
        }
    }

    /// The player's own library, for a call made by `subject`: the folder
    /// when this host keeps one, `subject` is the human seat and the token is
    /// the player's own client's, not one the host minted for itself (an
    /// advisor calls as the seat it advises), `None` otherwise (decisions-log
    /// item 263).
    pub(crate) fn player_library_for(
        &self,
        subject: crate::token::Subject,
        host_minted: bool,
    ) -> Option<&std::path::Path> {
        if host_minted {
            return None;
        }
        let seat = subject.seat()?;
        (Some(seat) == self.human_seat)
            .then_some(self.player_library.as_deref())
            .flatten()
    }

    /// A surface over a **saved** match: the save's planning snapshot put
    /// into `host`, every seat's private store as it was saved, and the match
    /// where the save left it.
    ///
    /// `host` is freshly opened from the save's own config line
    /// ([`crate::host::Host::open_from`]), so its world is the pristine one
    /// the map generator makes; the view encodes its generated map from that
    /// world **before** the snapshot goes in, which is what keeps an edit made
    /// before the save fogged for a seat that could not see it.
    ///
    /// A `lull` save lands in an ordinary Lull, with its notebooks, drafts and
    /// any verified submission. A `sealed` save lands **in its Push**: the
    /// seals are sealed from the restored store through the one path orders
    /// take into a match ([`Surface::begin_push`]'s), and no Lull is offered,
    /// so a client killed mid-Push replays that Push to the same chain and
    /// cannot re-plan what it watched (the wave-6 notes, decision C8).
    /// Where a resume lands is the owner's question D2, taken on the
    /// recommendation and **ruled at the demo** (item 126 (2) (b), register
    /// D-27).
    ///
    /// Every saved seal is **recompiled** and its plan fingerprint recomputed
    /// and compared with the saved one. Both come from the save, so this
    /// catches a damaged file and a canonical form that drifted between
    /// builds, and it does not catch tampering: the cache is plain local state
    /// (AGENTS.md section 7).
    ///
    /// PLACEHOLDER: a resumed Lull's timer starts full — owner, at hardening.
    /// It starts full because the Lull timer is the client's (decisions-log
    /// item 99) and the save does not carry what was left, so quitting buys
    /// planning time.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::InvalidArgument`] for a save that does not fit
    /// this match or does not restore: its seats are not this match's, its
    /// round is not where its snapshot lands, a seal fails its fingerprint or
    /// will not compile, a store is over its bounds, or a `sealed` save does
    /// not hold this round's seal for every seat. As [`Surface::new`] and
    /// [`Surface::attach`] otherwise.
    ///
    /// `continuation` is what the host loop read off the audit log. Its
    /// generation goes into the view's identity
    /// ([`crate::viewfeed::ViewFeed::resumed_after`]), so that no cursor or
    /// entity handle the dead process issued is read as one of this view's;
    /// its last tick is the floor the resumed gateway tick starts at.
    ///
    /// Called on a surface fresh from [`Surface::new`] and, for a Probation
    /// match, [`Surface::with_preset`], so the preset is known before the
    /// first time is synced and the footer's `untimed_by_rule` is right on the
    /// resumed match's first call (S3's `gwu`, fix pass 1: a resume that
    /// applied the preset afterwards served a Probation Lull as a timed one).
    /// The surface's rules table must be the host's own, the one the save was
    /// checked against and the world regenerated under: a different one is
    /// refused, never read beside it.
    pub fn resume(
        self,
        host: Host,
        saved: &SavedMatch,
        continuation: Continuation,
    ) -> Result<Surface, Error> {
        let mut surface = self;
        crate::save::refuse_ended(saved.boundary)?;
        if surface.host.is_some() {
            return Err(Error::internal(
                "a surface resumes a save once, before it hosts any match",
            ));
        }
        if surface.rules.rules_hash() != host.rules().rules_hash() {
            return Err(Error::internal(
                "this surface was made with a rules table other than the one the save's host \
                 regenerated its world under",
            ));
        }
        surface.views.resumed_after(continuation.generation);
        surface.attach(host)?;
        surface.host_mut()?.resume(&saved.snapshot)?;
        let round = surface.host()?.runner().round();
        if saved.round != round {
            return Err(Error::invalid(said!(
                "this save says it is round {} and its planning snapshot is round {}: the \
                 file is damaged",
                saved.round,
                round
            )));
        }

        // Derived: the view, over the world the snapshot restored. Every chunk
        // an edit touched is a modified chunk again, marked at the stamp the
        // attach opened, and the stamp moves on.
        let modified = surface.host()?.world().voxels().modified_indices();
        surface.views.stamp(&modified);
        surface.views.bump();
        surface.eliminate_the_fallen();

        // Saved: the offset that keeps the gateway's tick monotonic. A `lull`
        // save's offset already reaches the tick it was quit at; a `sealed`
        // save's Push is played again from its first tick, and the dead
        // process may have stamped the audit log well into it, so the offset
        // is lifted until the tick is no lower than the last one the log
        // holds.
        surface.lull_offset = saved.lull_offset;
        surface.sync_time();
        let behind = continuation
            .last_tick
            .saturating_sub(surface.time.tick.raw());
        if behind > 0 {
            surface.lull_offset = surface.lull_offset.saturating_add(behind);
            surface.sync_time();
        }
        // A fresh feed, which the save's last Push replaces below.
        surface.begin_segment(round, 0);

        surface.restore_seats(saved)?;
        // The last Push's feed and recap, as the saved Lull held them; a
        // version-3 save holds none, and its Lull shows no Push, as before.
        if let Some(last_push) = saved.last_push.as_ref() {
            surface.restore_last_push(saved.boundary, last_push)?;
        }
        surface.name_sightings()?;
        surface.derive_continuity(round)?;

        if saved.boundary == Boundary::Sealed {
            let every_seat_sealed = surface.seats.iter().all(|slot| {
                slot.sealed
                    .as_ref()
                    .is_some_and(|sealed| sealed.round() == round)
            });
            if !every_seat_sealed {
                return Err(Error::invalid(
                    "a save made as a Push began holds that round's seal for every seat, and this \
                     one does not: the file is damaged",
                ));
            }
            if !surface.seal_and_open_push()? {
                return Err(Error::invalid(
                    "this save's match would not leave its Lull into the Push it was saved at",
                ));
            }
        }
        Ok(surface)
    }

    /// Put every saved seat's notebook, drafts and seal into its store.
    fn restore_seats(&mut self, saved: &SavedMatch) -> Result<(), Error> {
        let ours: Vec<u8> = self.seats.iter().map(|slot| slot.seat.raw()).collect();
        let theirs: Vec<u8> = saved.seats.iter().map(|seat| seat.seat).collect();
        if ours != theirs {
            return Err(Error::invalid(said!(
                "this save holds seats {} and the match it resumes has seats {}: the file is \
                 damaged",
                pharmakos_proto::json::grammar::escaped(&format!("{theirs:?}")),
                pharmakos_proto::json::grammar::escaped(&format!("{ours:?}"))
            )));
        }
        let rules = self.host()?.rules().clone();
        let notebook_max = rules
            .message()
            .verifier
            .as_ref()
            .map(|verifier| verifier.notebook_max_chars)
            .ok_or_else(|| {
                Error::internal(
                    "this rules table has no verifier block, so the notebook has no size",
                )
            })?;
        // Compared as counts, never through a cast that saturates: a notebook
        // of any length past the bound is refused as itself.
        let notebook_bound = usize::try_from(notebook_max).map_err(|_| {
            Error::internal("the notebook's bound does not fit this platform's sizes")
        })?;
        for held in &saved.seats {
            let characters = held.notebook.chars().count();
            if characters > notebook_bound {
                return Err(Error::invalid(said!(
                    "seat {}'s notebook in this save is {} characters, past the {} a seat's \
                     notebook may hold: the file is damaged",
                    held.seat,
                    characters,
                    notebook_bound
                )));
            }
            // The draft rule, the one every door holds (`drafts_hold`).
            crate::surface::planning::drafts_hold(&held.drafts).map_err(|broken| {
                Error::invalid(said!(
                    "seat {}'s drafts in this save break the draft rule: {}: the file is damaged",
                    held.seat,
                    broken.said()
                ))
            })?;
            // Decoded once: checked against its stamp, compiled and priced
            // (`Surface::restored_seal`).
            let sealed = match held.seal.as_ref() {
                None => None,
                Some(seal) => Some(self.restored_seal(held, seal)?),
            };
            if let Some(slot) = self
                .seats
                .iter_mut()
                .find(|slot| slot.seat.raw() == held.seat)
            {
                held.notebook.clone_into(&mut slot.notebook);
                slot.drafts.clone_from(&held.drafts);
                slot.sealed = sealed;
                slot.memos.clone_from(&held.memos);
            }
            // A seat names only other seats' beacons by `e_NN`: a table that
            // names one of its own is not one this gateway wrote.
            let world = self.host()?.world();
            let beacons = world.beacons();
            let own = held.handles.iter().find(|(id, _)| {
                (0..beacons.ids().len()).any(|row| {
                    beacons.ids().get(row) == Some(id)
                        && beacons.seats().get(row) == Some(&held.seat)
                })
            });
            if let Some((id, name)) = own {
                return Err(Error::invalid(said!(
                    "seat {}'s handle table in this save names its own beacon {} as {}: \
                     the file is damaged",
                    held.seat,
                    id,
                    pharmakos_proto::json::grammar::quoted(name)
                )));
            }
            // The seat's `e_NN` names, as they were minted, before this
            // Lull's own minting names only what is new (S3's plan, E1).
            self.views
                .restore_foreign_beacon_names(Viewer::Seat(SeatId::new(held.seat)), &held.handles)
                .map_err(|error| {
                    Error::invalid(said!(
                        "seat {}'s handle table in this save does not restore: {}: the file is \
                         damaged",
                        held.seat,
                        error.said()
                    ))
                })?;
        }
        Ok(())
    }

    /// Draft continuity after a resume: the carried draft, if this round has
    /// one, re-verified against the same frozen snapshot it was verified
    /// against when the Lull opened -- so the same report.
    fn derive_continuity(&mut self, round: u32) -> Result<(), Error> {
        let seats: Vec<SeatId> = self.seats.iter().map(|slot| slot.seat).collect();
        for seat in seats {
            let carried = self
                .seat_state(Subject::Seat(seat), seat)?
                .draft(CARRIED_DRAFT_ID)
                .filter(|draft| draft.round == round)
                .map(|draft| draft.playbook_jsonc.clone());
            let Some(playbook) = carried else {
                continue;
            };
            let report = self.verify_for(seat, &playbook, Depth::Full)?;
            self.seat_state_mut(Subject::Seat(seat), seat)?.continuity = Some(Continuity {
                draft_id: String::from(CARRIED_DRAFT_ID),
                qualifies: report.qualifies,
                diagnostics: diagnostic_count(&report)?,
                report_hash: report.report_hash,
            });
        }
        Ok(())
    }

    /// What the host loop has to write into the private match cache: a
    /// `sealed` save and every seat's seal when a Push has begun, and the
    /// chain of every segment that has ended since the last take.
    ///
    /// **Host-side**: the host loop takes it after every job and writes it
    /// through [`crate::cache`]; no method handler names it
    /// (`tests/confinement.rs`). A host that never takes it -- `gamectl
    /// scenario run`, the tests -- holds one save and one set of seals at a
    /// time, replaced each Push, and the chains of the segments it played.
    pub fn take_persistence(&mut self) -> Persistence {
        std::mem::take(&mut self.pending)
    }

    /// A `lull` save of the match as it stands, for the host loop to write
    /// when the control pipe reaches end of file during a Lull.
    ///
    /// **Host-side**, like [`Surface::take_persistence`].
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::PhaseClosed`] outside a Lull -- no saving
    /// mid-Push (spec section 3) -- and [`crate::error::Code::Internal`] when
    /// the snapshot will not encode. A seal's text is not read: its plan
    /// fingerprint is the one it carries ([`Sealed::plan_fingerprint`]).
    pub fn lull_save(&self) -> Result<SavedMatch, Error> {
        if self.host()?.runner().phase() != MatchPhase::Lull {
            return Err(Error::phase_closed(
                "a match is saved at a Lull boundary, and this one is not in a Lull",
            ));
        }
        self.saved_match(Boundary::Lull)
    }

    /// The match as a save holds it.
    fn saved_match(&self, boundary: Boundary) -> Result<SavedMatch, Error> {
        // No save while a tick is open or a host-filed order waits for the next
        // tick: a save holds no queue (S2's plan, E2 and E30).
        self.host()?.check_savable()?;
        let round = self.host()?.runner().round();
        let snapshot = self.snapshot_bytes()?;
        let mut seats: Vec<SavedSeat> = Vec::with_capacity(self.seats.len());
        for slot in &self.seats {
            // The fingerprint the seal carries: no seal's text is read here.
            let seal = slot.sealed.as_ref().map(|sealed| SavedSeal {
                playbook_jsonc: sealed.playbook_jsonc().to_owned(),
                round: sealed.round(),
                filed_by_the_gateway: sealed.filed_by_the_gateway(),
                report_hash: sealed.report_hash().to_vec(),
                plan_fingerprint: sealed.plan_fingerprint(),
            });
            seats.push(SavedSeat {
                seat: slot.seat.raw(),
                notebook: slot.notebook.clone(),
                drafts: slot.drafts.clone(),
                seal,
                handles: self.views.foreign_beacon_names(Viewer::Seat(slot.seat)),
                memos: slot.memos.clone(),
            });
        }
        Ok(SavedMatch {
            boundary,
            round,
            // What this Lull has spent so far is carried too, so a resumed
            // match's tick starts where this one's stood (the phase's own
            // clock is reset and re-reported).
            lull_offset: self.lull_offset.saturating_add(self.phase_elapsed),
            snapshot,
            seats,
            last_push: Some(self.last_push(boundary)?),
        })
    }

    /// The match this surface hosts.
    #[must_use]
    pub fn match_id(&self) -> &str {
        &self.match_id
    }

    /// The match seed, which is also the map seed.
    #[must_use]
    pub const fn match_seed(&self) -> u64 {
        self.match_seed
    }

    /// Where the match is in time.
    #[must_use]
    pub const fn time(&self) -> MatchTime {
        self.time
    }

    /// The host moves the match on. The gateway never advances time itself: it
    /// has no clock to advance it by (AGENTS.md section 4.5).
    pub fn set_time(&mut self, time: MatchTime) {
        self.time = time;
    }

    /// The fog policy, for a host that is about to eliminate a seat or end the
    /// match.
    #[must_use]
    pub fn fog(&mut self) -> &mut FogPolicy {
        &mut self.fog
    }

    /// The token store, for the lobby.
    #[must_use]
    pub fn tokens(&mut self) -> &mut TokenStore {
        &mut self.tokens
    }

    /// The audit log.
    #[must_use]
    pub fn audit(&mut self) -> &mut AuditLog {
        &mut self.audit
    }

    /// Set the rate limits, for a host or a test that wants tighter ones than
    /// the PLACEHOLDER defaults.
    ///
    /// A token registered with [`Surface::register_in_process`] keeps its own.
    pub fn set_limits(&mut self, limits: Limits) {
        self.limits = limits;
        self.limiters.clear();
    }

    /// Lower the largest answer this surface sends below
    /// `pharmakos_proto::transport::MAX_ANSWER_BYTES`: for a test that needs
    /// a real call's answer withheld (a `submit_plan`, whose in-budget answers
    /// all fit) without building one of 12 MiB. Never raised past the cap.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::InvalidArgument`] for a cap past
    /// `MAX_ANSWER_BYTES`.
    pub fn lower_answer_cap(&mut self, cap: usize) -> Result<(), Error> {
        if cap > pharmakos_proto::transport::MAX_ANSWER_BYTES {
            return Err(Error::invalid(said!(
                "an answer cap of {} bytes is past the {} this gateway sends",
                cap,
                pharmakos_proto::transport::MAX_ANSWER_BYTES
            )));
        }
        self.answer_cap = cap;
        Ok(())
    }

    /// Mark a token as one the host minted for itself, with its own rate limit
    /// and, for an advisor, a scratch view feed ([`InProcess`]).
    ///
    /// **Host-side, and reached by no method handler**: `tests/confinement.rs`
    /// bans the name from every handler module. The token is still
    /// authenticated, scoped, phase-checked, fog-filtered and audited on every
    /// call; this changes the numbers its limiter counts against, and where an
    /// advisor's `get_view` is answered from, and nothing else.
    pub fn register_in_process(&mut self, handle: Handle, treatment: InProcess) {
        self.in_process.retain(|(held, _)| *held != handle);
        self.in_process.push((handle, treatment));
        self.in_process.sort_by_key(|(held, _)| held.raw());
        // A limiter made before the token was registered was made at the
        // default numbers; the next call makes it again at these.
        self.limiters.retain(|(held, _)| *held != handle);
    }

    /// How the host treats a token, if it minted it for itself.
    fn in_process_of(&self, handle: Handle) -> Option<InProcess> {
        self.in_process
            .iter()
            .find(|(held, _)| *held == handle)
            .map(|(_, treatment)| *treatment)
    }

    /// Keep, from now on, every event the sim's bus reports, whole, for the
    /// host to take with [`Surface::take_kept_events`] (decisions-log item
    /// 258). The feed carries a line's kind, words and audience; a host that
    /// counts what its lines' values say, `gamectl match tally`'s replay,
    /// reads them here. Host-side: no handler reaches it, and nothing is kept
    /// unless the host asks, so a match no host asked this of allocates
    /// nothing for it. A host that asks takes what was kept as it goes, as
    /// the tally's runner does after every tick, or the list grows with the
    /// match.
    pub fn keep_events(&mut self) {
        self.kept_events.get_or_insert_with(Vec::new);
    }

    /// Move every event kept since the last take onto the end of `into`, in
    /// the order the bus reported them; nothing when the host never asked for
    /// them to be kept ([`Surface::keep_events`]).
    pub fn take_kept_events(&mut self, into: &mut Vec<pharmakos_sim::events::Event>) {
        if let Some(kept) = self.kept_events.as_mut() {
            into.append(kept);
        }
    }

    /// Start a new segment: a new feed, a new snapshot, and every cursor from
    /// the old segment now stale.
    pub fn begin_segment(&mut self, round: u32, segment: u32) {
        self.feed = SegmentFeed::new(self.match_seed, round, segment);
        self.recycled.clear();
        self.held_memos.clear();
        // What the last segment's events counted for its recap was taken when
        // that segment ended. Anything still here is a segment's whose end
        // the bus dropped (`take_drops`), every event of its closing drain
        // that survived included: it is that lost record's, and is never told
        // as the new segment's.
        self.segment_failures.clear();
        self.segment_sentry_fire.clear();
        self.segment_blast_own.clear();
        self.segment_ward_drops.clear();
        self.segment_study.clear();
        self.segment_tampering.clear();
        self.segment_reports.clear();
        self.segment_heard.clear();
        self.guarantor_names.clear();
        if let Some(host) = self.host.as_ref() {
            name_guarantors(host.world(), &mut self.guarantor_names);
        }
        // The anchor is the SIM's tick, never [`MatchTime::tick`]: an event's
        // `at_ms` is game milliseconds since the segment began, and the sim
        // stamps its events with sim ticks. `MatchTime::tick` also counts the
        // Lull (see [`Surface::sync_time`]), and subtracting one from the other
        // would date every line of the feed by however long the Lull ran.
        self.feed_anchor = self
            .host
            .as_ref()
            .map_or(self.time.tick, |host| host.runner().tick());
    }

    // ---------------------------------------------------------------------
    // The match host
    // ---------------------------------------------------------------------

    /// Host a match on this surface.
    ///
    /// The opening events -- `match_started` and `lull_opened` -- are drained
    /// onto the first segment's feed here, so a client that connects before the
    /// first Push still reads how the match began.
    ///
    /// # The seat lists have to agree, and this is where that is checked
    ///
    /// A surface's seats come from [`Surface::new`] and a world's from the
    /// lobby's [`pharmakos_sim::world::WorldConfig`], and before T13b nothing
    /// compared them: a surface holding a seat the world has not got was inert,
    /// because nothing the surface did ever reached the world with a seat id.
    /// Sealing does. A mismatch would now be found at
    /// [`Surface::begin_push`] — as [`crate::error::Code::Internal`], one phase
    /// after it was made, with the safe playbooks already filed — so it is
    /// refused here instead, where the two lists are being put together and the
    /// message can name both counts.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::InvalidArgument`] when a match is already hosted:
    /// a surface hosts one match, and replacing it would leave every cursor,
    /// every draft and every sealed playbook pointing at a world that is gone.
    /// And [`crate::error::Code::InvalidArgument`] for a host whose world does
    /// not have every seat this surface was built for.
    pub fn attach(&mut self, host: Host) -> Result<(), Error> {
        if self.host.is_some() {
            return Err(Error::invalid(
                "this surface already hosts a match; a second one is a second surface",
            ));
        }
        let in_world = host.world().seats().len();
        if let Some(beyond) = self
            .seats
            .iter()
            .find(|slot| u32::from(slot.seat.raw()) >= in_world)
        {
            return Err(Error::invalid(said!(
                "this surface was built for seat {} and the match it is being given has {} \
                 seats: a seat the world has not got can be sealed for, and nothing would play it",
                beyond.seat.raw(),
                in_world
            )));
        }
        let round = host.runner().round();
        self.bus_dropped = host.world().event_bus().dropped();
        self.host = Some(host);
        self.sync_time();
        self.begin_segment(round, 0);
        // The view opens over the world it is a view of: the generated map is
        // encoded once here and every keyframe of the match is served from it.
        // Minting the view's id here is also what makes every cursor issued
        // before this call stale, which is the answer T17's restore needs.
        {
            let Surface {
                views,
                host,
                match_id,
                match_seed,
                ..
            } = self;
            if let Some(host) = host.as_ref() {
                views.attach(host.world().voxels(), match_id, *match_seed)?;
            }
        }
        self.absorb_events()
    }

    /// The view feed, to read. The watch handler is the only thing that writes
    /// it, and no client reaches it except through `get_view`.
    #[must_use]
    pub const fn views(&self) -> &ViewFeed {
        &self.views
    }

    /// Game milliseconds since the current segment opened -- the epoch
    /// `gp.api.v1.Event.at_ms` and `gp.api.v1.GetViewResponse.at_ms` share, so
    /// that a recording can interleave view frames and feed events on one
    /// clock (S7). Zero in a Lull, because a Lull spends no game time.
    #[must_use]
    pub fn segment_elapsed_ms(&self) -> Ms {
        self.host.as_ref().map_or(Ms::ZERO, |host| {
            Ms::from_ticks(host.runner().tick().since(self.feed_anchor))
        })
    }

    /// True when a match is hosted.
    #[must_use]
    pub const fn has_host(&self) -> bool {
        self.host.is_some()
    }

    /// The hosted match, to read.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when no match is hosted. `INTERNAL`
    /// rather than `PHASE_CLOSED`: a lobby that let a seat call a match method
    /// before starting a match is a host that went wrong, and nothing the
    /// caller did could have avoided it.
    pub fn host(&self) -> Result<&Host, Error> {
        self.host
            .as_ref()
            .ok_or_else(|| Error::internal("this gateway is not hosting a match"))
    }

    /// The hosted match, to drive.
    ///
    /// # Errors
    ///
    /// As [`Surface::host`].
    pub fn host_mut(&mut self) -> Result<&mut Host, Error> {
        self.host
            .as_mut()
            .ok_or_else(|| Error::internal("this gateway is not hosting a match"))
    }

    /// The client's answer to "how long is left in this Lull".
    ///
    /// The gateway reads no clock (AGENTS.md section 4.5, decisions-log item
    /// 99), so the Lull's timer lives on the walled side of the wall and
    /// reaches this crate as a call. During a Push the number is **not** this
    /// one: game time decides, and [`Surface::sync_time`] computes it from the
    /// segment's own ticks.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::InvalidArgument`] in a Probation match, whose
    /// Lulls are untimed (S3's plan, E7): a countdown is refused whichever
    /// door it arrives by, this host-side one as `report_host_clock`, so the
    /// rule does not rest on which hosts set a preset.
    pub fn set_phase_remaining_ms(&mut self, remaining: Ms) -> Result<(), Error> {
        if self.preset.untimed_lulls() {
            return Err(Error::invalid(said!(
                "this is a `{}` match, whose Lulls are untimed: no countdown is set on one, and \
                 this sets {} ms",
                self.preset.name(),
                remaining.raw()
            )));
        }
        self.lull_remaining_ms = Some(remaining);
        self.sync_time();
        Ok(())
    }

    /// The host's own clock for the phase the match is in, as
    /// `report_host_clock` reports it.
    ///
    /// `elapsed` is host time spent in the **current** phase and is what moves
    /// [`MatchTime::tick`] in every phase that spends no sim tick;
    /// `remaining` is what the `_status` footer shows as left, which only a
    /// Lull has.
    ///
    /// # The input is client-attested, and is bounded rather than trusted
    ///
    /// The gateway has no clock to check this against (AGENTS.md section
    /// 4.5), and the rate limiter counts in the ticks this number moves. So
    /// the two properties a clock has are required rather than assumed:
    /// **monotone within a phase** -- time already spent is not un-spent --
    /// and **no single report further on than
    /// [`crate::surface::control::MAX_CLOCK_STEP_MS`]**, which turns "one call
    /// refills any number of windows" into "a client that stalled reports in
    /// steps". Both are refused rather than clamped, and the refusal is
    /// audited like any other.
    ///
    /// `remaining` is bounded by the same argument from the other end. It is
    /// not a budget the limiter spends, but it **is** what every seat reads
    /// off the `_status` footer as the time it has left to plan, so an
    /// unbounded one would let the lobby tell a seat its Lull lasts a day.
    /// The bound is the Lull's own declared length for the round the match is
    /// on ([`Surface::lull_length`]): `rules.match.first_lull_ms` for round
    /// 1's Lull and `rules.match.lull_ms` for every later one -- tuning values
    /// read from the rules table and not constants of this crate's (AGENTS.md
    /// section 12) -- and it is refused rather than clamped like the other
    /// three. The bound is always the **current** round's Lull: in a Push or
    /// a recap the round has not moved on yet, so it is that round's Lull, not
    /// the next one's. `report_host_clock` refuses a non-zero countdown
    /// outside a Lull before it gets here (`serve_report_host_clock`), and a
    /// countdown reported outside a Lull is not kept.
    ///
    /// This is the report **with** a countdown: a Lull it reaches is timed
    /// from then on, even at 0. A report of the elapsed time alone goes
    /// through `Surface::report_clock` with no countdown, and leaves a Lull
    /// untimed (S1-11).
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::InvalidArgument`] for a negative, backwards or
    /// jumping clock, and for a countdown longer than the Lull itself.
    pub fn set_host_clock(&mut self, elapsed: Ms, remaining: Ms) -> Result<(), Error> {
        self.report_clock(elapsed, Some(remaining))
    }

    /// [`Surface::set_host_clock`], with the countdown optional: `None` is a
    /// host that reported only the time it has spent in the phase, which
    /// says nothing about a countdown, so the countdown stays as it was last
    /// reported -- and a Lull no host has put a countdown on stays untimed,
    /// rather than reading as a timer at 0 that ran out (S1's plan, decision
    /// 12; the register's S1-11).
    ///
    /// # Errors
    ///
    /// As [`Surface::set_host_clock`].
    pub(crate) fn report_clock(&mut self, elapsed: Ms, remaining: Option<Ms>) -> Result<(), Error> {
        if elapsed.raw() < 0 || remaining.is_some_and(|remaining| remaining.raw() < 0) {
            return Err(Error::invalid(
                "a clock is reported in game milliseconds and neither figure is ever negative",
            ));
        }
        let last = self.reported_elapsed_ms.unwrap_or(Ms::ZERO);
        if elapsed < last {
            return Err(Error::invalid(said!(
                "this phase's clock was last reported at {} ms and this report is {} ms: time \
                 already spent in a phase is not un-spent, and a backwards clock is refused \
                 rather than clamped",
                last.raw(),
                elapsed.raw()
            )));
        }
        let step = elapsed.raw().saturating_sub(last.raw());
        if step > crate::surface::control::MAX_CLOCK_STEP_MS {
            return Err(Error::invalid(said!(
                "one report may carry this phase's clock at most {} ms further on and this \
                 carries it {} ms; after a long stall, report in steps",
                crate::surface::control::MAX_CLOCK_STEP_MS,
                step
            )));
        }
        // E7: a Probation match's Lulls are untimed, so a report that puts a
        // countdown on one is refused, naming the preset -- never clamped, and
        // never taken and ignored.
        if self.preset.untimed_lulls()
            && self.time.phase == Phase::Lull
            && let Some(remaining) = remaining
        {
            return Err(Error::invalid(said!(
                "this is a `{}` match, whose Lulls are untimed: a report carries no \
                 `remaining_ms` in its Lull, and this one carries {} ms",
                self.preset.name(),
                remaining.raw()
            )));
        }
        let lull = self.lull_length(self.time.round);
        if let Some(remaining) = remaining
            && remaining > lull
        {
            return Err(Error::invalid(said!(
                "`remaining_ms` is what is left of a Lull and this round's Lull is {} ms long; \
                 this reports {} ms left, which is refused rather than clamped",
                lull.raw(),
                remaining.raw()
            )));
        }
        self.reported_elapsed_ms = Some(elapsed);
        if self.time.phase == Phase::Lull
            && let Some(remaining) = remaining
        {
            self.lull_remaining_ms = Some(remaining);
        }
        self.sync_time();
        Ok(())
    }

    /// How long the Lull that opens round `round` is declared to be:
    /// `rules.match.first_lull_ms` for round 1 and `rules.match.lull_ms` for
    /// every round after it ([`LullLengths::for_round`]).
    ///
    /// The host reads it to tell the gateway a Lull's whole length when it
    /// spends no host time in one (`gamectl scenario run`, `gamectl seat
    /// doctor`; AGENTS.md section 4.5), so a host and the gateway can never
    /// disagree about which row a round's Lull is.
    #[must_use]
    pub const fn lull_length(&self, round: u32) -> Ms {
        self.lulls.for_round(round)
    }

    /// True when every seat of the match has said it is ready.
    ///
    /// What the host polls to decide whether to end the Lull early. The other
    /// way a Lull ends is the client's timer, which is why this is a question
    /// rather than an action.
    #[must_use]
    pub fn all_ready(&self) -> bool {
        !self.seats.is_empty() && self.seats.iter().all(|seat| seat.ready)
    }

    /// True when `seat` has said it is ready; false for a seat this match has
    /// not got.
    ///
    /// What the external seat's host asks, through its driver
    /// (`headless::leave_lull`, the one caller, which is why this is not
    /// public): a
    /// headless match has no Lull timer, so its Lull ends when the seat played
    /// from outside says it may. One seat's flag, and nothing else of its
    /// state: the notebook, the drafts and the submission stay behind
    /// [`Surface::seat_state`]'s gate.
    #[must_use]
    pub(crate) fn seat_is_ready(&self, seat: SeatId) -> bool {
        self.seats
            .iter()
            .any(|slot| slot.seat == seat && slot.ready)
    }

    /// Open a Lull: carry last round's playbook forward, re-verify it against
    /// the new snapshot, and clear every ready flag.
    ///
    /// Spec section 13, "Draft continuity". The re-verification happens **here**
    /// rather than when the editor asks, because "straight away" is the whole
    /// promise: a player opening the editor should already be looking at what
    /// last round invalidated.
    ///
    /// Called by the host after [`Surface::end_recap`], and after
    /// [`Surface::attach`] for the opening Lull -- where it carries nothing,
    /// because there is no last round.
    ///
    /// # Errors
    ///
    /// As [`Surface::host`], and [`crate::error::Code::Internal`] when the
    /// frozen snapshot will not encode.
    pub fn open_lull(&mut self) -> Result<(), Error> {
        self.absorb_events()?;
        self.sync_time();
        let round = self.host()?.runner().round();
        // Before anything is verified against this Lull's snapshot: the
        // handles its scopes spell sightings with.
        self.name_sightings()?;
        let seats: Vec<SeatId> = self.seats.iter().map(|seat| seat.seat).collect();
        for seat in seats {
            self.carry_draft_forward(seat, round)?;
        }
        for seat in &mut self.seats {
            seat.ready = false;
            // Last round's advice was about last round's snapshot. The host
            // asks again once this Lull is open (`crate::serve`).
            seat.advice = None;
        }
        // A Lull opening is a moment a view can change without a tick: the
        // phase moved, and the recap's world is now the planning world.
        self.views.bump();
        Ok(())
    }

    /// Begin the Push: file the safe playbook for a seat that sealed nothing,
    /// **seal every seat's plan into the match**, open a fresh segment feed,
    /// and step the runner into the Push.
    ///
    /// Returns false when the runner was not in a Lull, **and does nothing at
    /// all in that case**.
    ///
    /// # The order of these five steps is the whole of the method
    ///
    /// 0. **Refuse out of phase, before touching anything.** The answer a host
    ///    that asked twice gets is `Ok(false)`, and it has been since T13. The
    ///    seal step below would otherwise reach it first and turn it into
    ///    [`crate::error::Code::Internal`] — blaming a seat for the host's
    ///    phase mistake — *after* the safe playbooks had been filed and the
    ///    running segment's feed replaced. The review found that; the guard is
    ///    the answer, and the `Internal` at step 4 keeps the case it is
    ///    actually described for: a refusal the phase did not predict.
    /// 1. **Drain** whatever the last phase left on the bus, onto the feed it
    ///    belongs to.
    /// 2. **File the safe playbook** for every seat whose seal is not this
    ///    round's (spec section 14). After this every seat of the match has a
    ///    [`Sealed`], so step 4 is unconditional.
    /// 3. **Open the segment's feed**, so that the `plan_sealed` lines land on
    ///    the segment they are the opening of rather than on the one that has
    ///    just closed.
    /// 4. **Seal**, in ascending seat id, while the runner is still in its Lull
    ///    — which is the only phase [`pharmakos_sim::runner::Runner::seal_playbook`]
    ///    accepts. The plans were compiled at submit, so nothing here can fail
    ///    for a reason a seat could have fixed: a refusal at this point is the
    ///    gateway's own bug and is [`crate::error::Code::Internal`]
    ///    (decisions-log item 103 (1)).
    /// 5. **Open the Push.**
    ///
    /// # Errors
    ///
    /// As [`Surface::host`], plus [`crate::error::Code::Internal`] when a
    /// filed safe playbook will not compile or the runner refuses a seal, and
    /// while a phased tick is open ([`Surface::phased_step`]): refused here
    /// before the runner is asked, with an audit line with no subject (`open
    /// push`), and the runner's own typed `MidTick` refusal behind it
    /// (decisions-log item 145), so a control handler never reads it as "not
    /// in a Lull".
    pub fn begin_push(&mut self) -> Result<bool, Error> {
        self.refuse_mid_tick("open push", "open a Push")?;
        self.seal_and_open_push()
    }

    /// Refuse a host transition while a phased tick is open (S2's plan, E30).
    /// The refusal is an audit line, host-side as `save sealed`'s is, under
    /// `action` (`open push`, `end recap`): it is the host's own bug, and
    /// one the log should show rather than only the caller.
    fn refuse_mid_tick(&mut self, action: &str, what: &str) -> Result<(), Error> {
        if self.host()?.runner().tick_is_open() {
            let error = Error::internal(said!(
                "this match would not {}: a tick is open between two of its phases",
                pharmakos_proto::json::grammar::quoted(what)
            ));
            let tick = self.time.tick;
            self.audit.refused(tick, None, None, action, &error);
            return Err(error);
        }
        Ok(())
    }

    /// [`Surface::begin_push`]'s body, which [`Surface::resume`] shares for a
    /// `sealed` save: one path for orders into a match, whether they were
    /// submitted in this process or saved by the last one.
    ///
    /// After the Push opens, the **`sealed` save** and every seat's seal are
    /// put in the pending slot the host loop writes from (the wave-6 notes,
    /// decision C8: "after every seal is final and the safe playbooks are
    /// filed, before the first tick"). A save that cannot be built is an
    /// audit line and not a refusal: the Push has already begun, and a match
    /// that would not start because its save would not encode would be a
    /// worse failure than a missing save.
    fn seal_and_open_push(&mut self) -> Result<bool, Error> {
        if self.host()?.runner().phase() != MatchPhase::Lull {
            return Ok(false);
        }
        self.absorb_events()?;
        let round = self.host()?.runner().round();
        self.file_safe_playbooks(round)?;
        self.begin_segment(round, 0);
        self.announce_filings(round)?;
        let plans = self.plans_for_round();
        self.host_mut()?.seal_plans(plans)?;
        let started = self.host_mut()?.begin_push()?;
        if started {
            self.close_phase();
            self.views.bump();
            let room = self.host()?.world().shot_room();
            self.views.open_push_shots(room);
            let stakes = self.host()?.world().beacons().ids().len();
            self.views.open_push_challenges(stakes);
            let world = self.host()?.world();
            let opened = world.tick();
            let told_standing = standing::ToldStanding::open(world);
            self.last_told = crate::own::LastTold::open(world);
            self.told_standing = told_standing;
            self.held.open_push(opened);
            self.persist_push(round);
        }
        self.sync_time();
        self.absorb_events()?;
        Ok(started)
    }

    /// Tell each seat the gateway filed a playbook for this round, in that
    /// seat's own feed: the first line of the segment, just above the
    /// `plan_sealed` the seal itself reports.
    ///
    /// Decision 8 of S1's plan (ruled by item 128) and the demo's F5: a
    /// timeout's filing used to read exactly like the player's own seal. A
    /// gateway-originated line rather than a sim event, because filing is the
    /// gateway's act (spec section 14) and the sim never knows who wrote a
    /// plan; private, because whether a seat planned is its own business.
    ///
    /// The line says what ended the Lull where the gateway can tell
    /// (decisions-log item 143 (4); S3's `gwu`), in this order:
    ///
    /// 1. the seat's own Ready with nothing sealed
    ///    ([`crate::strings::SAFE_PLAYBOOK_FILED_ON_READY`]), which wins over a
    ///    countdown at 0 as well, the seat's own act being the better
    ///    explanation;
    /// 2. "the Lull ran out" ([`crate::strings::SAFE_PLAYBOOK_FILED_RAN_OUT`])
    ///    when the **last** countdown the host reported for this Lull was 0,
    ///    which the client's rig reports once before it calls `end_lull`;
    /// 3. "the Lull ended" ([`crate::strings::SAFE_PLAYBOOK_FILED`]) for every
    ///    other end: the lobby's `end_lull` with time left, a last report
    ///    above 0 (a 0 the host then reported time after is not the last), a
    ///    host that reported only its elapsed time or nothing.
    ///
    /// Read from `lull_remaining_ms`, the host's own last report, which
    /// [`Surface::close_phase`] clears only after this runs: the gateway reads
    /// no clock (AGENTS.md section 4.5). A Probation match takes no countdown
    /// (E7), so its filings read Ready or "ended", never "ran out".
    ///
    /// The last reported countdown is not in a save (the save container is a
    /// contract and does not carry it), so a Lull resumed after a reported 0
    /// and ended with no new 0 files the neutral line; a 0 reported after the
    /// resume runs out as usual (`tests/probation.rs`,
    /// `a_resumed_lull_forgets_a_countdown_of_0`).
    fn announce_filings(&mut self, round: u32) -> Result<(), Error> {
        let ran_out = self.lull_remaining_ms == Some(Ms::ZERO);
        let filed: Vec<(SeatId, &'static str)> = self
            .seats
            .iter()
            .filter(|slot| {
                slot.sealed
                    .as_ref()
                    .is_some_and(|sealed| sealed.round() == round && sealed.filed_by_the_gateway())
            })
            .map(|slot| {
                let line = if slot.ready {
                    crate::strings::SAFE_PLAYBOOK_FILED_ON_READY
                } else if ran_out {
                    crate::strings::SAFE_PLAYBOOK_FILED_RAN_OUT
                } else {
                    crate::strings::SAFE_PLAYBOOK_FILED
                };
                (slot.seat, line)
            })
            .collect();
        for (seat, line) in filed {
            self.feed.publish(
                Event {
                    at_ms: Ms::ZERO,
                    kind: Kind::new(SAFE_PLAYBOOK_FILED_KIND)?,
                    text: line.to_owned(),
                    audience: Audience::Private(seat),
                    memo: None,
                    place: None,
                    seen_ms: None,
                    brought_to: None,
                    caption: None,
                    out_of_touch: false,
                },
                Witnesses::NONE,
            )?;
        }
        Ok(())
    }

    /// Put the save of a match that has just ended in the pending slot: an
    /// `ended` save, which replaces the final round's `sealed` one on disk so
    /// a resume is refused rather than replaying the final Push
    /// ([`Boundary::Ended`]).
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the save cannot be built. The
    /// match has ended in memory, and a tick cannot be un-stepped, so the
    /// refusal is audited, carried to the host loop
    /// ([`Persistence::unsaved`]), which answers the call that stepped the
    /// match with it, says what the disk holds and stops, and returned to
    /// the caller that stepped the match.
    fn persist_end(&mut self) -> Result<(), Error> {
        let round = self.host()?.runner().round();
        match self.saved_match(Boundary::Ended) {
            Ok(saved) => {
                self.pending.save = Some(saved);
                self.end_saved = true;
                Ok(())
            }
            Err(cause) => Err(self.unsaved(
                "save ended",
                said!(
                    "the `ended` save of round {} could not be built ({})",
                    round,
                    cause.said()
                ),
            )),
        }
    }

    /// The tripwire at the recap's close: a match that has ended with no
    /// `ended` save written (an end no tick reported, `end_recap`'s doc says
    /// why none is reachable today) is a typed refusal, audited and carried to
    /// the host loop, which stops on it ([`Surface::unsaved`]), never silence.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when no `ended` save was written.
    fn ended_unsaved_tripwire(&mut self) -> Result<(), Error> {
        if self.end_saved {
            return Ok(());
        }
        let round = self.host()?.runner().round();
        Err(self.unsaved(
            "save ended",
            said!(
                "the match ended as round {}'s recap closed, an end no tick reported, and no `ended` save was written",
                round
            ),
        ))
    }

    /// A save the disk needed and could not have: audited under `action`,
    /// put where the host loop stops on it ([`Persistence::unsaved`]), and
    /// answered as the typed refusal to return. The words say what could
    /// not be built and why, and nothing about the disk: the host loop reads
    /// what the disk holds from the cache and adds it.
    fn unsaved(&mut self, action: &str, why: pharmakos_proto::json::grammar::Said) -> Error {
        let error = Error::internal(why);
        let tick = self.time.tick;
        self.audit.refused(tick, None, None, action, &error);
        self.pending.unsaved = Some(error.clone());
        error
    }

    /// Put a beginning Push's save and seals in the pending slot, and make
    /// room for its chain.
    ///
    /// A `sealed` save that cannot be built is audited and carried to the
    /// host loop ([`Surface::unsaved`]), which answers the call that began
    /// the Push with it, says what the disk holds and stops. The Push has
    /// begun in memory by then and is not un-begun: a host with no loop
    /// behind it (a test, the walled harness) plays on, and writes nothing
    /// to a disk.
    fn persist_push(&mut self, round: u32) {
        self.pending.sealed = self
            .seats
            .iter()
            .filter_map(|slot| {
                slot.sealed
                    .as_ref()
                    .filter(|sealed| sealed.round() == round)
                    .map(|sealed| SealedFile {
                        seat: slot.seat,
                        round,
                        playbook_jsonc: sealed.playbook_jsonc().to_owned(),
                    })
            })
            .collect();
        match self.saved_match(Boundary::Sealed) {
            Ok(saved) => self.pending.save = Some(saved),
            Err(cause) => {
                // Carried in `pending.unsaved`, which the host loop reads;
                // the Push has begun and its caller is not refused.
                let _carried = self.unsaved(
                    "save sealed",
                    said!(
                        "the `sealed` save of round {} could not be built ({})",
                        round,
                        cause.said()
                    ),
                );
            }
        }
        // Reserved once, here, so that recording the chain allocates nothing
        // on the tick's hot path ([`Surface::step`]).
        let ticks = self.host.as_ref().map_or(0, |host| {
            host.runner().world().match_state().segment_ticks()
        });
        self.chain.clear();
        self.chain
            .reserve(usize::try_from(ticks).unwrap_or(0).saturating_add(1));
    }

    /// Every seat's sealed plan, in ascending seat id.
    ///
    /// Ascending because the order a match is given its orders in is part of
    /// what makes a match reproducible (AGENTS.md section 4.6): the seals emit
    /// events and reset per-seat state, and "ties to the lowest seat id" is the
    /// project's standing convention. `self.seats` is held sorted by
    /// [`Surface::new`], and this sorts again rather than relying on that from
    /// a distance.
    ///
    /// A seat with nothing sealed is skipped rather than defaulted, which after
    /// [`Surface::file_safe_playbooks`] means no seat at all — but this is also
    /// what a caller gets before a match has a Lull behind it, and a `None`
    /// there is "nothing to file", not "file nothing".
    ///
    /// **This is also what a restore calls** (T17, closing T13b's
    /// PLACEHOLDER). A plan is an *input* and is not in a snapshot (T11: "the
    /// sim is a pure function of (map seed, playbooks, rules hash) and an input
    /// is not state"), so a runner restored from a save has the interpreter's
    /// *state* back and no plans behind it. [`Surface::resume`] restores every
    /// saved seal into this store -- recompiled, its plan fingerprint compared
    /// with the saved one -- and a `sealed` save is then sealed from here,
    /// after the restore and before the first tick, exactly as a Push begun in
    /// this process is.
    fn plans_for_round(&self) -> Vec<(SeatId, Plan)> {
        let mut plans: Vec<(SeatId, Plan)> = self
            .seats
            .iter()
            .filter_map(|seat| {
                seat.sealed.as_ref().map(|sealed| {
                    let mut plan = sealed.plan().clone();
                    // S2's `atk`: an Attack target named by an `e_NN` handle
                    // is pinned at the seal (decisions-log item 13) to the
                    // beacon the handle names for this seat now, the names
                    // the seat planned with (item 148 (3) (a)).
                    let viewer = Viewer::Seat(seat.seat);
                    plan.pin_foreign(|handle| {
                        self.views
                            .foreign_beacon_id(
                                viewer,
                                &pharmakos_sim::tables::foreign_beacon_name(handle),
                            )
                            .map(pharmakos_sim::tables::BeaconId::new)
                    });
                    (seat.seat, plan)
                })
            })
            .collect();
        plans.sort_by_key(|(seat, _)| seat.raw());
        plans
    }

    /// One tick of the Push, with the events it produced on the feed, the fog
    /// policy brought up to date, and the view feed stamped.
    ///
    /// # Three things happen after the tick, and all three are one sentence
    ///
    /// **The fog policy follows the world.** Spec section 12 unlocks a seat's
    /// fog on elimination and everyone's at match end, and no token is
    /// reissued for either. Match end had a caller since T13;
    /// [`FogPolicy::eliminate`] had none at all until T16a, so a seat that
    /// lost its last beacon went on seeing a fogged world for the rest of the
    /// match.
    ///
    /// **The view feed is stamped.** `VoxelStore::settled()` is the sim's own
    /// answer to "which chunks did this tick write", refreshed inside the tick
    /// that wrote them, so the gateway asks rather than deriving. The stamp
    /// moves first and the chunks are marked at the new stamp, so a cursor
    /// issued before this tick is strictly older than anything it wrote.
    ///
    /// **Neither is hashed.** Both are derived state; see
    /// [`crate::viewfeed`].
    ///
    /// # Errors
    ///
    /// As [`Surface::host`].
    pub fn step(&mut self) -> Result<Option<TickReport>, Error> {
        let report = self.host_mut()?.step()?;
        self.after_tick(report)
    }

    /// One tick of the Push **phase by phase**, for the walled harness
    /// (`crates/bench`, S2's plan, E30), or `None` outside a Push: the entry
    /// to [`Host::phased_tick`], through which the tick is run one phase per
    /// call, control coming back between phases, and finished with the same
    /// bookkeeping as [`Surface::step`]. **Host-side**: no handler and no
    /// dispatch arm reaches it (`tests/confinement.rs`).
    ///
    /// # Errors
    ///
    /// As [`Surface::host`] and [`Host::phased_tick`].
    pub fn phased_step(&mut self) -> Result<Option<SurfaceTick<'_>>, Error> {
        let open = self.host_mut()?.phased_tick()?.is_some();
        Ok(open.then_some(SurfaceTick { surface: self }))
    }

    /// What every tick's end owes the surface: the clock, the feed, the
    /// private replay's chain, the fog and the view stamp.
    fn after_tick(&mut self, report: Option<TickReport>) -> Result<Option<TickReport>, Error> {
        self.sync_time();
        self.absorb_events()?;
        if report.is_some() {
            self.note_shots()?;
            let Surface {
                last_told,
                told_standing,
                host,
                ..
            } = self;
            if let Some(host) = host.as_ref() {
                last_told.note(host.world());
                told_standing.note(host.world(), last_told);
            }
        }

        // Counted rather than collected, and read row by row rather than
        // gathered into a `Vec`: this is the hot path `advance_push` runs up
        // to 1 200 times in one call, on the one thread that owns the
        // surface, so it allocates nothing.
        let unlocked_before = self.fog.unlocked_count();
        let ended_before = self.fog.ended();
        if let Some(report) = report {
            if report.match_ended {
                self.fog.end_match();
            }
            // The private replay's chain (the wave-6 notes, decision C11):
            // room was reserved when the Push began, so this allocates nothing
            // until the segment ends and the chain is handed on.
            self.chain.push((report.tick, report.hash));
            if report.segment_ended {
                let round = self
                    .host
                    .as_ref()
                    .map_or(self.time.round, |host| host.runner().round());
                let ticks = std::mem::take(&mut self.chain);
                self.pending.chains.push(SegmentChain { round, ticks });
            }
        }
        self.eliminate_the_fallen();
        self.tell_held_lines(report.is_some_and(|report| report.segment_ended))?;
        self.issue_held_memos()?;
        let policy_moved =
            self.fog.unlocked_count() != unlocked_before || self.fog.ended() != ended_before;

        // The Push is over, and with it what the test switch shows.
        if report.is_some_and(|report| report.segment_ended)
            && let Some(switch) = self.unreported.as_mut()
        {
            switch.close();
        }
        {
            let Surface {
                views,
                unreported,
                host,
                ..
            } = self;
            for feed in each_feed(views, unreported) {
                if report.is_some() || policy_moved {
                    feed.bump();
                }
                if let Some(host) = host.as_ref() {
                    feed.stamp(host.world().voxels().settled());
                }
            }
        }
        // The match's end, where the sim reports it: the `ended` save that
        // replaces the final round's `sealed` one, once.
        if report.is_some_and(|report| report.match_ended) && !self.end_saved {
            self.persist_end()?;
        }
        Ok(report)
    }

    /// Lift the fog of every seat the world says is no longer standing.
    ///
    /// Read from [`pharmakos_sim::tables::SeatTable::is_alive`], which is the
    /// sim's own rule (T10: `Standing` / `Fallen` / `Unplaced`, and only
    /// `Fallen` is elimination), rather than from a rule of this crate's.
    /// [`FogPolicy::eliminate`] is idempotent, so a seat already unlocked
    /// costs a set lookup and nothing else.
    ///
    /// Does nothing when no match is hosted: a lobby has eliminated nobody.
    /// The two fields are borrowed apart rather than gathered through a
    /// `Vec`, because this runs once a tick.
    fn eliminate_the_fallen(&mut self) {
        let Surface { fog, host, .. } = self;
        let Some(host) = host.as_ref() else {
            return;
        };
        let seats = host.world().seats();
        for row in 0..seats.seats().len() {
            if seats.is_alive(row) {
                continue;
            }
            if let Some(raw) = seats.seats().get(row).copied() {
                fog.eliminate(SeatId::new(raw));
            }
        }
    }

    /// End the recap. Returns false when the runner was not in a recap.
    ///
    /// # Errors
    ///
    /// As [`Surface::host`], and [`crate::error::Code::Internal`] while a
    /// phased tick is open, as [`Surface::begin_push`], audited the same way.
    pub fn end_recap(&mut self) -> Result<bool, Error> {
        self.refuse_mid_tick("end recap", "end its recap")?;
        let ended = self.host_mut()?.end_recap()?;
        if ended && self.host()?.runner().phase() == MatchPhase::Ended {
            // Spec section 12 unlocks the fog at match end. Since S1's `fixs`
            // lane the round limit is decided at the last round's final tick
            // by the final audit, so [`Surface::step`]'s unlock has already
            // fired for it, as it always did for the one-tick rule's ends.
            // This is kept for a world restored into its last recap
            // undecided (a snapshot taken there by an earlier build), whose
            // round limit the sim still decides when that recap closes;
            // `end_match` is idempotent. (Found by T16a's own
            // acceptance test, when every round-limit end came through here.)
            self.fog.end_match();
            // No save is made here. Every end this build reaches is reported
            // at the match's final tick, where [`Surface::after_tick`] makes
            // the `ended` save (`tests/last_push.rs`,
            // `every_end_is_reported_at_its_final_tick`). The sim's arm that
            // decides an end only as its recap closes (`Runner::end_recap`'s
            // `!announced`) is unreachable today: it is reached by a world
            // restored into an undecided last recap, which no save of this
            // build holds (a save is made in a Lull, as a Push begins or as
            // the match ends, never in a recap, and an ended one does not
            // resume). Should it be reached, the tripwire says so and stops
            // the host rather than leave the final round's `sealed` save on
            // disk as if the match went on.
            self.ended_unsaved_tripwire()?;
        }
        if ended {
            // The recap's own reported clock is the recap's; the Lull that
            // opens next counts from whatever its client says. What the recap
            // spent is folded into the offset here, which is what keeps
            // `MatchTime::tick` monotonic across the boundary.
            self.close_phase();
            self.views.bump();
        }
        self.sync_time();
        self.absorb_events()?;
        self.tell_held_lines(false)?;
        self.issue_held_memos()?;
        Ok(ended)
    }

    /// The frozen planning snapshot's bytes, which are a hashed input of every
    /// verifier report (spec section 11).
    ///
    /// # Errors
    ///
    /// As [`Surface::host`], and [`crate::error::Code::Internal`] when the
    /// snapshot will not encode.
    pub fn snapshot_bytes(&self) -> Result<Vec<u8>, Error> {
        self.host()?
            .runner()
            .frozen()
            .snapshot()
            .to_bytes()
            .map_err(|error| {
                Error::internal(said!(
                    "the frozen snapshot would not encode: {}",
                    crate::error::engine(&error)
                ))
            })
    }

    /// One seat's sealed order.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::NoQualifyingPlan`] when the seat has sealed
    /// nothing -- the one code spec section 12 names for exactly this -- and
    /// [`crate::error::Code::ForbiddenScope`] when the subject is anybody but
    /// that seat.
    pub fn sealed_plan(&self, subject: Subject, seat: SeatId) -> Result<&Sealed, Error> {
        self.seat_state(subject, seat)?
            .sealed
            .as_ref()
            .ok_or_else(|| {
                Error::new(
                    crate::error::Code::NoQualifyingPlan,
                    said!("seat {} has sealed nothing this round", seat.raw()),
                )
            })
    }

    /// Read the match's own clock off the runner.
    ///
    /// Phase, round and the coming segment's length are facts of the match.
    /// `phase_remaining_ms` is two different things and is treated as two: in a
    /// **Push** it is game time, computed from the segment's own ticks; in a
    /// **Lull** or a recap it is the client's timer, because the gateway has no
    /// clock to count one with.
    ///
    /// # The tick counts the Lull too, and that is not a clock read
    ///
    /// A Lull consumes **no sim tick** (T10: the Lull and the recap end on the
    /// host's word), so a gateway whose tick were the runner's alone would sit
    /// at one tick for a whole three-minute Lull -- and everything this crate
    /// counts in ticks would sit with it. The rate limiter would give a seat
    /// [`crate::limit::CALLS_PER_TICK`] calls for the entire planning phase, to
    /// an editor that verifies on every edit (spec section 13); the audit log
    /// would stamp every call of the Lull with the same tick; a token's expiry
    /// would not move.
    ///
    /// So the tick here is the runner's **plus every tick of host time no sim
    /// tick covered**, derived from two numbers the gateway is given rather
    /// than from a clock it read: the Lull's declared length
    /// ([`Surface::lull_length`]: round 1's `rules.match.first_lull_ms`, every
    /// later round's `rules.match.lull_ms`), and the client's own answer to how
    /// much of it is left
    /// ([`Surface::set_phase_remaining_ms`]). That is decisions-log item 99's
    /// arrangement exactly -- "the Lull's timer stays on the client side of the
    /// wall" and what reaches the gateway is the host's answer, in ticks of
    /// host time it is given.
    ///
    /// # It is monotonic, and that is the whole of the arithmetic
    ///
    /// A Lull's elapsed ticks are **carried**, not recomputed: while a Lull
    /// runs they accumulate in `lull_elapsed` as a high-water mark, and when
    /// the Lull ends [`Surface::begin_push`] folds them into `lull_offset`,
    /// which never comes back down. Without that fold the reported tick would
    /// fall by a whole Lull -- 3 600 ticks at a three-minute one -- the instant
    /// the Push began, and [`RateLimiter::admit`] says in as many words that it
    /// treats a backwards tick as the host going wrong and refuses to refill a
    /// budget from it. A seat would get one tick's worth of calls for a whole
    /// Push. So: `runner.tick() + lull_offset + lull_elapsed`, in every phase,
    /// and the sum only ever rises.
    ///
    /// Two consequences, both deliberate. [`MatchTime::tick`] is **not** the
    /// sim's tick, so anything that has to be in sim-tick space reads
    /// `host.runner().tick()` instead -- [`Surface::begin_segment`] is the one
    /// place that does. And the derivation applies to the **Lull** and to no
    /// other phase: a Lull's length means nothing measured against a recap,
    /// which has no declared length at all and simply holds the tick still for
    /// as long as it lasts.
    ///
    /// # No countdown is told apart from one that ran out
    ///
    /// `untimed` is the footer's answer to "is `phase_remaining_ms` a timer at
    /// all" (`gp.api.v1.Status.untimed`; S1's plan, decision 12, the register's
    /// S1-11). The lobby, a recap and an ended match have no declared length
    /// and are untimed; a Push is game time and never is; and a Lull is timed
    /// once its host has reported a countdown for it, which is the only
    /// evidence the gateway has of one, because the Lull's timer is the
    /// client's (decisions-log item 99). A Lull no host has put a countdown on
    /// -- before the first report that carries one, or one run with no timer
    /// at all, as a Probation Lull is, whose host reports only the time it
    /// spends (`report_host_clock` with no `remaining_ms`) -- reads `untimed`
    /// rather than a 0 a client would show as a timer that ran out.
    ///
    /// `untimed_by_rule` tells those two apart (`gp.api.v1.Status.
    /// untimed_by_rule`; S3's `gwu`): it is true in a Lull of a match whose
    /// preset gives its Lulls no countdown ([`Preset::untimed_lulls`], the
    /// Probation preset's, E7), and nowhere else, so a client starts no
    /// countdown for that Lull, while a fresh `custom` Lull is `untimed` only
    /// until its host's first countdown. It reads the preset and nothing
    /// else: no clock, and nothing steps.
    fn sync_time(&mut self) {
        let Some(host) = self.host.as_ref() else {
            return;
        };
        let runner = host.runner();
        let state = runner.world().match_state();
        let phase = match runner.phase() {
            MatchPhase::Lull => Phase::Lull,
            MatchPhase::Push => Phase::Push,
            MatchPhase::Recap => Phase::Recap,
            MatchPhase::Ended => Phase::Ended,
        };
        let in_push = runner.phase() == MatchPhase::Push;
        let in_lull = runner.phase() == MatchPhase::Lull;
        let reported = self.lull_remaining_ms;
        // Outside a Push the figure is the client's own report, and 0 when
        // there is none; `untimed` is what says that 0 is no countdown rather
        // than one that ran out (S1-11, ruled by decision 12).
        // A Probation Lull has no countdown by rule (E7): it is the one cause
        // of `untimed` the preset decides, so it is said apart, and it implies
        // `untimed` by construction rather than by the refusals that keep a
        // countdown off it.
        let (untimed, untimed_by_rule) =
            untimed_pair(runner.phase(), self.preset.untimed_lulls(), reported);
        let remaining = if in_push {
            let elapsed = runner.tick().since(state.segment_started());
            Ms::from_ticks(state.segment_ticks().saturating_sub(elapsed))
        } else {
            reported.unwrap_or(Ms::ZERO)
        };
        let lull_ms = self.lulls.for_round(runner.round()).raw();
        // In a Push the sim's own tick is the clock. Outside one, the host's
        // own report is taken first -- it is phase-neutral and is what a recap
        // and an ended match have -- and the Lull's countdown is the older
        // derivation kept for a client that reports only that (item 99's
        // arrangement, and what `set_phase_remaining_ms` still does).
        let elapsed_in_phase = if in_push {
            0
        } else if let Some(spent) = self.reported_elapsed_ms {
            spent.to_ticks_floor()
        } else {
            match (in_lull, reported) {
                (true, Some(left)) => {
                    Ms::new(lull_ms.saturating_sub(left.raw()).max(0)).to_ticks_floor()
                }
                _ => 0,
            }
        };
        let sim_tick = runner.tick().raw();
        let carried = self.lull_offset;
        self.phase_elapsed = self.phase_elapsed.max(elapsed_in_phase);
        self.time = MatchTime {
            // The sim's tick, plus every tick of host time no sim tick covered.
            // See the method's own doc for why that is not a clock read, and
            // why it is a running total rather than this Lull's own figure.
            tick: Tick::new(
                sim_tick
                    .saturating_add(carried)
                    .saturating_add(self.phase_elapsed),
            ),
            phase,
            phase_remaining_ms: remaining,
            segment_length_ms: runner.frozen().coming_segment_ms(),
            round: runner.round(),
            untimed,
            untimed_by_rule,
        };
    }

    /// A phase that consumes no sim tick is over: carry what it spent, and
    /// forget its clock.
    ///
    /// Folding `phase_elapsed` into `lull_offset` is what keeps
    /// [`MatchTime::tick`] monotonic (see [`Surface::sync_time`]); clearing
    /// the two reported figures is what stops the next phase reporting the
    /// last one's leftover as its own, and what lets the monotone check in
    /// [`Surface::set_host_clock`] start again from zero.
    fn close_phase(&mut self) {
        self.lull_offset = self.lull_offset.saturating_add(self.phase_elapsed);
        self.phase_elapsed = 0;
        self.lull_remaining_ms = None;
        self.reported_elapsed_ms = None;
    }

    /// Drain the sim's event bus onto the segment feed.
    ///
    /// The translation is the fog filter's input, and [`Surface::audience_of`]
    /// decides it kind by kind.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the sim emits a kind this crate's
    /// [`Kind`] rule refuses, which would mean the two spellings of item 97's
    /// rule had drifted apart; and when a kind that is one seat's private
    /// business arrives naming no seat, because there is then nobody it may
    /// be shown to and showing it to everybody is the wrong default.
    fn absorb_events(&mut self) -> Result<(), Error> {
        self.homecomings.clear();
        let Some(host) = self.host.as_mut() else {
            return Ok(());
        };
        let drained = host.drain_events();
        if let Some(kept) = self.kept_events.as_mut() {
            kept.extend(drained.iter().copied());
        }
        let ended = drained
            .iter()
            .any(|event| event.kind == pharmakos_sim::events::EventKind::SegmentEnded);
        if drained.is_empty() {
            // The tick path's common case: nothing to stamp or publish, and
            // nothing allocated (`after_tick`'s promise).
            return self.count_drops(ended);
        }
        // Who witnessed each world event: the world's sensors that tell their
        // seat what they see, as the tick that emitted the batch left them
        // (one tick a batch, `after_tick`), read where they stand rather than
        // copied ([`WorldSight`], [`crate::feed::Witnesses`]). Private lines
        // and announcements need no sight.
        let sight = WorldSight::of(host.world());
        // Beside each, whether the line is about a thing of its owner's that is
        // out of touch, which its owner too is told only as a witness
        // ([`stamp_of`]).
        let mut stamps: Vec<(Witnesses, bool)> = Vec::with_capacity(drained.len());
        // What a killing shot's firer saw (item 258): its line names another
        // seat's victim only where its seat sees the place it fell, as that
        // victim's own world line is fogged there.
        let mut shot_sights: Vec<crate::strings::ShotSight> = Vec::with_capacity(drained.len());
        // Where each private line's event happened, where its seat may be
        // told (decisions-log item 279): the seat saw the place as the event
        // reached the bus, by the same sight that stamps a world line's
        // witnesses, the line is the word of a look at it ([`told_place`]), or
        // its fog is lifted. A place the seat was not told is withheld, never
        // guessed ([`Event::place`]).
        let mut places: Vec<Option<pharmakos_proto::gp::v1::Voxel>> =
            Vec::with_capacity(drained.len());
        for event in &drained {
            let audience = Self::audience_of(event);
            let stamp = match &audience {
                Ok(audience) => {
                    let seats = self.seats.iter().map(|slot| slot.seat);
                    let of = (event, audience);
                    stamp_of(host, &self.fog, &self.last_told, sight, seats, of)?
                }
                Err(_) => (Witnesses::NONE, false),
            };
            places.push(match &audience {
                Ok(audience) => match private_place(audience, event.at, &self.fog, &sight) {
                    Some(at) => Some(at),
                    None => told_place(host.world(), event)?,
                },
                Err(_) => None,
            });
            shot_sights.push(shot_sight(event, &self.fog, &sight));
            self.last_told.note_loss(host.world(), event, stamp);
            stamps.push(stamp);
        }
        let captions = crate::caption::of_batch(&drained, &shot_sights);
        let held = self.hold_untold(&drained, &stamps, &places)?;
        let anchor = self.feed_anchor;
        self.count_drops(ended)?;
        let refreshed = refreshes_by_seat(&drained);
        let mut refresh_said: Vec<SeatId> = Vec::new();
        // A dark Stake's memo promises drones re-homing; a seat this batch
        // eliminates has none to re-home (decision 4's reading).
        let eliminated: Vec<SeatId> = drained
            .iter()
            .filter(|event| event.kind == pharmakos_sim::events::EventKind::SeatEliminated)
            .filter_map(|event| event.seat)
            .collect();
        for (((((event, (stamp, out_of_touch)), shot_sight), place), caption), held) in drained
            .into_iter()
            .zip(stamps)
            .zip(shot_sights)
            .zip(places)
            .zip(captions)
            .zip(held)
        {
            if held {
                continue;
            }
            self.tell_the_mark_scanned(&event)?;
            self.note_for_the_recap(&event, Told::AsItHappened)?;
            let at_ms = Ms::from_ticks(event.tick.since(anchor));
            // A Survey's refreshes of one tick are one line a seat, not one a
            // sighting (item 155 (3) 6's flood): the first stands for the rest.
            let times = self.times_told(&event, &refreshed, at_ms)?;
            let Some(text) = line_text(
                &event,
                &refreshed,
                &mut refresh_said,
                shot_sight,
                place.is_some(),
                times,
            ) else {
                continue;
            };
            if let Some(times) = times {
                self.note_late_report(&event, times, place, &refreshed)?;
            }
            let line = Event {
                at_ms,
                kind: kind_of(event.kind)?,
                text,
                audience: Self::audience_of(&event)?,
                memo: None,
                place,
                seen_ms: times.map(|times| times.seen),
                brought_to: None,
                caption,
                out_of_touch,
            };
            self.publish_at(line, (event.seat, event.told_at), stamp)?;
            self.issue_or_hold_memo(event, (stamp, out_of_touch), at_ms, &eliminated)?;
        }
        Ok(())
    }

    /// Publish `line`, told to `seat` at the Stake `stake` where one is named
    /// (M7's `sense1b3`): it then names the Stake's place, and its caption is
    /// the homecoming's ([`Surface::homecoming`]).
    ///
    /// # Errors
    ///
    /// As [`SegmentFeed::publish`] and [`Surface::host`].
    fn publish_at(
        &mut self,
        mut line: Event,
        (seat, stake): (Option<SeatId>, Option<BeaconId>),
        stamp: Witnesses,
    ) -> Result<(), Error> {
        if let (Some(seat), Some(stake)) = (seat, stake) {
            line.brought_to = self.place_of_stake(stake)?;
            line.caption = self.homecoming(seat, stake)?;
        }
        self.feed.publish(line, stamp)
    }

    /// Remember who saw each shot the tick just run fired (decisions-log item
    /// 289): the seats a sensor told of the gun's place as it fired, by
    /// the same sight that stamps a world line's witnesses
    /// ([`Witnesses::of`]), and the gun's own seat while the gun is in touch
    /// (M7's `sense2-push`). The test switch's feed, while there is one, is
    /// told by every sensor of a seat's own, and of every shot of its own.
    /// Read as the tick settles, as a world line's witnesses are. Nothing is
    /// read or written on a tick that fired nothing, the tick path's common
    /// case; only a tick that played is read, never a step outside a Push.
    ///
    /// # Errors
    ///
    /// As [`Witnesses::of`], and [`crate::error::Code::Internal`] for a shot
    /// of an asset with no slot, or a slot past the Push's.
    fn note_shots(&mut self) -> Result<(), Error> {
        let Surface {
            views,
            unreported,
            host,
            seats,
            last_told,
            ..
        } = self;
        let Some(host) = host.as_ref() else {
            return Ok(());
        };
        let mut unreported = unreported.as_mut().and_then(UnreportedView::feed_mut);
        let world = host.world();
        if world.shots().is_empty() {
            return Ok(());
        }
        let sight = WorldSight::of(world);
        let tick = world.tick();
        for shot in world.shots() {
            // A shot is told at its place, as every world event is, and to its
            // own seat as any other is told it unless the gun is in touch.
            let audience = Audience::World {
                owner: None,
                at: crate::view::voxel_of(shot.at),
                top: pharmakos_sim::sight::rows::Height::PLACE,
            };
            let theirs = || seats.iter().map(|slot| slot.seat);
            let mut witnesses = Witnesses::of(&sight, theirs(), &audience)?;
            if !last_told.asset_out(world, shot.asset) {
                witnesses = witnesses.with(shot.seat)?;
            }
            let slot = world
                .shot_slot(shot.asset)
                .ok_or_else(|| Error::internal("the sim listed a shot of an asset with no slot"))?;
            views.note_shot((slot, shot.asset.raw()), tick, witnesses)?;
            if let Some(feed) = unreported.as_deref_mut() {
                let seen = Witnesses::of(&EverySensor::of(world), theirs(), &audience)?;
                feed.note_shot((slot, shot.asset.raw()), tick, seen.with(shot.seat)?)?;
            }
        }
        Ok(())
    }

    /// [`Surface::issue_memo`] for `event`, stamped with who witnessed it and
    /// whether it is about a thing out of touch; or, for a Stake that fell so
    /// where its seat did not see it, hold the event back, since the memo would
    /// tell the seat of a fall it has not heard of
    /// ([`Surface::issue_held_memos`]).
    ///
    /// # Errors
    ///
    /// As [`Surface::issue_memo`].
    fn issue_or_hold_memo(
        &mut self,
        event: pharmakos_sim::events::Event,
        (witnesses, out_of_touch): (Witnesses, bool),
        at_ms: Ms,
        eliminated: &[SeatId],
    ) -> Result<(), Error> {
        let untold = out_of_touch && event.seat.is_some_and(|seat| !witnesses.contains(seat));
        if untold && event.kind == pharmakos_sim::events::EventKind::BeaconDestroyed {
            self.held_memos.push(event);
            return Ok(());
        }
        self.issue_memo(&event, at_ms, eliminated)
    }

    /// Issue the memo of each fall held back from its seat
    /// ([`Surface::issue_or_hold_memo`]) that the seat is told of by now: a sensor
    /// that tells it sees the empty place, or the recap is over, or its fog is
    /// lifted. At the time it is told, not that of the fall. None for a seat
    /// that is out by then, as [`Surface::issue_memo`] says.
    ///
    /// # Errors
    ///
    /// As [`Surface::host`] and [`Surface::issue_memo`].
    fn issue_held_memos(&mut self) -> Result<(), Error> {
        if self.held_memos.is_empty() {
            return Ok(());
        }
        let runner = self.host()?.runner();
        let phase = runner.phase();
        let at_ms = Ms::from_ticks(runner.world().tick().since(self.feed_anchor));
        let out = self.fog.eliminated();
        for event in std::mem::take(&mut self.held_memos) {
            let waits = event.seat.is_some_and(|seat| {
                crate::own::told_by_report(Viewer::Seat(seat), phase, &self.fog)
            }) && event
                .subject
                .is_some_and(|subject| self.last_told.fell_untold(subject));
            if waits {
                self.held_memos.push(event);
            } else {
                self.issue_memo(&event, at_ms, &out)?;
            }
        }
        Ok(())
    }

    /// Issue the memo `event` is the first trigger of, for the human seat of a
    /// Probation match, onto that seat's own feed, right after its trigger
    /// (S3's plan, E5; decision 4). Once a match: a memo the seat holds is
    /// never issued again, the ones a save restored included. Nothing in a
    /// `custom` match, or in a match no person plays. No dark Stake for a seat
    /// `eliminated` in the same batch: the memo promises its drones re-home,
    /// and an eliminated seat's disband (decision 4's reading).
    ///
    /// # Errors
    ///
    /// As [`SegmentFeed::publish`], and [`crate::error::Code::Internal`] when
    /// the human seat is not one of the match's.
    fn issue_memo(
        &mut self,
        event: &pharmakos_sim::events::Event,
        at_ms: Ms,
        eliminated: &[SeatId],
    ) -> Result<(), Error> {
        if self.preset != Preset::Probation {
            return Ok(());
        }
        let Some(seat) = self.human_seat else {
            return Ok(());
        };
        // A beacon the seat recycled reaches the bus as `beacon_recycled` and
        // then `beacon_destroyed`: its own act, and no dark Stake.
        if event.kind == pharmakos_sim::events::EventKind::BeaconRecycled
            && event.seat == Some(seat)
            && let Some(subject) = event.subject
        {
            self.recycled.push(subject);
            return Ok(());
        }
        let Some(memo) = Memo::triggered_by(event, seat) else {
            return Ok(());
        };
        // The round of the segment the trigger fell in: the feed is opened
        // for it ([`Surface::begin_segment`]).
        let round = self.feed.round();
        if memo == Memo::DarkStake
            && (eliminated.contains(&seat)
                || event
                    .subject
                    .is_some_and(|subject| self.recycled.contains(&subject)))
        {
            return Ok(());
        }
        let slot = self
            .seats
            .iter_mut()
            .find(|slot| slot.seat == seat)
            .ok_or_else(|| {
                Error::internal(said!(
                    "the human seat {} is not one of this match's seats",
                    seat.raw()
                ))
            })?;
        if slot.memos.iter().any(|issued| issued.memo == memo) {
            return Ok(());
        }
        slot.memos.push(crate::probation::Issued {
            memo,
            round: Some(round),
        });
        self.feed.publish(
            Event {
                at_ms,
                kind: Kind::new(crate::probation::LEDGER_MEMO_KIND)?,
                text: memo.text(&self.rules)?,
                audience: Audience::Private(seat),
                memo: Some(memo),
                place: None,
                seen_ms: None,
                brought_to: None,
                caption: None,
                out_of_touch: false,
            },
            Witnesses::NONE,
        )
    }

    /// Hold the private lines of one drained batch whose machine is out of touch
    /// ([`crate::held::placing`]), and say which they are: none in a Lull, and
    /// none of a seat whose fog is lifted. A credit waits with the killing shot
    /// it is for; one of another seat's killing shot, or of none, is told where
    /// its seat saw the victim fall, waits for its seat's machines out of touch
    /// that did, and where nobody did is never told. A thing of a seat's own that
    /// fell where the seat did not see it leaves a line of its loss, beside the
    /// world's line of it.
    ///
    /// Called once the batch's losses are read ([`crate::own::LastTold::note_loss`]).
    ///
    /// # Errors
    ///
    /// As [`HeldLines::hold`], [`Surface::ward_drop_of`] and
    /// [`ViewFeed::note_challenge`].
    fn hold_untold(
        &mut self,
        drained: &[pharmakos_sim::events::Event],
        stamps: &[(Witnesses, bool)],
        places: &[Option<pharmakos_proto::gp::v1::Voxel>],
    ) -> Result<Vec<bool>, Error> {
        use pharmakos_sim::events::EventKind;
        let mut held = vec![false; drained.len()];
        let mut shots: Vec<(SeatId, AssetId, Vec<Bearer>)> = Vec::new();
        for ((event, stamp), held) in drained.iter().zip(stamps).zip(held.iter_mut()) {
            if event.kind == EventKind::LossReported
                && let Some(subject) = event.subject
            {
                self.held.forget_loss(subject);
            }
            let Some(line) = self.untold(event, *stamp)? else {
                continue;
            };
            *held = line.of != Of::Loss;
            if let (EventKind::KillingShot, Some(shot)) = (
                event.kind,
                pharmakos_sim::events::KillingShot::of_value(event.value),
            ) {
                shots.push((line.seat, shot.victim, line.bearers.clone()));
            }
            self.held.hold(line)?;
        }
        let shot = |seat: SeatId, victim: AssetId| {
            drained.iter().any(|event| {
                event.kind == EventKind::KillingShot
                    && event.seat == Some(seat)
                    && pharmakos_sim::events::KillingShot::of_value(event.value)
                        .is_some_and(|shot| shot.victim == victim)
            })
        };
        for ((event, place), held) in drained.iter().zip(places).zip(held.iter_mut()) {
            let (EventKind::KillCredited, Some(seat), Some(victim)) =
                (event.kind, event.seat, event.subject)
            else {
                continue;
            };
            if !self.told_by_report(seat)? {
                continue;
            }
            let bearers = shots
                .iter()
                .find(|(of, killed, _)| (*of, *killed) == (seat, victim))
                .map(|(.., bearers)| bearers.clone());
            let world = self.host()?.world();
            let bearers = match bearers {
                Some(bearers) => bearers,
                None if place.is_some() || shot(seat, victim) => continue,
                None => crate::held::witnesses_of(world, seat, event),
            };
            let mut line = HeldLine::new(world, (seat, event), Part::Enemy, bearers);
            line.credit = Credit {
                shared: drained.iter().any(|other| {
                    other.kind == event.kind
                        && other.subject == event.subject
                        && other.seat != event.seat
                }),
                commander: victim.tag() == AssetId::TAG_UNIT
                    && self.seats.iter().any(|slot| {
                        world
                            .commander_of(slot.seat)
                            .map(pharmakos_sim::tables::UnitId::raw)
                            == Some(victim.index())
                    }),
            };
            *held = true;
            if line.bearers.is_empty() {
                self.held.lose(&line)?;
            } else {
                self.held.hold(line)?;
            }
        }
        Ok(held)
    }

    /// How many private lines the gateway let go for want of room since the
    /// match began or was resumed ([`crate::held::HELD_LINES_A_SEAT`]).
    ///
    /// Host-side: no handler tells a seat of it.
    #[must_use]
    pub const fn held_lines_dropped(&self) -> u64 {
        self.held.dropped()
    }

    /// Whether `seat` is told its own things by their last reports now
    /// ([`crate::own::told_by_report`]).
    fn told_by_report(&self, seat: SeatId) -> Result<bool, Error> {
        let phase = self.host()?.runner().phase();
        Ok(crate::own::told_by_report(
            Viewer::Seat(seat),
            phase,
            &self.fog,
        ))
    }

    /// The line `event` leaves held, `stamp` as [`stamp_of`] gives it, or `None`
    /// where there is none to hold ([`Surface::hold_untold`]); a credit's is
    /// that function's to make.
    ///
    /// # Errors
    ///
    /// As [`Surface::hold_untold`].
    fn untold(
        &mut self,
        event: &pharmakos_sim::events::Event,
        (witnesses, out_of_touch): (Witnesses, bool),
    ) -> Result<Option<HeldLine>, Error> {
        use pharmakos_sim::events::EventKind;
        let Some(seat) = event.seat else {
            return Ok(None);
        };
        if matches!(
            event.kind,
            EventKind::UnitDestroyed | EventKind::StructureDestroyed | EventKind::BeaconDestroyed
        ) {
            let untold = out_of_touch && !witnesses.contains(seat);
            return Ok(untold.then(|| HeldLine::loss(seat, event)));
        }
        let Placing::Held(machine, part) = crate::held::placing(event) else {
            return Ok(None);
        };
        if !self.told_by_report(seat)? {
            return Ok(None);
        }
        let world = self.host()?.world();
        let Some(bearers) = crate::held::bearers_of(world, &self.last_told, event, machine) else {
            return Ok(None);
        };
        let mut line = HeldLine::new(world, (seat, event), part, bearers);
        if event.kind == EventKind::WardDropped {
            line.drop = Some(self.ward_drop_of(event)?);
        }
        if event.kind == EventKind::ChallengePassed {
            // The test switch's view counts it as it happens, and the seat's
            // own once it is told.
            let stake = challenged_stake(world, seat, event)?;
            if let (Some((raw, _)), Some(feed)) = (
                stake,
                self.unreported.as_mut().and_then(UnreportedView::feed_mut),
            ) {
                feed.note_challenge(raw)?;
            }
        }
        Ok(Some(line))
    }

    /// Tell each seat the held lines the tick just run lets it know of
    /// ([`HeldLines::tell`]), in the order they happened. `closing` on a Push's
    /// last tick, when a seat's commander tells what the Stakes it stands by
    /// know. Allocates nothing while no line is held, the tick path's common
    /// case.
    ///
    /// # Errors
    ///
    /// As [`Surface::tell_held`] and [`HeldLines::tell`].
    fn tell_held_lines(&mut self, closing: bool) -> Result<(), Error> {
        if self.held.is_empty() {
            return Ok(());
        }
        let told = {
            let Surface {
                held,
                host,
                last_told,
                fog,
                ..
            } = self;
            let host = host
                .as_ref()
                .ok_or_else(|| Error::internal("lines are held and no match is hosted"))?;
            held.tell(&crate::held::Moment {
                world: host.world(),
                last_told,
                fog,
                phase: host.runner().phase(),
                closing,
            })?
        };
        let marked = told
            .iter()
            .any(|(line, _)| line.event.kind == pharmakos_sim::events::EventKind::MarkedAgainst);
        for (line, how) in told {
            self.tell_held(&line, how)?;
        }
        // The record of a Push that closed on this tick names the Stakes in
        // doubt its seat knows of, and a mark told now is one more.
        let now = self.host()?.world().tick();
        if marked && self.recap_tick == Some(now) {
            let doubt = stakes_in_doubt(self.host()?.world(), &self.held)?;
            if let Some(facts) = self.recap.as_mut() {
                facts.tampering.get_or_insert_with(Tampering::default).doubt = doubt;
            }
        }
        Ok(())
    }

    /// The mark held against the Stake a `stake_scanned` is of, told just before
    /// it: the seat's commander has read there what put the Stake in doubt.
    ///
    /// # Errors
    ///
    /// As [`Surface::tell_held`].
    fn tell_the_mark_scanned(&mut self, event: &pharmakos_sim::events::Event) -> Result<(), Error> {
        if event.kind != pharmakos_sim::events::EventKind::StakeScanned {
            return Ok(());
        }
        let Some(stake) = event.subject else {
            return Ok(());
        };
        match self.held.take_mark(stake) {
            Some(line) => self.tell_held(&line, Telling::Whole(Some(BeaconId::new(stake.index())))),
            None => Ok(()),
        }
    }

    /// Put one held line on its seat's feed, and what it tells in the recap's
    /// record, on the tick just run.
    ///
    /// # Errors
    ///
    /// As [`SegmentFeed::publish`], [`Surface::note_for_the_recap`] and
    /// [`Surface::issue_memo`], and [`crate::error::Code::Internal`] for a time
    /// past an `i32` of milliseconds.
    fn tell_held(&mut self, line: &HeldLine, how: Telling) -> Result<(), Error> {
        use pharmakos_sim::events::EventKind;
        let now = self.host()?.world().tick();
        let at_ms = Ms::from_ticks(now.since(self.feed_anchor));
        let event = &line.event;
        let (whole, seen, stake) = match how {
            Telling::Whole(stake) => (true, line.seen, stake),
            Telling::Lifted => (true, true, None),
            Telling::Own => (false, false, None),
        };
        let place = event
            .at
            .filter(|_| seen)
            .map(crate::view::voxel_of_position);
        let (kind, words) = if line.of == Of::Loss {
            (EventKind::LossReported, crate::strings::lost_untold(event))
        } else if !whole
            && event.kind == EventKind::AttackEnded
            && crate::held::ended_by_the_target(event.value)
        {
            (event.kind, crate::strings::attack_over(event))
        } else {
            let sight = if seen {
                crate::strings::ShotSight::Seen
            } else {
                crate::strings::ShotSight::Unseen
            };
            let words = match event.kind {
                EventKind::KillingShot => crate::strings::killing_shot_line(event, sight),
                _ => crate::strings::event_text(event),
            };
            (event.kind, words)
        };
        let carried = carried_ms(event)?;
        let times = if line.of == Of::Loss || (now == event.tick && carried == 0) {
            None
        } else {
            let ago = Ms::from_ticks(now.since(event.tick));
            let seen = i32::try_from(carried)
                .ok()
                .and_then(|carried| ago.raw().checked_add(carried))
                .and_then(|ago| at_ms.raw().checked_sub(ago))
                .map(Ms::new)
                .ok_or_else(|| Error::internal("a line is told too long after it happened"))?;
            Some(crate::strings::ReportTimes {
                told: at_ms,
                seen,
                several: false,
            })
        };
        let text = match times {
            Some(times) => crate::strings::with_times(&words, times),
            None => words,
        };
        if line.of != Of::Loss {
            match line.drop {
                Some(drop) => self.push_ward_drop(drop, now),
                None => self.note_for_the_recap(event, Told::Late(now))?,
            }
        }
        let told = Event {
            at_ms,
            kind: kind_of(kind)?,
            text,
            audience: Audience::Private(line.seat),
            memo: None,
            place,
            seen_ms: times.map(|times| times.seen),
            brought_to: None,
            caption: None,
            out_of_touch: false,
        };
        self.publish_at(told, (Some(line.seat), stake), Witnesses::NONE)?;
        if line.of == Of::Loss {
            return Ok(());
        }
        let out = self.fog.eliminated();
        self.issue_memo(event, at_ms, &out)
    }

    /// The caption of the first late line told to `seat` at `stake` on this
    /// tick: one homecoming, one caption, whatever it brought. None in a Lull,
    /// where nobody watches.
    ///
    /// # Errors
    ///
    /// As [`Surface::host`].
    fn homecoming(
        &mut self,
        seat: SeatId,
        stake: BeaconId,
    ) -> Result<Option<crate::caption::Caption>, Error> {
        let host = self.host()?;
        let named = pharmakos_sim::knowledge::AssetId::of_beacon(stake)
            .ok()
            .and_then(|asset| standing_ordinal(host.world(), asset.raw()));
        let Some(ordinal) = named else {
            return Ok(None);
        };
        if host.runner().phase() == MatchPhase::Lull || self.homecomings.contains(&(seat, stake)) {
            return Ok(None);
        }
        self.homecomings.push((seat, stake));
        Ok(Some(crate::caption::Caption::Homecoming { stake: ordinal }))
    }

    /// Where the Stake `stake` stands, for the line brought to it.
    ///
    /// # Errors
    ///
    /// As [`Surface::host`].
    fn place_of_stake(
        &self,
        stake: BeaconId,
    ) -> Result<Option<pharmakos_proto::gp::v1::Voxel>, Error> {
        let beacons = self.host()?.world().beacons();
        Ok(beacons
            .row_of(stake)
            .ok()
            .and_then(|row| beacons.positions().get(row.index()))
            .map(|at| crate::view::voxel_of(*at)))
    }

    /// Keep what a segment's end tells the recap ([`RecapFacts`]).
    ///
    /// `segment_ended` opens a new record, with the ticks the segment ran,
    /// every seat's dark beacons and what they shed, and every seat's held
    /// value, read off the world as it stands, which is the world at that
    /// segment end: the host drains the bus right after the tick that closed
    /// the segment ([`Surface::step`]). It takes the segment's `step_failed`
    /// events with it, which arrive before it (the sim closes a segment at its
    /// tick's end), and the count of its `fired_on_card` events, a row a
    /// Sentry and card. Each `settled` that follows it in the same tick adds
    /// what the Ledger credited one seat. Every other kind is the feed's alone.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when a `segment_ended` carries a tick
    /// count that is not one, a `settled` arrives naming no seat or with no
    /// segment end before it, a `step_failed` names no seat, a `fired_on_card`
    /// names no seat or no place, or the grid's shed read refuses: each is the
    /// sim and this crate disagreeing about the event's shape.
    ///
    /// `told` is when its seat is told it, which is the record it goes in.
    fn note_for_the_recap(
        &mut self,
        event: &pharmakos_sim::events::Event,
        told: Told,
    ) -> Result<(), Error> {
        use pharmakos_sim::events::EventKind;
        match event.kind {
            EventKind::SegmentEnded => {
                let ticks = u32::try_from(event.value).map_err(|_| {
                    Error::internal(said!(
                        "the sim ended a segment after {} ticks, which is not a tick count",
                        event.value
                    ))
                })?;
                let host = self.host()?;
                let world = host.world();
                let doubt = stakes_in_doubt(world, &self.held)?;
                let facts = RecapFacts {
                    round: host.runner().round(),
                    ticks,
                    settled: Vec::new(),
                    dark: dark_beacons(world)?,
                    held: held_values(world),
                    tallies: tallies_of(world)?,
                    failures: std::mem::take(&mut self.segment_failures),
                    dropped: core::mem::take(&mut self.segment_dropped),
                    sentry_fire: Some(
                        std::mem::take(&mut self.segment_sentry_fire)
                            .into_iter()
                            .map(
                                |((seat, at, machine, card, reading), (own, other))| SentryFire {
                                    seat: SeatId::new(seat),
                                    at,
                                    machine,
                                    card,
                                    reading,
                                    own,
                                    other,
                                },
                            )
                            .collect(),
                    ),
                    blast_own: Some(
                        std::mem::take(&mut self.segment_blast_own)
                            .into_iter()
                            .map(|((seat, armament), (shells, hits))| BlastOwn {
                                seat: SeatId::new(seat),
                                armament,
                                shells,
                                hits,
                            })
                            .collect(),
                    ),
                    ward_drops: Some(in_record_order(std::mem::take(
                        &mut self.segment_ward_drops,
                    ))),
                    study: Some(std::mem::take(&mut self.segment_study)),
                    tampering: Some(Tampering {
                        doubt,
                        notes: std::mem::take(&mut self.segment_tampering),
                    }),
                    reports: Some(std::mem::take(&mut self.segment_reports)),
                };
                self.recap = Some(facts);
                self.recap_tick = Some(event.tick);
                self.recap_lost = None;
                self.held.record(event.tick)?;
            }
            EventKind::StepFailed => {
                let seat = event.seat.ok_or_else(|| {
                    Error::internal("a step failed and the sim named no seat for it")
                })?;
                self.segment_failures.push((seat, event.value));
            }
            EventKind::FiredOnCard => self.count_sentry_fire(event, told)?,
            EventKind::BlastHitOwn => self.count_blast_own(event, told)?,
            EventKind::StakeUnderwritten => {
                let guarantor = event.subject.ok_or_else(|| {
                    Error::internal("a Stake was underwritten and the sim named no Stake")
                })?;
                self.name_guarantor(guarantor.raw(), Pledge::Pressed)?;
            }
            EventKind::WardCovered => {
                let guarantor = u32::try_from(event.value).map_err(|_| {
                    Error::internal("a ward was covered by a guarantor no asset id names")
                })?;
                self.name_guarantor(guarantor, Pledge::Covering)?;
            }
            EventKind::WardDropped => {
                let drop = self.ward_drop_of(event)?;
                self.push_ward_drop(drop, event.tick);
            }
            EventKind::ProofEntered
            | EventKind::BookClean
            | EventKind::ChallengePassed
            | EventKind::StakeCountersigned
            | EventKind::BenchLost => self.note_study(event, told)?,
            EventKind::TamperDone
            | EventKind::TamperBroken
            | EventKind::MarkedAgainst
            | EventKind::StakeScanned => self.note_tampering(event, told)?,
            EventKind::Settled => self.note_settled(event)?,
            _ => {}
        }
        Ok(())
    }

    /// Note one `settled` in the closed segment's record: the seat and what the
    /// Ledger credited it.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for an event the sim never writes: one
    /// of no seat, or before any segment has ended.
    fn note_settled(&mut self, event: &pharmakos_sim::events::Event) -> Result<(), Error> {
        let seat = event.seat.ok_or_else(|| {
            Error::internal("the Ledger settled a credit and named no seat for it")
        })?;
        let facts = self
            .recap
            .as_mut()
            .ok_or_else(|| Error::internal("the Ledger settled before any segment had ended"))?;
        facts.settled.push((seat, event.value));
        Ok(())
    }

    /// Count one `fired_on_card` for the recap's record: the Sentry's seat,
    /// place, card and reading, and whether the unit it opened on was its
    /// own seat's (S4's slice 1; the reading from slice 2).
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for an event the sim never writes:
    /// no seat or place, a card past a rote's places, a reading this build
    /// does not name, or a count past a `u32`.
    fn count_sentry_fire(
        &mut self,
        event: &pharmakos_sim::events::Event,
        told: Told,
    ) -> Result<(), Error> {
        let (key, own_unit) = card_fire(event)?;
        let (seat, at, machine, card, reading) = key;
        let (own, other) = match self.recap.as_mut() {
            Some(facts) if self.recap_tick == Some(told.on(event)) => {
                let rows = facts.sentry_fire.get_or_insert_with(Vec::new);
                let row = row_of(rows, &key, SentryFire::key, || SentryFire {
                    seat: SeatId::new(seat),
                    at,
                    machine,
                    card,
                    reading,
                    own: 0,
                    other: 0,
                })?;
                (&mut row.own, &mut row.other)
            }
            _ => {
                let (own, other) = self.segment_sentry_fire.entry(key).or_insert((0, 0));
                (own, other)
            }
        };
        let count = if own_unit { own } else { other };
        *count = count
            .checked_add(1)
            .ok_or_else(|| Error::internal("a gun opened fire more times than a count holds"))?;
        Ok(())
    }

    /// Learn the name of the guarantor whose raw asset id is `raw`
    /// ([`Surface::guarantor_names`]), as `told` tells it.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a covering guarantor that does
    /// not stand, which the sim never tells: it covers a ward only at a
    /// tick's end at which it stands, after that tick's rows are freed.
    fn name_guarantor(&mut self, raw: u32, told: Pledge) -> Result<(), Error> {
        // A beacon's name never changes while it stands.
        if self.guarantor_names.contains_key(&raw) {
            return Ok(());
        }
        let host = self.host()?;
        match (standing_ordinal(host.world(), raw), told) {
            (Some(ordinal), _) => {
                self.guarantor_names.insert(raw, ordinal);
                Ok(())
            }
            // Pledged and fallen in one tick: it never stood at a tick's end
            // as a guarantor, so it covered no ward and no drop names it.
            (None, Pledge::Pressed) => Ok(()),
            (None, Pledge::Covering) => Err(Error::internal(said!(
                "the sim told guarantor {} covering a ward, and it is no standing beacon",
                raw
            ))),
        }
    }

    /// Note one of the sim's study events for the recap's record (M5's
    /// `study4`; `study.md` section 4), and a challenge passed for the view's
    /// count at its Stake ([`ViewFeed::note_challenge`]). Each Stake is named
    /// by its ordinal as it stands now; a `challenge_passed`, whose subject
    /// is the machine, names its Stake by place, the Stake's beacon standing
    /// at `at` (beacons never move, and two never share a voxel). The
    /// settlement's rows, told after the segment's end in its closing tick,
    /// join the closed segment's record, as a dropped ward does.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for an event the sim never writes:
    /// no seat, no Stake or place, a line this build does not name, an
    /// amount past its bits, or a count past a `u32`.
    fn note_study(
        &mut self,
        event: &pharmakos_sim::events::Event,
        told: Told,
    ) -> Result<(), Error> {
        use pharmakos_sim::events::EventKind;
        let told_on = told.on(event);
        let seat = event
            .seat
            .ok_or_else(|| Error::internal("the sim told a seat's study and named no seat"))?;
        let line_of = |bits: i64| {
            u8::try_from(bits & 0xFF)
                .ok()
                .and_then(pharmakos_sim::study::Line::from_id)
                .ok_or_else(|| {
                    Error::internal(said!(
                        "the sim told study on line {}, which this build does not name",
                        bits & 0xFF
                    ))
                })
        };
        let amount = |bits: i64| {
            u64::try_from(bits)
                .map_err(|_| Error::internal("the sim told a study amount below zero"))
        };
        let world = self.host()?.world();
        let named = |subject: Option<pharmakos_sim::knowledge::AssetId>| {
            subject
                .map(|asset| standing_ordinal(world, asset.raw()))
                .ok_or_else(|| Error::internal("the sim told a Stake's study and named no Stake"))
        };
        let note = match event.kind {
            EventKind::ProofEntered => StudyNote::Entered {
                seat,
                line: line_of(event.value)?,
                proof: amount(event.value >> 16)?,
                steps: u8::try_from((event.value >> 8) & 0xFF)
                    .map_err(|_| Error::internal("the sim told more steps than a byte holds"))?,
            },
            EventKind::BookClean => StudyNote::CleanBook {
                seat,
                stake: named(event.subject)?,
                proof: amount(event.value)?,
            },
            EventKind::StakeCountersigned => StudyNote::Countersigned {
                seat,
                stake: named(event.subject)?,
                proof: amount(event.value)?,
            },
            EventKind::BenchLost => {
                let stake = named(event.subject)?;
                let line = line_of(event.value)?;
                let loose = amount(event.value >> 8)?;
                let rows = match self.recap.as_mut() {
                    Some(facts) if self.recap_tick == Some(told_on) => {
                        facts.study.get_or_insert_with(Vec::new)
                    }
                    _ => &mut self.segment_study,
                };
                return count_bench_closed(rows, seat, stake, line, loose);
            }
            EventKind::ChallengePassed => {
                let stake = challenged_stake(world, seat, event)?;
                let kept = u32::from((event.value >> 32) & 1 == 1);
                if let Some((raw, _)) = stake {
                    match told {
                        Told::AsItHappened => {
                            for feed in each_feed(&mut self.views, &mut self.unreported) {
                                feed.note_challenge(raw)?;
                            }
                        }
                        // The test switch's view counted it as it happened.
                        Told::Late(_) => self.views.note_challenge(raw)?,
                    }
                }
                let stake = stake.map(|(_, ordinal)| ordinal);
                let rows = match self.recap.as_mut() {
                    Some(facts) if self.recap_tick == Some(told_on) => {
                        facts.study.get_or_insert_with(Vec::new)
                    }
                    _ => &mut self.segment_study,
                };
                return count_challenge(rows, seat, stake, kept);
            }
            _ => return Ok(()),
        };
        match self.recap.as_mut() {
            Some(facts) if self.recap_tick == Some(told_on) => {
                facts.study.get_or_insert_with(Vec::new).push(note);
            }
            _ => self.segment_study.push(note),
        }
        Ok(())
    }

    /// Note one of the sim's four tampering events for the recap's record
    /// (M6's `tamp4a`): the seat it is told to, when, where, and the Stake by
    /// that seat's own name for it. A row told in the segment's closing tick
    /// after its end, as work broken by the Push ending is, joins the closed
    /// segment's record, as a dropped ward does.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for an event the sim never writes: no
    /// seat, no place, no subject, or a value this build cannot read.
    fn note_tampering(
        &mut self,
        event: &pharmakos_sim::events::Event,
        when: Told,
    ) -> Result<(), Error> {
        let named = || pharmakos_proto::json::grammar::quoted(event.kind.name());
        let seat = event
            .seat
            .ok_or_else(|| Error::internal(said!("the sim told `{}` to no seat", named())))?;
        let told = TamperTold::of(event).ok_or_else(|| {
            Error::internal(said!(
                "the sim told `{}` with the value {}, which this build does not read",
                named(),
                event.value
            ))
        })?;
        let at = event.at.ok_or_else(|| {
            Error::internal(said!("the sim told `{}` and named no place", named()))
        })?;
        let subject = event.subject.ok_or_else(|| {
            Error::internal(said!("the sim told `{}` and named nothing", named()))
        })?;
        let world = self.host()?.world();
        let stake = if told.is_own_stake() {
            standing_ordinal(world, subject.raw())
        } else {
            self.enemy_stake_number(seat, home_stake(world, subject))
        };
        let at = crate::view::voxel_of_position(at);
        // When it happened, or, for one of an earlier Push, when it was told.
        let after = if event.tick >= self.feed_anchor {
            event.tick
        } else {
            when.on(event)
        }
        .since(self.feed_anchor);
        let note = TamperNote {
            seat,
            after,
            stake,
            at: [at.x, at.y, at.z],
            told,
        };
        let notes = match self.recap.as_mut() {
            Some(facts) if self.recap_tick == Some(when.on(event)) => {
                &mut facts.tampering.get_or_insert_with(Tampering::default).notes
            }
            _ => &mut self.segment_tampering,
        };
        // In the order they happened: one told late goes among the rest.
        let at = notes.partition_point(|held| held.after <= note.after);
        notes.insert(at, note);
        Ok(())
    }

    /// Note one line told later than what it tells was seen for the recap's
    /// record (M7's `sense2`), with the line's own times and place. One told
    /// in the segment's closing tick after its end joins the closed segment's
    /// record, as [`Surface::note_tampering`]'s rows do.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a find or a refresh told to no
    /// seat, or a refresh no count stands for.
    fn note_late_report(
        &mut self,
        event: &pharmakos_sim::events::Event,
        times: crate::strings::ReportTimes,
        place: Option<pharmakos_proto::gp::v1::Voxel>,
        refreshed: &[Refreshes],
    ) -> Result<(), Error> {
        use pharmakos_sim::events::EventKind;
        let refused = || {
            Error::internal(said!(
                "a late report is told as `{}`, which names no seat or no report",
                pharmakos_proto::json::grammar::quoted(event.kind.name())
            ))
        };
        let seat = event.seat.ok_or_else(refused)?;
        let what = match event.kind {
            EventKind::EnemyBeaconFound => Reported::Found(place.map(|at| [at.x, at.y, at.z])),
            EventKind::SightingRefreshed => refreshed
                .iter()
                .find(|held| held.seat == seat)
                .and_then(|held| u32::try_from(held.count).ok())
                .and_then(core::num::NonZeroU32::new)
                .map(Reported::Refreshed)
                .ok_or_else(refused)?,
            // The recap tells the finds and refreshes a scout or a commander
            // brought; the feed tells every other late line.
            _ => return Ok(()),
        };
        let report = LateReport {
            seat,
            told_ms: times.told,
            seen_ms: times.seen,
            what,
        };
        match self.recap.as_mut() {
            Some(facts) if self.recap_tick == Some(event.tick) => {
                facts.reports.get_or_insert_with(Vec::new).push(report);
            }
            _ => self.segment_reports.push(report),
        }
        Ok(())
    }

    /// When what `event` tells was seen or heard, where that is not when it is told at
    /// `at_ms`; gunfire is noted for the recap with it ([`Surface::note_heard`]).
    ///
    /// # Errors
    ///
    /// As [`heard::times_of`], [`heard::held_of_the_round`], [`report_times`] and
    /// [`Surface::note_heard`].
    fn times_told(
        &mut self,
        event: &pharmakos_sim::events::Event,
        refreshed: &[Refreshes],
        at_ms: Ms,
    ) -> Result<Option<crate::strings::ReportTimes>, Error> {
        use pharmakos_sim::events::EventKind;
        match event.kind {
            EventKind::SegmentEnded => {
                self.recap_heard = Some(heard::RoundHeard {
                    held: heard::held_of_the_round(self.host()?.world(), self.feed_anchor)?,
                    placed: std::mem::take(&mut self.segment_heard),
                });
            }
            EventKind::GunfireHeard => {
                let times = heard::times_of(self.host()?.world(), event, at_ms)?;
                self.note_heard(event, at_ms, times)?;
                return Ok(times);
            }
            _ => {}
        }
        report_times(event, refreshed, at_ms)
    }

    /// Note the first gunfire a seat is told of for the recap, in the closed
    /// segment's record where it is told in the closing tick after its end, as
    /// [`Surface::note_late_report`] does.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for gunfire told to no seat or about no
    /// square.
    fn note_heard(
        &mut self,
        event: &pharmakos_sim::events::Event,
        told: Ms,
        times: Option<crate::strings::ReportTimes>,
    ) -> Result<(), Error> {
        let first = heard::FirstHeard {
            seat: event
                .seat
                .ok_or_else(|| Error::internal("gunfire was heard by no seat"))?,
            square: Some(heard::square_of(event)?),
            told,
            heard: times.map(|times| times.seen),
        };
        let kept = match self.recap_heard.as_mut() {
            Some(kept) if self.recap_tick == Some(event.tick) => &mut kept.placed,
            _ => &mut self.segment_heard,
        };
        heard::keep_first(kept, first);
        Ok(())
    }

    /// The number of `seat`'s `e_NN` handle for the enemy beacon `id`: `None`
    /// where it holds none.
    fn enemy_stake_number(&self, seat: SeatId, id: Option<u32>) -> Option<u32> {
        let name = self.views.foreign_beacon_handle(Viewer::Seat(seat), id?)?;
        match pharmakos_sim::tables::parse_beacon_name(&name)? {
            pharmakos_sim::tables::BeaconName::Foreign(number) => Some(number),
            pharmakos_sim::tables::BeaconName::Own(_) => None,
        }
    }

    /// Note one `ward_dropped` for the recap's record (M4's surety;
    /// decisions-log item 321): the seat, when, the ward's name, the name of
    /// the guarantor that covered it, and whether that guarantor had fallen, as
    /// far as the seat has been told. Read as the event arrives, while its names
    /// can be ([`Surface::push_ward_drop`] files it).
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for an event the sim never writes: no
    /// seat or ward, a ward that does not stand, or a guarantor this gateway
    /// never saw stand.
    fn ward_drop_of(&self, event: &pharmakos_sim::events::Event) -> Result<WardDrop, Error> {
        let seat = event
            .seat
            .ok_or_else(|| Error::internal("a ward lost its cover and the sim named no seat"))?;
        let ward = event
            .subject
            .ok_or_else(|| Error::internal("a ward lost its cover and the sim named no ward"))?;
        let guarantor = u32::try_from(event.value).map_err(|_| {
            Error::internal("a ward lost the cover of a guarantor no asset id names")
        })?;
        let host = self.host()?;
        let world = host.world();
        let ward = standing_ordinal(world, ward.raw()).ok_or_else(|| {
            Error::internal(said!(
                "the sim told ward {} dropped, and it is no standing beacon",
                ward.raw()
            ))
        })?;
        let named = *self.guarantor_names.get(&guarantor).ok_or_else(|| {
            Error::internal(said!(
                "a ward lost the cover of guarantor {}, which this gateway never saw stand",
                guarantor
            ))
        })?;
        let fell = standing_ordinal(world, guarantor).is_none()
            && !self.last_told.fell_untold(AssetId::new(guarantor));
        Ok(WardDrop {
            seat,
            after: event.tick.since(self.feed_anchor),
            ward,
            guarantor: named,
            fell,
        })
    }

    /// File `drop`, told on `tick`. The closing tick's surety pass runs after its
    /// `segment_ended`, so its drops are the closed segment's, told in its
    /// record.
    fn push_ward_drop(&mut self, drop: WardDrop, tick: pharmakos_sim::math::quantity::Tick) {
        match self.recap.as_mut() {
            Some(facts) if self.recap_tick == Some(tick) => {
                let rows = facts.ward_drops.get_or_insert_with(Vec::new);
                rows.push(drop);
                rows.sort_unstable_by_key(WardDrop::order);
            }
            _ => self.segment_ward_drops.push(drop),
        }
    }

    /// Count one `blast_hit_own` for the recap's record (M3; decisions-log
    /// item 301 (4)): the seat, the armament, one more shell, and the own
    /// assets its blast held.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for an event the sim never writes: no
    /// seat, an armament this build does not name, a blast that held none of
    /// the seat's own, bits past the layout, or a count past a `u32`.
    fn count_blast_own(
        &mut self,
        event: &pharmakos_sim::events::Event,
        told: Told,
    ) -> Result<(), Error> {
        let seat = event.seat.ok_or_else(|| {
            Error::internal("a blast hit its own and the sim named no seat for it")
        })?;
        let held = u32::try_from(event.value & 0xFFFF)
            .map_err(|_| Error::internal("sixteen bits of a blast's count did not fit a u32"))?;
        let armament = u8::try_from((event.value >> 16) & 0xFF)
            .ok()
            .filter(|&id| pharmakos_sim::tables::Armament::from_id(id).is_some());
        let (Some(armament), true) = (armament, held > 0 && event.value >> 24 == 0) else {
            return Err(Error::internal(said!(
                "a blast hit its own, told in a form this build does not read (code {})",
                event.value
            )));
        };
        let key = (seat.raw(), armament);
        let (shells, hits) = match self.recap.as_mut() {
            Some(facts) if self.recap_tick == Some(told.on(event)) => {
                let rows = facts.blast_own.get_or_insert_with(Vec::new);
                let row = row_of(rows, &key, BlastOwn::key, || BlastOwn {
                    seat,
                    armament,
                    shells: 0,
                    hits: 0,
                })?;
                (&mut row.shells, &mut row.hits)
            }
            _ => {
                let (shells, hits) = self.segment_blast_own.entry(key).or_insert((0, 0));
                (shells, hits)
            }
        };
        *shells = shells
            .checked_add(1)
            .ok_or_else(|| Error::internal("more blasts hit their own than a count holds"))?;
        *hits = hits
            .checked_add(held)
            .ok_or_else(|| Error::internal("blasts hit their own more than a count holds"))?;
        Ok(())
    }

    /// Count what the sim's bus dropped since the last drain
    /// (`EventBus::dropped`, which counts every drop the bus ever made) and
    /// put it where the recap will read it: on the segment now being played,
    /// which its record takes when it ends, or -- when this drain carries a
    /// `segment_ended` -- on that segment, since the drops of its closing tick
    /// are its own. A segment end that left no `segment_ended` because the
    /// bus dropped it is a lost record ([`RecapLoss`]): the recap refuses
    /// rather than tell the segment before it. Called before the drain's
    /// events are read, so the record this drain opens starts with the count.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the bus's count goes down or a
    /// sum overflows, which a bus that only ever counts up cannot do.
    fn count_drops(&mut self, ended: bool) -> Result<(), Error> {
        let host = self.host()?;
        let now = host.world().event_bus().dropped();
        let phase = host.runner().phase();
        let round = host.runner().round();
        let before = self.bus_dropped;
        self.take_drops(now, phase, round, ended)?;
        // A lost `stake_underwritten` would leave a guarantor unnamed (M4's
        // surety; decisions-log item 321): after a drop the names are read
        // again from the world, where every guarantor standing at this
        // tick's end is pressed, so a later drop of its wards still names
        // it. One pledged and fallen in the lost tick covered no ward.
        if self.bus_dropped != before
            && let Some(host) = self.host.as_ref()
        {
            name_guarantors(host.world(), &mut self.guarantor_names);
        }
        Ok(())
    }

    /// [`Surface::count_drops`] with the bus's count `now` read: the drops
    /// since the last read are added to the segment's with a checked add, a
    /// typed `INTERNAL` at its cause, never a wrap (a resumed count of
    /// `u64::MAX` and one live drop are that error).
    fn take_drops(
        &mut self,
        now: u64,
        phase: MatchPhase,
        round: u32,
        ended: bool,
    ) -> Result<(), Error> {
        let lost = now.checked_sub(self.bus_dropped).ok_or_else(|| {
            Error::internal("the sim's event bus counted fewer drops than before")
        })?;
        self.bus_dropped = now;
        if lost == 0 {
            return Ok(());
        }
        self.segment_dropped = self
            .segment_dropped
            .checked_add(lost)
            .ok_or_else(|| Error::internal("a segment dropped more events than a count holds"))?;
        let unrecorded = self.recap.as_ref().is_none_or(|facts| facts.round != round);
        if !ended && matches!(phase, MatchPhase::Recap | MatchPhase::Ended) && unrecorded {
            // The segment closed in this drain and its `segment_ended` was
            // dropped with the rest: no record of this round's end opens.
            // What was counted for that record, and what this drain's
            // surviving events add to it, is dropped when the next segment
            // opens (`begin_segment`).
            self.recap = None;
            self.recap_lost = Some(core::mem::take(&mut self.segment_dropped));
        }
        Ok(())
    }

    /// A segment end whose record the bus's drops lost, when the last one
    /// was ([`Surface::count_drops`]).
    pub(crate) const fn recap_loss(&self) -> Option<RecapLoss> {
        match self.recap_lost {
            Some(dropped) => Some(RecapLoss { dropped }),
            None => None,
        }
    }

    /// What the last segment's end told the recap, when a segment has ended
    /// in this process.
    pub(crate) const fn recap_facts(&self) -> Option<&RecapFacts> {
        self.recap.as_ref()
    }

    /// Who one sim event is for.
    ///
    /// One arm per kind, so a kind added to the sim's bus fails to compile
    /// here rather than being shown to whoever the default happened to be --
    /// the same reason [`crate::strings::event_text`] matches exhaustively.
    ///
    /// * A match-wide line is [`Audience::Public`].
    /// * Something that happened to an asset in the world is
    ///   [`Audience::World`], owned by the seat it happened to and placed
    ///   where it happened, and fog decides. One that carries no place is
    ///   placed at the origin.
    /// * What the playbook interpreter reports -- the seal, a step, a rule, the
    ///   reflex, a visit and its rows, the fallback -- is
    ///   [`Audience::Private`] to the seat whose commander it is. Those lines
    ///   carry step and rule indices, which are the shape of a sealed
    ///   playbook, and a playbook never leaves the gateway for another seat
    ///   (AGENTS.md section 7): not through fog, not under a no-fog policy and
    ///   not to a spectator. `beacon_placed` is the exception among them,
    ///   because a beacon standing in the world is a thing an opponent with
    ///   eyes on the place can see.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when a private kind names no seat.
    #[allow(clippy::too_many_lines, reason = "a table: one arm a kind of event")]
    pub fn audience_of(event: &pharmakos_sim::events::Event) -> Result<Audience, Error> {
        use pharmakos_sim::events::EventKind;
        match event.kind {
            EventKind::MatchStarted
            | EventKind::LullOpened
            | EventKind::PushStarted
            | EventKind::SegmentEnded
            | EventKind::RecapOpened
            | EventKind::MatchEnded
            | EventKind::SeatEliminated
            // The final audit's lines are emitted only as the audit decides
            // the match, which is the moment every seat's standing becomes
            // everybody's (spec section 3 keeps a seat's own score private
            // only while the match runs).
            | EventKind::FinalAudit => Ok(Audience::Public),
            EventKind::BeaconDestroyed
            | EventKind::StructureRuined
            // A ruin is nobody's, and its burial is a world line like its
            // ruination: an opponent with eyes on the place sees it go.
            | EventKind::RuinBuried
            | EventKind::CommanderDied
            | EventKind::UnitSealedIn
            | EventKind::BeaconPlaced
            // T14's one world line. A finished Generator is a building
            // standing on a vent: an opponent with eyes on the place sees it,
            // exactly as it sees a placed beacon. Its *queuing* is not here -
            // that is a spend, and a spend is the seat's own business.
            | EventKind::StructureCompleted
            // S2's `fire`: a destruction, a shell's landing and a wreck are
            // things in the world an opponent with eyes on the place sees; a
            // wreck and a buried wreck are nobody's.
            | EventKind::UnitDestroyed
            | EventKind::StructureDestroyed
            | EventKind::ShellLanded
            | EventKind::WreckLeft
            | EventKind::WreckBuried
            // S2's `fall`: a region that fell and an asset that fell with it,
            // or under it, are things in the world an opponent with eyes on
            // the place sees.
            | EventKind::RegionCollapsed
            | EventKind::AssetFell
            // S2's `site`: an asset back at full hit points and a column of
            // ground refilled are things in the world an opponent with eyes on
            // the place sees, as it sees them hurt or cratered.
            | EventKind::AssetRepaired
            | EventKind::GroundRefilled
            // S2's `atk`: a charge planted and a charge going off are things
            // in the world an opponent with eyes on the place sees.
            | EventKind::ChargePlanted
            | EventKind::ChargeDetonated
            // M7's `sense1d-pulse`: a pulse is seen by whoever has the Spire in
            // sight, an enemy too (decisions-log item 383 (13)), and the line
            // says nothing of what it found, of who was told or of the next.
            | EventKind::SensorSpirePulsed => Self::world_audience(event),
            EventKind::PlanSealed
            | EventKind::StepStarted
            | EventKind::StepCompleted
            | EventKind::StepSkipped
            | EventKind::StepFailed
            | EventKind::RuleFired
            | EventKind::RuleEnded
            | EventKind::ReflexFired
            | EventKind::ReflexCleared
            | EventKind::VisitStarted
            | EventKind::RowCommitted
            | EventKind::VisitEnded
            | EventKind::FallbackEngaged
            // T14's economy lines, every one of them private, by item 103(10)'s
            // reasoning applied row by row: anything that reveals a seat's
            // orders, treasury, spend or power state is the seat's own.
            //
            // * `beacon_browned_out` and `beacon_revived` are **power state** -
            //   how close a seat is to its supply ceiling, which is what a
            //   rival seat most wants to know and what the seat has no way to
            //   hide. The dome going dark is visible in the vista; the *line*
            //   naming the beacon is not.
            // * `unit_fabricated` and `structure_queued` are **spends**: both
            //   say what a seat decided to buy and therefore what its mandate
            //   is doing. The thing they buy becomes visible on its own terms -
            //   a unit through fog, a structure through `structure_completed`.
            // * `ore_delivered`, `salvage_delivered`, `beacon_recycled` and
            //   `settled` all carry a **treasury** figure in `value`.
            //   `beacon_recycled` is the one that had a case for being a world
            //   line, because a beacon leaving the world is visible - but its
            //   `value` is the refund, and the `beacon_destroyed` line that
            //   follows it on the same tick already tells an onlooker the
            //   beacon is gone.
            // * `kill_credited` names who was paid for a destruction, which is
            //   a seat's own share and nobody else's business until the recap.
            | EventKind::BeaconBrownedOut
            | EventKind::BeaconRevived
            | EventKind::UnitFabricated
            | EventKind::StructureQueued
            | EventKind::OreDelivered
            | EventKind::SalvageDelivered
            | EventKind::BeaconRecycled
            // S2's `site`: a structure recycled -- for a dropped Build target,
            // by a `recycle_structure` row, or with its beacon (decisions-log
            // item 249) -- carries its refund in `value`, a treasury figure,
            // as `beacon_recycled` does; its leaving the world is visible on
            // its own terms.
            | EventKind::StructureRecycled
            // S2's `surv`: what a seat's Survey found, finished and refreshed
            // is its knowledge, and a seat's knowledge is its own (spec
            // section 6).
            | EventKind::AreaSurveyed
            | EventKind::EnemyBeaconFound
            | EventKind::SightingRefreshed
            | EventKind::Settled
            | EventKind::KillCredited
            // S2's `fire`: return fire and a retreat are a seat's rules of
            // engagement and its retreat threshold acting, its own settings,
            // announced to it (spec section 6's Common row).
            | EventKind::ReturnedFire
            | EventKind::RetreatAnnounced
            // S2's `atk`: a launch, an attack's end and a lost charge are an
            // Attack beacon's orders acting, its own settings, announced to
            // its seat; what an onlooker sees is the force itself.
            | EventKind::AttackLaunched
            | EventKind::AttackEnded
            | EventKind::ChargeLost
            // S3's `lic`: a licence awarded or voided is the seat's own. A
            // `Public` audience would announce a seat's licence between rounds,
            // which the recap's fog rule keeps to the seat until the match
            // ends (item 145 (7); S3's plan, item 156). What an onlooker sees
            // is the Spire itself, when one is built.
            | EventKind::LicenceAwarded
            | EventKind::LicenceVoided
            // S4's slice 1: a rote installed, a Sentry turned and a card that
            // fired are a seat's own machines and orders (`holdfast.md`,
            // section 13: holdfast events are private to their owner). What
            // an onlooker sees is the shot's damage.
            | EventKind::RoteInstalled
            | EventKind::SentryTurned
            | EventKind::FiredOnCard
            // Item 258: a killing shot is told to the firer's seat, about its
            // own machine's shot, as `fired_on_card` is; what the victim's
            // seat sees is its loss, by `unit_destroyed`, `structure_destroyed`,
            // `beacon_destroyed` or `commander_died`.
            | EventKind::KillingShot
            // Item 246: a Build target's wait is its seat's own orders.
            | EventKind::BuildTargetBlocked
            // S4's slice 2: grade events and a skipped card are private to
            // their owner (`holdfast.md`, section 13). What an enemy sees of
            // a Stake's trust is its grade in force, on the view feed.
            | EventKind::StakeEntered
            | EventKind::StakeVouched
            | EventKind::CardSkipped
            // Item 264: a seat's own Sentry's challenge, read.
            | EventKind::ChallengeRead
            // Item 266: the roll and the cables are their seat's alone
            // (`holdfast.md`, section 13: an enemy sees no cable and no
            // holdfast event).
            | EventKind::StakeCommissioned
            | EventKind::StakeStruck
            | EventKind::CableCut
            | EventKind::CableWhole
            // Item 267: a seat's own Sentry's mark.
            | EventKind::MarkPosted
            // Item 274: a seat's own cable laid, and its own Stakes' joins.
            | EventKind::CableLaid
            | EventKind::StakeSetApart
            | EventKind::StakeJoined
            // M4: surety's pledge and its wards are their seat's alone, as
            // the roll is (`holdfast.md`, section 13).
            | EventKind::StakeUnderwritten
            | EventKind::WardCovered
            | EventKind::WardDropped
            // M5: research is its seat's alone, as its licences are.
            | EventKind::BookClean
            | EventKind::ChallengePassed
            | EventKind::StakeCountersigned
            | EventKind::ProofEntered
            | EventKind::BenchLost
            | EventKind::OwnFire
            // M3: a blast that hit the seat's own is its seat's alone, as its
            // friendly fire is (decisions-log item 301 (4)).
            | EventKind::BlastHitOwn
            // M6: a commander's work at an enemy's machine is told to its own
            // seat alone. The Stake's own seat learns of it by its sensors or
            // its House's log, in lines of its own (decisions-log items 339
            // (5) and 341).
            | EventKind::TamperDone
            | EventKind::TamperBroken
            | EventKind::MarkedAgainst
            | EventKind::StakeScanned
            // M7's `sense1b3`: news of a seat's own Stake, cable or thing,
            // which its own machines saw.
            | EventKind::HandReported
            | EventKind::CutFound
            // M8's `ears1` and `voice2a`: what a seat's own machines heard, and how its
            // own sets use the air.
            | EventKind::GunfireHeard
            | EventKind::StakeOnTheAir
            | EventKind::OwnCallKnown
            | EventKind::ReportTaken
            | EventKind::VoicePlaced
            | EventKind::LossReported => event.seat.map(Audience::Private).ok_or_else(|| {
                Error::internal(said!("the sim emitted `{}` for no seat, and a seat's orders have no other audience", event.kind.name()))
            }),
        }
    }

    /// The audience of a thing in the world: its owner's, and fog's where it
    /// happened.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the sim placed it nowhere: it
    /// would be filtered at the origin, where a seat that sees the origin would
    /// be told of it, so it is refused and never placed at (0, 0, 0).
    fn world_audience(event: &pharmakos_sim::events::Event) -> Result<Audience, Error> {
        Ok(Audience::World {
            // An event is told at its place: what a seat sees of a place.
            top: pharmakos_sim::sight::rows::Height::PLACE,
            owner: event.seat,
            at: event.at.map(crate::view::voxel_of_position).ok_or_else(|| {
                Error::internal(said!(
                    "the sim emitted `{}` with no place, and a world event is fogged by its place",
                    event.kind.name()
                ))
            })?,
        })
    }

    /// File the safe playbook for every seat that sealed nothing.
    ///
    /// Spec section 14 and decisions-log item 5: the safe playbook is filed
    /// **only** if nothing verified was ever submitted. A seat that sealed
    /// something keeps it, and one that sealed something in an earlier round
    /// does not: a seal is a round's, so a seat that planned in round 1 and
    /// submitted nothing in round 2 plays round 2 on the safe playbook — in the
    /// world as well as in this store, because [`Surface::begin_push`] seals
    /// whatever is here.
    ///
    /// # Whose safe playbook
    ///
    /// **The seat's own**, when the built-in operator advised it this round
    /// and its safe playbook qualified (decisions-log item 111, decision C5):
    /// that one was verified FULL and compiled when it was filed
    /// ([`Surface::file_advice`]), against the frozen snapshot this Lull has
    /// planned against all along, so it is filed here as it stands. Otherwise
    /// the gateway's fallback, [`crate::host::safe_playbook`] — for a seat no
    /// operator advises, and for one whose advice did not qualify, which the
    /// audit log already says.
    ///
    /// The fallback is **compiled here**, and a failure is
    /// [`crate::error::Code::Internal`] and loud: if it will not compile then
    /// the one playbook that is supposed to be safe in every situation is not
    /// runnable in any, and filing it silently would hand the seat a Push in
    /// which its commander stands still.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the fallback will not compile.
    fn file_safe_playbooks(&mut self, round: u32) -> Result<(), Error> {
        let Some(host) = self.host.as_ref() else {
            return Ok(());
        };
        let stale = |seat: &SeatState| {
            seat.sealed
                .as_ref()
                .is_none_or(|held| held.round() != round)
        };
        let own = |seat: &SeatState| {
            seat.advice
                .as_ref()
                .filter(|advised| advised.round == round)
                .and_then(|advised| advised.safe.clone())
        };
        let needs_fallback = self
            .seats
            .iter()
            .any(|seat| stale(seat) && own(seat).is_none());
        // Read once for every seat it is filed for: decoded, compiled and
        // fingerprinted, then priced for each seat.
        let fallback = if needs_fallback {
            Some(sealed::Fallback::read(
                host.safe_playbook().to_owned(),
                host.rules(),
            )?)
        } else {
            None
        };
        let mut filings: Vec<(usize, Sealed)> = Vec::new();
        for (index, seat) in self.seats.iter().enumerate() {
            if !stale(seat) {
                continue;
            }
            let unfiled = match (own(seat), fallback.as_ref()) {
                (Some(advised), _) => advised,
                (None, Some(fallback)) => self.fallback_for(fallback, seat.seat)?,
                // `needs_fallback` read the fallback for every seat this reaches.
                (None, None) => {
                    return Err(Error::internal(
                        "a seat that sealed nothing has no fallback read for it",
                    ));
                }
            };
            // Filed for this round: the advice is the one filed for it, and
            // the round has one home, the filing.
            filings.push((index, unfiled.file(round, true)));
        }
        for (index, sealed) in filings {
            if let Some(slot) = self.seats.get_mut(index) {
                slot.sealed = Some(sealed);
            }
        }
        Ok(())
    }

    /// File what the built-in operator advised one seat for this round.
    ///
    /// **Host-side.** [`crate::serve`] calls it once per Lull for each seat the
    /// operator does not play, with what that seat's [`crate::serve::Advisor`]
    /// returned; no method handler reaches it, and `tests/confinement.rs`
    /// bans the name from every handler module (decisions-log item 111,
    /// decision C5). It writes the seat's private store directly, as
    /// [`Surface::begin_push`]'s filing does, because the subject asking is
    /// the host rather than a token.
    ///
    /// The safe playbook is **verified FULL and compiled here**, against the
    /// frozen snapshot, which does not change for the rest of the Lull — so
    /// verifying it now and verifying it when the Lull ends are the same check,
    /// and `get_safe_plan` can answer exactly what would be filed. One that
    /// does not qualify, or qualifies and will not compile, is not stored:
    /// the seat is shown and filed the gateway's fallback, and the audit log
    /// gets a `file advice` line naming the code, so a bad advice is never
    /// replaced silently. A good one is logged `ok`.
    ///
    /// Each wizard suggestion is **instantiated once here** over the template
    /// it names; one that would not instantiate is dropped with a
    /// `file advice suggestion` line naming the code, so the human's
    /// `instantiate_template{suggested}` shows the template's own values
    /// rather than failing on the operator's mistake.
    ///
    /// # Errors
    ///
    /// As [`Surface::host`]; [`crate::error::Code::PhaseClosed`] outside a
    /// Lull, because advice is for a round that has not been sealed yet; and
    /// [`crate::error::Code::NotFound`] for a seat the match has not got.
    pub fn file_advice(&mut self, seat: SeatId, advice: Advice) -> Result<(), Error> {
        if self.host()?.runner().phase() != MatchPhase::Lull {
            return Err(Error::phase_closed(
                "advice is filed during a Lull, for the round about to be sealed",
            ));
        }
        if !self.seats.iter().any(|slot| slot.seat == seat) {
            return Err(Error::not_found(said!(
                "this match has no seat {}",
                seat.raw()
            )));
        }
        let round = self.host()?.runner().round();
        let tick = self.time.tick;
        let subject = Subject::Seat(seat);
        let checked = self.qualify_safe_playbook(seat, &advice.safe_playbook_jsonc);
        let safe = match checked {
            Ok(sealed) => {
                self.audit
                    .record(tick, Some(subject), None, "file advice", Outcome::Ok);
                Some(sealed)
            }
            Err(error) => {
                self.audit
                    .refused(tick, Some(subject), None, "file advice", &error);
                None
            }
        };
        let Advice {
            safe_playbook_jsonc,
            suggestions,
            start_here,
            drafting,
        } = advice;
        let drafting = self.kept_draft(subject, drafting);
        let mut kept = Vec::with_capacity(suggestions.len());
        for suggestion in suggestions {
            match self.check_suggestion(&suggestion) {
                Ok(()) => kept.push(suggestion),
                Err(error) => {
                    self.audit.refused(
                        tick,
                        Some(subject),
                        None,
                        // The id is the operator's text, so it stays out of
                        // the log's action column.
                        "file advice suggestion",
                        &error,
                    );
                }
            }
        }
        // The guided pick names a template the advice kept a suggestion for,
        // whose `why` is its reason; one that names another is the operator's
        // fault, dropped and audited like a suggestion that would not
        // instantiate, never marked without a reason.
        let start_here = match start_here {
            Some(start)
                if !start.why.trim().is_empty()
                    && kept
                        .iter()
                        .any(|kept| kept.template_id == start.template_id) =>
            {
                Some(start)
            }
            Some(_) => {
                self.audit.refused(
                    tick,
                    Some(subject),
                    None,
                    "file advice start",
                    &Error::invalid(
                        "the template to start with is not one this advice suggests, or it gives \
                         no reason",
                    ),
                );
                None
            }
            None => None,
        };
        if let Some(slot) = self.seats.iter_mut().find(|slot| slot.seat == seat) {
            slot.advice = Some(Advised {
                round,
                advice: Advice {
                    safe_playbook_jsonc,
                    suggestions: kept,
                    start_here,
                    drafting,
                },
                safe,
            });
        }
        Ok(())
    }

    /// The Steward's draft as [`Surface::file_advice`] keeps it: only whole.
    /// Every part names its card and its reason, and points at a part of the
    /// draft ([`crate::advice::Draft::check`]); one that does not is the operator's
    /// fault, dropped and audited like a suggestion that would not
    /// instantiate, so the editor never opens on a draft whose reasons stand
    /// beside nothing. A round the operator says it could not draft (M4's
    /// `draft1`) leaves the same `file advice draft` line, `INTERNAL`, and its
    /// reason is kept for `get_steward_draft` to tell the seat when it is one
    /// line within [`crate::advice::MAX_DRAFT_LINE_CHARS`]; a reason past
    /// that is the operator's fault twice over, audited as such, and the seat
    /// is told that its Steward could not draft and that the reason is not
    /// shown ([`crate::advice::UNDRAFTED_UNSHOWN`]).
    fn kept_draft(
        &mut self,
        subject: Subject,
        drafting: crate::advice::Drafting,
    ) -> crate::advice::Drafting {
        use crate::advice::Drafting;
        let tick = self.time.tick;
        match drafting {
            Drafting::Nothing => Drafting::Nothing,
            Drafting::Drafted(draft) => match draft.check() {
                Ok(()) => Drafting::Drafted(draft),
                Err(error) => {
                    self.audit
                        .refused(tick, Some(subject), None, "file advice draft", &error);
                    Drafting::Nothing
                }
            },
            Drafting::Undrafted(why) => {
                let shown =
                    crate::advice::one_line_within(&why, crate::advice::MAX_DRAFT_LINE_CHARS);
                self.audit.refused(
                    tick,
                    Some(subject),
                    None,
                    "file advice draft",
                    &Error::internal(if shown {
                        "the operator could not draft the Steward's round"
                    } else {
                        "the operator could not draft the Steward's round, and its reason is not \
                         one line within its room"
                    }),
                );
                Drafting::Undrafted(if shown {
                    why
                } else {
                    String::from(crate::advice::UNDRAFTED_UNSHOWN)
                })
            }
        }
    }

    /// Seal `playbook_jsonc` for `seat` though the verifier refuses it: the
    /// scenario harness's door (`gamectl scenario run`), for the committed
    /// scenarios that need one.
    ///
    /// **Host-side**, like [`Surface::file_advice`]: no method handler
    /// reaches it, and `tests/confinement.rs`'s
    /// `no_handler_can_seal_by_the_harness` holds every gateway module to
    /// that and `gamectl` to its one scenario runner. It decodes the text
    /// once, by a FULL verify, and compiles, prices and fingerprints that
    /// decode ([`Surface::harness_seal`]), so the seal carries its own
    /// text's fingerprint like every other (S3's `fpstream`, part 2, fix
    /// pass 2).
    ///
    /// # Errors
    ///
    /// As [`Surface::host`]; [`crate::error::Code::PhaseClosed`] outside a
    /// Lull, because a seal is made in the Lull it is for;
    /// `INVALID_ARGUMENT` for a text past
    /// `pharmakos_verifier::MAX_PLAYBOOK_CHARS`, the cap every way a seal is
    /// made applies; [`crate::error::Code::NotFound`] for a seat the match has
    /// not got; and as [`Surface::harness_seal`]. Every call is audited as
    /// `seal by harness`, with its outcome, as `file advice` is.
    pub fn seal_by_harness(&mut self, seat: SeatId, playbook_jsonc: &str) -> Result<(), Error> {
        let tick = self.time.tick;
        let sealed = self.harnessed(seat, playbook_jsonc);
        // Audited, like every other way a seal is made, with its outcome.
        match &sealed {
            Ok(()) => {
                self.audit.record(
                    tick,
                    Some(Subject::Seat(seat)),
                    None,
                    "seal by harness",
                    Outcome::Ok,
                );
            }
            Err(error) => {
                self.audit.refused(
                    tick,
                    Some(Subject::Seat(seat)),
                    None,
                    "seal by harness",
                    error,
                );
            }
        }
        sealed
    }

    /// [`Surface::seal_by_harness`]'s seal, unaudited: the phase, the size
    /// cap every seal's text is held to (`submit_plan`'s and an advised safe
    /// playbook's), the seal, and its filing.
    fn harnessed(&mut self, seat: SeatId, playbook_jsonc: &str) -> Result<(), Error> {
        if self.host()?.runner().phase() != MatchPhase::Lull {
            return Err(Error::phase_closed(
                "a playbook is sealed during a Lull, for the round about to be played",
            ));
        }
        if pharmakos_verifier::is_too_long(playbook_jsonc) {
            return Err(Error::invalid(said!(
                "a playbook is at most {} characters, sealed by the harness or not",
                pharmakos_verifier::MAX_PLAYBOOK_CHARS
            )));
        }
        let round = self.host()?.runner().round();
        let unfiled = self.harness_seal(seat, playbook_jsonc)?;
        let slot = self
            .seats
            .iter_mut()
            .find(|slot| slot.seat == seat)
            .ok_or_else(|| Error::not_found(said!("this match has no seat {}", seat.raw())))?;
        // Written by the harness, not filed by the gateway for a seat that
        // sealed nothing (spec section 14).
        slot.sealed = Some(unfiled.file(round, false));
        Ok(())
    }

    /// Whether one wizard suggestion instantiates, on its own, over the
    /// template it names.
    ///
    /// A suggestion that would not -- a template the library has not got, a
    /// value that is not JSON, a pointer that does not resolve -- is the
    /// operator's fault, and filing it would make the human's
    /// `instantiate_template{suggested}` fail for that template, blamed on a
    /// parameter the human never wrote, until the next Lull. So
    /// [`Surface::file_advice`] drops it here and audits why, and the wizard
    /// shows the template's own values. With no library there is nothing to
    /// instantiate and nothing to check: `instantiate_template` answers
    /// `NOT_FOUND` whatever the advice says.
    fn check_suggestion(&self, suggestion: &crate::advice::Suggestion) -> Result<(), Error> {
        let Some(folder) = self.host()?.library() else {
            return Ok(());
        };
        let template_id = suggestion.template_id.as_str();
        // The refusal names the template and never the path, as
        // `instantiate_template`'s does.
        let text = pharmakos_plan_core::library::read(folder, template_id)
            .map_err(|refused| planning::library_refusal(template_id, &refused))?;
        let offered: Vec<pharmakos_plan_core::library::Parameter> = suggestion
            .parameters
            .iter()
            .map(|value| pharmakos_plan_core::library::Parameter {
                name: value.pointer.clone(),
                value: value.value.clone(),
            })
            .collect();
        pharmakos_plan_core::instantiate(&text, &[], &offered)
            .map(|_| ())
            .map_err(|error| Error::invalid(error.shown()))
    }

    /// An advised safe playbook, verified FULL, compiled and priced, not yet
    /// filed for a round; or the reason it is not filed.
    ///
    /// `NO_QUALIFYING_PLAN` for one the verifier refuses — the code spec
    /// section 12 names for "nothing that qualifies" — and the doors' own
    /// refusals for one this build cannot execute or the Ledger cannot price
    /// ([`Surface::qualify`]), as `submit_plan` refuses them.
    fn qualify_safe_playbook(&self, seat: SeatId, playbook_jsonc: &str) -> Result<Unfiled, Error> {
        if pharmakos_verifier::is_too_long(playbook_jsonc) {
            return Err(Error::invalid(said!(
                "an advised safe playbook is at most {} characters, like any other",
                pharmakos_verifier::MAX_PLAYBOOK_CHARS
            )));
        }
        // One decode, verified, compiled and priced, as `submit_plan` seals
        // (S3's `vfyq2`, fix pass 1, item 3).
        match self.qualify(seat, playbook_jsonc.to_owned())? {
            sealed::Qualified::Sealable { unfiled, .. } => Ok(*unfiled),
            sealed::Qualified::Refused { report } => Err(Error::new(
                crate::error::Code::NoQualifyingPlan,
                said!(
                    "seat {}'s advised safe playbook does not qualify ({}); the gateway's \
                     fallback is filed instead",
                    seat.raw(),
                    listed_words(&report)
                ),
            )),
        }
    }

    /// What the operator advised a seat for the round the match is in, if it
    /// did.
    pub(crate) fn current_advice(&self, seat: SeatId) -> Option<&Advised> {
        let round = self.host.as_ref()?.runner().round();
        self.seats
            .iter()
            .find(|slot| slot.seat == seat)?
            .advice
            .as_ref()
            .filter(|advised| advised.round == round)
    }

    /// Pre-load last round's playbook as an editable draft and re-verify it.
    ///
    /// Nothing is carried for a seat that sealed nothing, and nothing is
    /// carried for a playbook the **gateway** filed: the safe playbook is not
    /// the player's work, and offering it back as "your draft" would be the
    /// gateway putting words in a seat's mouth. `get_safe_plan` is how a seat
    /// asks for that one.
    fn carry_draft_forward(&mut self, seat: SeatId, round: u32) -> Result<(), Error> {
        let carried = self
            .seat_state(Subject::Seat(seat), seat)?
            .sealed
            .as_ref()
            .filter(|sealed| !sealed.filed_by_the_gateway())
            .map(|sealed| sealed.playbook_jsonc().to_owned());
        let Some(playbook) = carried else {
            // Nothing is carried this round -- the seat sealed nothing, or the
            // gateway filed its safe playbook -- so last round's carried draft
            // is last round's and goes, with what its re-verification found
            // (decisions-log item 112 (3): it outlived its round before).
            let state = self.seat_state_mut(Subject::Seat(seat), seat)?;
            state
                .drafts
                .retain(|draft| draft.draft_id != CARRIED_DRAFT_ID);
            state.continuity = None;
            return Ok(());
        };
        let report = self.verify_for(seat, &playbook, Depth::Full)?;
        let continuity = Continuity {
            draft_id: String::from(CARRIED_DRAFT_ID),
            qualifies: report.qualifies,
            diagnostics: diagnostic_count(&report)?,
            report_hash: report.report_hash.clone(),
        };
        let state = self.seat_state_mut(Subject::Seat(seat), seat)?;
        state
            .drafts
            .retain(|draft| draft.draft_id != CARRIED_DRAFT_ID);
        state.drafts.push(Draft {
            draft_id: String::from(CARRIED_DRAFT_ID),
            label: format!("carried from round {}", round.saturating_sub(1)),
            round,
            playbook_jsonc: playbook,
        });
        // The carried draft replaces last round's, so the rule holds by
        // construction; held here too, as at every door.
        crate::surface::planning::drafts_hold(&state.drafts).map_err(|broken| {
            Error::internal(said!(
                "carrying seat {}'s draft forward broke the draft rule: {}",
                seat.raw(),
                broken.said()
            ))
        })?;
        state.continuity = Some(continuity);
        Ok(())
    }

    /// Verify one seat's playbook against the frozen snapshot.
    ///
    /// The one path from a JSONC file to a report: `verify_plan`, `submit_plan`
    /// and draft continuity all come through here, which is what makes spec
    /// section 11's promise -- "a pre-check and the check at submit are
    /// byte-identical" -- a property of the code rather than of somebody's
    /// care. Nothing here steps or forks anything (AGENTS.md section 3 rule 2).
    ///
    /// # Errors
    ///
    /// As [`Surface::host`], plus [`crate::error::Code::Internal`] when the
    /// rules table does not carry a block the checks read. **Never** for a
    /// playbook that is wrong: that is a report with `qualifies: false`.
    pub(crate) fn verify_for(
        &self,
        seat: SeatId,
        playbook_jsonc: &str,
        depth: Depth,
    ) -> Result<VerifyReport, Error> {
        self.verified_for(seat, playbook_jsonc, depth)
            .map(pharmakos_plan_core::Verified::into_report)
    }

    /// [`Surface::verify_for`], answering with the canonical form the report
    /// was taken over (S3's `vfyq2`, fix pass 1, item 3): what a caller that
    /// goes on to compile, price and seal the file acts on, so the playbook it
    /// acts on is the one the report is of, by construction, and the file is
    /// decoded once from the socket to the seal.
    ///
    /// # Errors
    ///
    /// As [`Surface::verify_for`].
    pub(crate) fn verified_for(
        &self,
        seat: SeatId,
        playbook_jsonc: &str,
        depth: Depth,
    ) -> Result<pharmakos_plan_core::Verified, Error> {
        let snapshot = self.snapshot_bytes()?;
        let scope = self.verifier_scope(seat)?;
        pharmakos_plan_core::verify_jsonc_canonical(
            playbook_jsonc,
            &snapshot,
            &scope,
            self.host()?.rules(),
            depth,
        )
        .map_err(|error| {
            Error::internal(said!(
                "this build cannot verify a playbook: {}",
                error.said()
            ))
        })
    }

    /// The seat's view of the frozen snapshot, as the verifier reads it.
    ///
    /// **Its own beacons, and of everybody else's only what it sighted.** A
    /// verifier scope that carried beacons a seat has not seen would let a
    /// playbook reference one it cannot know about -- the same fog leak
    /// [`crate::fog`] exists to prevent, arriving through the back door.
    ///
    /// # Sighted enemy beacons (the register's S3-04)
    ///
    /// Each enemy beacon the seat sights -- in its live vision now, or in its
    /// memory -- joins the scope as a [`pharmakos_verifier::KnownBeacon`] with
    /// [`pharmakos_verifier::Ownership::EnemyKnown`], beside its sighting, under
    /// the handle the sighting spells (`e_NN`), at the place its freshest
    /// sighting puts it, with its owner and nothing more: no writ
    /// (`MANDATE_KIND_UNSPECIFIED`), no tags and never the core mark, because
    /// a seat sees none of another seat's beacon but where it stands (S2's
    /// plan, decision 5). It is fogged as the briefing is: the same live vision
    /// through the match's fog filter and the same sighting table
    /// ([`Surface::verifier_sightings`]). The per-beacon facts the licence half
    /// sets are pushed after every beacon, and only for the seat's own.
    ///
    /// # Sightings, with their ages (S2's Attack freshness)
    ///
    /// From S2 the scope carries the seat's own sightings of other seats'
    /// beacons and commanders, live ones at an age of 0 and remembered ones
    /// at their sighting's age ([`Surface::verifier_sightings`]): what the
    /// verifier's Attack freshness reads (`E0418`, `W0708`, `W0709` and,
    /// from M7's `reach1`, `W0720`), and nothing else. From M7's `sense2a`
    /// each says too how long ago the seat was told of it, where that is later
    /// than it was taken, which those codes' words give beside its age, and
    /// from M8's `rumour0` whether the seat holds only unconfirmed looks of the
    /// thing, which `W0724` reads. Every one is a `report_hash` input.
    ///
    /// # Enemy guns and grades (M6's `tamp2`)
    ///
    /// The enemy guns the seat has seen, live or remembered, and the grade in
    /// force at each enemy Stake in its live vision (`surface/seen.rs`'s module doc):
    /// what the Ledger's tampering warnings read. Never what rote a gun runs.
    ///
    /// `is_core` marks the seat's `b_00`, by the rule
    /// `crate::surface::knowledge::core_beacon_of` states and the wire's
    /// `BeaconSummary.core` reads (the register's S1-13).
    ///
    /// # The map's features and the commander (S1's targeting)
    ///
    /// Every vent and seam on the map, as [`crate::targeting::feature_reads`]
    /// reads it for this seat: the four facts targeting.md's "Surfaces" names
    /// (id, kind, grade, a live bit), the anchor column the name spells, and
    /// `covered_by`, the seat's own living beacon whose sphere holds the
    /// feature, the lowest when several do, as `b_NN` (decisions-log item
    /// 131 (4) (d): two of the verifier's three targeting lints read the last
    /// two). Each is open or lost as the seat was last told, as targeting's
    /// ranking and `get_map_summary.features` have it; `covered_by` names
    /// only the seat's own beacons, so another seat's coverage is in nobody's
    /// view. From M7's `sense2b` each carries the height its seat believes it
    /// stands at ([`believed_height`]), which `W0723` reads for a gun raised
    /// `on` one. Then where the seat's commander stands, as a voxel, or nothing
    /// when it is not standing anywhere. The verifier **checks** against all
    /// of it and never ranks (AGENTS.md section 3 rule 2): no travel, cost or
    /// order reaches the scope. Every field is a `report_hash` input
    /// ([`pharmakos_verifier::Scope`]'s encoding), which is why the view is
    /// built from the frozen world and nothing else.
    ///
    /// # Errors
    ///
    /// As [`Surface::host`] and [`crate::targeting::feature_reads`].
    pub(crate) fn verifier_scope(&self, seat: SeatId) -> Result<VerifierScope, Error> {
        let world = self.host()?.world();
        // The price's facts first, so the report's `W0602` and the figure a
        // seal carries read one set of them.
        let mut scope = self.price_view(seat)?;
        let mut sighted: Vec<(String, SeatId)> = Vec::new();
        for look in self.verifier_sightings(seat)? {
            let what = look.sighting.what.clone();
            let fresher = scope
                .sighting(&what)
                .is_none_or(|held| look.sighting.age_ms < held.age_ms);
            if let pharmakos_verifier::Sighted::Beacon(handle) = &what {
                sighted.push((handle.clone(), look.owner));
            }
            scope.push_sighting(look.sighting);
            // The scope keeps the freshest look of one thing, and of two as
            // fresh the first, so a remembered one of a thing in sight now is
            // not the look it holds, and neither when the seat was told of it
            // nor its word is said of the look it has now.
            if fresher {
                scope
                    .set_told_age(&what, look.told_age_ms)
                    .map_err(|error| scope_refused(&error))?;
                if look.only_unconfirmed {
                    scope
                        .set_unconfirmed(&what)
                        .map_err(|error| scope_refused(&error))?;
                }
            }
        }
        push_enemy_beacons(&sighted, &mut scope)?;
        // M6's `tamp2`: the enemy guns the seat has seen and the grades in
        // its live vision, after the beacons they are said beside.
        let vision = LiveVision::of(world);
        for gun in self.known_guns(seat, &vision)? {
            scope
                .push_known_gun(gun)
                .map_err(|error| scope_refused(&error))?;
        }
        for (handle, grade) in self.enemy_grades(seat, &vision)? {
            scope
                .set_enemy_grade(&handle, grade)
                .map_err(|error| scope_refused(&error))?;
        }
        push_own_licence_facts(world, &self.held, seat, &mut scope)?;
        // M4's `sur2`: each ward's guarantors, after its holdfast facts, so
        // the scope's check reads the two together.
        push_own_guarantors(world, &own_stake_names(world, seat)?, &mut scope)?;

        let ground = world
            .ground_of(seat)
            .ok_or_else(|| Error::internal(said!("seat {} has no ground", seat.raw())))?;
        for read in crate::targeting::feature_reads(world, Some(seat))? {
            let height = believed_height(&ground, [read.x, read.y])?;
            let name = read.name.clone();
            scope.push_feature(pharmakos_verifier::KnownFeature {
                feature_id: read.name,
                kind: match read.kind {
                    pharmakos_sim::features::FeatureKind::Vent => {
                        pharmakos_verifier::FeatureKind::Vent
                    }
                    pharmakos_sim::features::FeatureKind::Seam => {
                        pharmakos_verifier::FeatureKind::Seam
                    }
                },
                grade: crate::surface::knowledge::grade_proto(read.grade),
                x: read.x,
                y: read.y,
                live: read.live,
                covered_by: read.covered_by.map(pharmakos_sim::tables::own_beacon_name),
            });
            if let Some(z) = height {
                scope
                    .set_feature_height(&name, z)
                    .map_err(|error| scope_refused(&error))?;
            }
        }
        scope.set_commander(
            crate::targeting::commander_point(world, seat).map(crate::view::voxel_of),
        );
        Ok(scope)
    }

    /// What a seal is priced over (decisions-log item 291): the seat's
    /// economy, its own beacons and its own cables, each with whether it was
    /// told whole, as the hosted world holds them, which in a Lull is the
    /// frozen snapshot. [`Surface::verifier_scope`] starts from it, so the
    /// report's figure and the seal's are read from the same facts; and it
    /// holds nothing the price does not read: no sighting, which a resume has
    /// not named yet when it prices its restored seals, so every maker of one
    /// seal reads one input.
    ///
    /// # Errors
    ///
    /// As [`Surface::host`] and [`Surface::verifier_scope`].
    pub(crate) fn price_view(&self, seat: SeatId) -> Result<VerifierScope, Error> {
        let world = self.host()?.world();
        let row = world
            .seats()
            .seats()
            .iter()
            .position(|held| *held == seat.raw())
            .ok_or_else(|| Error::not_found(said!("this match has no seat {}", seat.raw())))?;
        let mut scope = VerifierScope::new(seat, self.seat_economy(seat)?);
        push_own_beacons(world, seat, row, &mut scope)?;
        push_own_cables(world, seat, &own_stake_names(world, seat)?, &mut scope)
            .map_err(|error| scope_refused(&error))?;
        Ok(scope)
    }

    /// Put an event on the segment's bus, witnessed by the seats that see
    /// where it happened as the hosted world stands now -- by nobody, with no
    /// match hosted ([`crate::feed::Witnesses`]).
    ///
    /// # Errors
    ///
    /// As [`SegmentFeed::publish`].
    pub fn publish(&mut self, event: Event) -> Result<(), Error> {
        let sight = self
            .host
            .as_ref()
            .map_or_else(LiveVision::default, |host| LiveVision::of(host.world()));
        let witnesses = Witnesses::of(
            &sight,
            self.seats.iter().map(|slot| slot.seat),
            &event.told_to(),
        )?;
        self.feed.publish(event, witnesses)
    }

    /// The segment's feed, unfiltered. For the host and the watch rig, never for
    /// a client.
    #[must_use]
    pub const fn feed(&self) -> &SegmentFeed {
        &self.feed
    }

    /// The match's fog policy, to read. The handlers build a
    /// [`crate::fog::FogFilter`] from it and the host's vision; none of them
    /// may change it.
    #[must_use]
    pub(crate) const fn fog_policy(&self) -> &FogPolicy {
        &self.fog
    }

    /// `get_status`: the footer, the match's preset and, for a seat, whether it
    /// holds a seal of the current round (`gp.api.v1.GetStatusResponse`; S3's
    /// `probw`).
    ///
    /// The preset is written in [`Preset::name`]'s spelling, the config line's
    /// and a save's, which is the lower-case wire name of `gp.api.v1.Preset`
    /// (`crate::probation`'s tests hold the two equal); with no match hosted it
    /// is left out, `PRESET_UNSPECIFIED`. The seal is the test
    /// [`Surface::begin_push`]'s filing applies, a seal whose round is the
    /// match's round, whoever filed it; it is told to that seat only, true or
    /// false, and left out for every token that is not a seat.
    ///
    /// The built-in operator advising a seat calls through that seat's own,
    /// narrower token ([`crate::serve::ADVISOR_METHODS`]), on which
    /// `get_status` already stands: so it is told **its own seat's** value,
    /// which is that seat's own knowledge and the same thing the seat's token
    /// is told, and nothing about any other seat (S3's `probw`, its last pass;
    /// `an_advisor_is_told_its_own_seats_seal_and_no_other`).
    fn get_status(&self, subject: Subject) -> Json {
        let mut entries = vec![(String::from("status"), self.time.footer())];
        let Some(host) = self.host.as_ref() else {
            return Json::Object(entries);
        };
        entries.push((
            String::from("preset"),
            Json::String(String::from(self.preset.name())),
        ));
        let round = host.runner().round();
        if let Some(seat) = subject.seat() {
            let sealed = self.seats.iter().any(|slot| {
                slot.seat == seat
                    && slot
                        .sealed
                        .as_ref()
                        .is_some_and(|sealed| sealed.round() == round)
            });
            entries.push((String::from("sealed_this_round"), Json::Bool(sealed)));
        }
        Json::Object(entries)
    }

    /// One seat's private state, if `subject` is that seat.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::ForbiddenScope`] when the subject is anybody else
    /// -- another seat, a spectator, or `admin`, which "can never read another
    /// seat's playbooks, drafts or knowledge" (spec section 12) --  and
    /// [`crate::error::Code::NotFound`] when the match has no such seat.
    pub fn seat_state(&self, subject: Subject, seat: SeatId) -> Result<&SeatState, Error> {
        Surface::check_own_seat(subject, seat)?;
        self.seats
            .iter()
            .find(|slot| slot.seat == seat)
            .ok_or_else(|| Error::not_found(said!("this match has no seat {}", seat.raw())))
    }

    /// One seat's private state, to change, if `subject` is that seat.
    ///
    /// # Errors
    ///
    /// As [`Surface::seat_state`].
    pub(crate) fn seat_state_mut(
        &mut self,
        subject: Subject,
        seat: SeatId,
    ) -> Result<&mut SeatState, Error> {
        Surface::check_own_seat(subject, seat)?;
        self.seats
            .iter_mut()
            .find(|slot| slot.seat == seat)
            .ok_or_else(|| Error::not_found(said!("this match has no seat {}", seat.raw())))
    }

    /// The one secrecy gate.
    fn check_own_seat(subject: Subject, seat: SeatId) -> Result<(), Error> {
        if subject.seat() == Some(seat) {
            return Ok(());
        }
        Err(Error::forbidden(said!(
            "{} may not read or write seat {}'s playbooks, drafts, notebook or knowledge: they \
             never leave the gateway for anybody but that seat (spec section 12)",
            pharmakos_proto::json::grammar::quoted(&subject.render()),
            seat.raw()
        )))
    }

    /// Store a draft for a seat without going through `save_draft`.
    ///
    /// T13 built `save_draft`, so this is no longer the only way in: what it is
    /// now is the **host's and a test's** way to seed a seat's private store
    /// directly, which is how the secrecy tests get something to fail to read.
    /// It takes the subject like every other path to the private store, so it
    /// is not a way around the secrecy gate; what it is around is the method's
    /// bounds on a label, an id and a count, which is why nothing a **client**
    /// sends reaches it.
    ///
    /// # Errors
    ///
    /// As [`Surface::seat_state_mut`].
    pub fn store_draft(
        &mut self,
        subject: Subject,
        seat: SeatId,
        draft: Draft,
    ) -> Result<(), Error> {
        let state = self.seat_state_mut(subject, seat)?;
        state.drafts.retain(|held| held.draft_id != draft.draft_id);
        state.drafts.push(draft);
        Ok(())
    }

    /// Answer one JSON-RPC request.
    ///
    /// `token` is what the client sent -- `None` when it sent none at all.
    /// `vision` is the host's answer to "what can this seat see", which the fog
    /// filter asks and the gateway never computes.
    ///
    /// Always returns a JSON-RPC response object: a refusal is an answer, and
    /// every attempt is in the audit log either way.
    pub fn call<V: Vision>(
        &mut self,
        token: Option<&Token>,
        request: &Request,
        vision: &V,
    ) -> Json {
        let action = call_action(&request.method);
        let (handle, subject, scopes) = match self.identify(token) {
            Ok(triple) => triple,
            Err(error) => {
                self.audit
                    .refused(self.time.tick, None, None, action, &error);
                return rpc::failure(&request.id, &error);
            }
        };
        // The limiter runs after the token is known and is logged against it: a
        // rate-limited call is an *authenticated* call, and a log line that said
        // only "somebody went too fast" would be the least useful line in the
        // file.
        if let Err(error) = self.admit(handle, self.time.tick) {
            self.audit
                .refused(self.time.tick, Some(subject), Some(handle), action, &error);
            return rpc::failure(&request.id, &error);
        }

        let outcome = self.serve(handle, subject, scopes, request, vision);
        let (response, recorded) = match outcome {
            Ok(result) => (rpc::success(&request.id, result), Outcome::Ok),
            Err(error) => {
                let refused = Outcome::Refused(error.code());
                (rpc::failure(&request.id, &error), refused)
            }
        };
        // The one measure of every answer this surface makes, for a socket and
        // for a seat this process plays or advises alike (S3's `outcap`): an
        // answer past the cap is never sent and never cut. The call stands; its
        // answer is withheld, said in the error that goes in its place. The
        // audit log tells the truth: the call's own line keeps its true
        // outcome, and a second line says its answer was withheld.
        let bounded = rpc::bounded_within(self.answer_cap, &request.id, &request.method, response);
        self.audit.record(
            self.time.tick,
            Some(subject),
            Some(handle),
            action.clone(),
            recorded,
        );
        match bounded {
            Ok(response) => response,
            Err(withheld) => {
                self.audit.withheld(crate::audit::Withheld::TooLarge);
                self.audit.refused(
                    self.time.tick,
                    Some(subject),
                    Some(handle),
                    action.replacen("call ", "withhold answer ", 1),
                    &withheld.error,
                );
                withheld.response
            }
        }
    }

    /// Step 1: who is this.
    fn identify(
        &self,
        token: Option<&Token>,
    ) -> Result<(Handle, Subject, scopes::ScopeSet), Error> {
        let token = token.ok_or_else(|| {
            Error::unauthenticated("this call carried no token; the lobby mints one per seat")
        })?;
        let grant: &Grant = self
            .tokens
            .authenticate(token, &self.match_id, self.time.tick)?;
        Ok((grant.handle, grant.subject, grant.scopes))
    }

    /// Count one call against the token's own budget, making the limiter on
    /// first use.
    ///
    /// Ordered storage, walked and kept in handle order: no hash map anywhere
    /// near the gateway's state (AGENTS.md section 4.4).
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::RateLimited`] from [`RateLimiter::admit`].
    fn admit(
        &mut self,
        handle: Handle,
        tick: pharmakos_sim::math::quantity::Tick,
    ) -> Result<(), Error> {
        if !self.limiters.iter().any(|(held, _)| *held == handle) {
            let limits = self
                .in_process_of(handle)
                .map_or(self.limits, |treatment| treatment.limits);
            self.limiters
                .push((handle, RateLimiter::with_limits(limits)));
            self.limiters.sort_by_key(|(held, _)| held.raw());
        }
        let index = self
            .limiters
            .iter()
            .position(|(held, _)| *held == handle)
            .ok_or_else(|| Error::internal("the rate limiter lost a token it just made"))?;
        let (_, limiter) = self
            .limiters
            .get_mut(index)
            .ok_or_else(|| Error::internal("the rate limiter lost a token it just made"))?;
        limiter.admit(tick)
    }

    /// Steps 3 to 6.
    fn serve<V: Vision>(
        &mut self,
        handle: Handle,
        subject: Subject,
        held: scopes::ScopeSet,
        request: &Request,
        vision: &V,
    ) -> Result<Json, Error> {
        let method = scopes::method_from_wire(&request.method)
            .ok_or_else(|| crate::error::unknown_method(&request.method))?;
        let needed = scopes::required(method).ok_or_else(|| {
            Error::internal(said!(
                "`{}` carries no required_scope annotation, so this build cannot say who may \
                 call it",
                pharmakos_proto::json::grammar::quoted(&request.method)
            ))
        })?;
        if !held.holds(needed) {
            return Err(Error::forbidden(said!(
                "`{}` needs the `{}` scope, and this token holds `{}`",
                pharmakos_proto::json::grammar::quoted(&request.method),
                pharmakos_proto::json::grammar::quoted(&scopes::scope_wire_name(needed)),
                pharmakos_proto::json::grammar::quoted(&held.render())
            )));
        }
        if planning(needed) && !self.time.planning_open() {
            return Err(Error::phase_closed(said!(
                "`{}` is a planning method, and planning is closed during the Push and the \
                 recap",
                pharmakos_proto::json::grammar::quoted(&request.method)
            )));
        }

        let scratch = method == Method::GetView
            && self
                .in_process_of(handle)
                .is_some_and(|treatment| treatment.scratch_view);
        // A token the host minted for itself (a built-in seat, an advisor):
        // the player's own library is never its to read (decisions-log item
        // 263 (4)).
        let caller = Caller {
            subject,
            handle,
            host_minted: self.in_process_of(handle).is_some(),
        };
        let mut result = if scratch {
            // See [`InProcess::scratch_view`]. The view feed is derived,
            // unhashed state, so a copy answers exactly what the real one
            // would, and putting the real one back leaves every viewer's state
            // and the feed's stamp as they were.
            let mut kept = self.views.clone();
            let answered = self.dispatch(method, caller, held, request, vision);
            // Keep the entity lists the scratch call holds for its listings
            // (S3's `outcap`), so an advisor pages its entities as a socket does.
            kept.keep_held_of(&mut self.views);
            self.views = kept;
            answered?
        } else {
            self.dispatch(method, caller, held, request, vision)?
        };
        if let Json::Object(entries) = &mut result {
            entries.push((String::from("_status"), self.time.footer()));
        }
        Ok(result)
    }

    /// Step 6: the method slice.
    ///
    /// One arm per method of the schema, so a method T1 adds fails to compile
    /// here rather than falling into the catch-all and answering `INTERNAL` to
    /// a client that had every right to call it.
    fn dispatch<V: Vision>(
        &mut self,
        method: Method,
        caller: Caller,
        held: scopes::ScopeSet,
        request: &Request,
        vision: &V,
    ) -> Result<Json, Error> {
        let Caller {
            subject,
            host_minted,
            ..
        } = caller;
        match method {
            Method::GetStatus => Ok(self.get_status(subject)),
            Method::WaitFor => self.wait_for(subject, held, request),
            Method::GetSegmentFeed => {
                let captioned = self.captioned(subject, host_minted);
                self.segment_feed(subject, held, request, captioned)
            }
            Method::SaveNotes => self.save_notes(subject, request),
            Method::SaveRote => self.save_rote(subject, host_minted, request),
            Method::SaveDoctrine => self.save_doctrine(subject, host_minted, request),
            Method::SetReady => self.set_ready(subject, request),

            // Knowledge.
            Method::GetBriefing => self.get_briefing(subject, held, request),
            Method::GetRecap => self.get_recap(subject, request),
            Method::ListBeacons => self.list_beacons(subject, held, request, vision),
            Method::GetBeacon => self.get_beacon(subject, held, request, vision),
            Method::GetMapSummary => self.get_map_summary(subject, request),
            Method::GetEconomyForecast => self.get_economy_forecast(subject, request),
            Method::EstimateRoute => self.estimate_route(subject, request),

            // Docs and planning.
            Method::GetSchema => Surface::get_schema(request),
            Method::ListTemplates => self.list_templates(subject, request),
            Method::GetVocabulary => self.get_vocabulary(subject, host_minted),
            Method::InstantiateTemplate => self.instantiate_template(subject, request),
            Method::VerifyPlan => self.verify_plan(subject, request),
            Method::RenderPlan => self.render_plan(subject, request),
            Method::PatchPlan => Surface::patch_plan(request),
            Method::SaveDraft => self.save_draft(subject, request),
            Method::ListDrafts => self.list_drafts(subject),
            Method::GetDraft => self.get_draft(subject, request),
            Method::GetSafePlan => self.get_safe_plan(subject),
            Method::GetStewardDraft => self.get_steward_draft(subject),
            Method::GetSteward => self.get_steward(subject, host_minted),
            Method::PatchDoctrine => self.patch_doctrine(subject, host_minted, request),
            Method::ResolveRefs => self.resolve_refs(subject, request),
            Method::SetValueText => self.set_value_text(subject, request),
            Method::NewRule => self.new_rule(request),
            Method::ComposeWallBox => self.compose_wall_box(subject, request, vision),
            Method::ComposeBuildTarget => self.compose_build_target(subject, request, vision),
            Method::ComposeRecycleStructure => self.compose_recycle_structure(subject, request),
            Method::ComposeTurnSentry => self.compose_turn_sentry(subject, request),
            Method::ComposeTamper => self.compose_tamper(subject, request),
            Method::SubmitPlan => self.submit_plan(subject, request),

            // The view.
            Method::GetView => self.get_view(caller, held, request, vision),

            // Match control. Four of the five `admin` methods, and the only
            // handlers of this crate that may drive the match --
            // `surface/control.rs` says why, and `tests/confinement.rs` holds
            // the rule. The fifth turns the view's test switch, and drives
            // nothing.
            Method::EndLull => self.serve_end_lull(),
            Method::AdvancePush => self.serve_advance_push(request),
            Method::EndRecap => self.serve_end_recap(),
            Method::ReportHostClock => self.serve_report_host_clock(request),
            Method::SetUnreportedView => self.serve_set_unreported_view(caller, request),

            // The four `gateway.proto` gives no request/response pair at all
            // (`query_area`, `list_known_enemies`, `get_reports`,
            // `get_capabilities`), plus `METHOD_UNSPECIFIED`, which
            // `method_from_wire` already refuses before a handler is reached.
            // Every method with a pair has an arm above.
            other => Err(Error::internal(said!(
                "`{}` is in the schema and this build does not serve it: `gateway.proto` gives it \
                 no request/response pair, because no client calls it yet and the stage that \
                 introduces what it reports on is the stage that will know what it takes",
                pharmakos_proto::json::grammar::quoted(&scopes::method_wire_name(other))
            ))),
        }
    }

    /// `wait_for`: has the trigger fired since the caller's mark?
    ///
    /// **It polls; it does not block, and it must not.** A long poll waits on a
    /// clock, and the gateway reads none (AGENTS.md section 4.5, decisions-log
    /// item 99's closing note). Blocking on a condition instead would be worse
    /// rather than better: the surface answers one call at a time and the host
    /// steps the match between calls, so a handler that waited for the phase to
    /// change would be waiting for something only its own caller's return can
    /// cause. So `timeout_ms` is validated and capped -- the shape v1.1
    /// publishes -- and the answer comes back at once, with `fired: false`
    /// where a blocking implementation would have waited. `gateway.proto`
    /// already says a timeout is a normal result and not an error. The cap is
    /// [`MAX_WAIT_MS`], and a timeout over it is refused rather than clamped:
    /// see that constant.
    ///
    /// The two triggers use two marks, and the difference is not cosmetic:
    ///
    /// * `phase_change` carries a **phase mark** ([`crate::time::PhaseMark`]),
    ///   which is tied to the match rather than to the segment. A
    ///   snapshot-tied cursor would go stale at the exact moment the phase
    ///   changed, which is the one moment this trigger exists for.
    /// * `feed_digest` carries the feed's own opaque cursor, and fires when
    ///   this viewer has an event it has not been shown.
    fn wait_for(
        &self,
        subject: Subject,
        held: scopes::ScopeSet,
        request: &Request,
    ) -> Result<Json, Error> {
        let trigger = request
            .string_param("trigger")?
            .ok_or_else(|| Error::invalid("`trigger` is `phase_change` or `feed_digest`"))?;
        if let Some(timeout) = request.integer_param("timeout_ms")? {
            if timeout < 0 {
                return Err(Error::invalid(
                    "`timeout_ms` is game milliseconds and is never negative",
                ));
            }
            if timeout > i64::from(MAX_WAIT_MS) {
                return Err(Error::invalid(said!(
                    "`timeout_ms` is at most {} game milliseconds and this \
                     is {}",
                    MAX_WAIT_MS,
                    timeout
                )));
            }
        }
        let cursor = request.string_param("cursor")?.unwrap_or_default();
        let (fired, next) = match trigger {
            "phase_change" => {
                let mark = crate::time::PhaseMark::of(self.match_seed, self.time);
                let fired = !cursor.is_empty()
                    && crate::time::PhaseMark::parse(cursor, self.match_seed)? != mark;
                (fired, mark.render())
            }
            "feed_digest" => {
                let viewer = self.viewer_of(subject, held);
                let page = self.feed.page(
                    viewer,
                    &self.fog,
                    Some(cursor).filter(|text| !text.is_empty()),
                    crate::feed::MAX_PAGE_EVENTS,
                )?;
                (!page.events.is_empty(), page.next_cursor.render())
            }
            other => {
                return Err(Error::invalid(said!(
                    "`trigger` is `phase_change` or `feed_digest`, and this is `{}`",
                    pharmakos_proto::json::grammar::quoted(other)
                )));
            }
        };
        Ok(Json::Object(vec![
            (String::from("fired"), Json::Bool(fired)),
            (String::from("status"), self.time.footer()),
            (String::from("cursor"), Json::String(next)),
        ]))
    }

    /// Who a subject is, to the fog filter.
    #[allow(
        clippy::unused_self,
        reason = "a method, not a free function: who a subject is to the fog filter is the \
                  surface's answer, and the day a match carries a spectator policy of its own \
                  this reads it"
    )]
    fn viewer_of(&self, subject: Subject, held: scopes::ScopeSet) -> Viewer {
        match subject {
            Subject::Seat(seat) => Viewer::Seat(seat),
            Subject::Spectator => Viewer::Spectator {
                nofog: held.holds(Scope::SpectateNofog),
            },
            Subject::Admin => Viewer::Admin,
        }
    }

    /// The seat a subject is, or a refusal.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::ForbiddenScope`] for a spectator or the lobby:
    /// neither has a briefing, a draft or a plan, and `admin` "can never read
    /// another seat's playbooks, drafts or knowledge" (spec section 12).
    pub(crate) fn seat_of(subject: Subject, what: &str) -> Result<SeatId, Error> {
        subject.seat().ok_or_else(|| {
            Error::forbidden(said!(
                "only a seat has {}",
                pharmakos_proto::json::grammar::quoted(what)
            ))
        })
    }

    /// `save_notes`: the private seat notebook, at the rules table's size.
    fn save_notes(&mut self, subject: Subject, request: &Request) -> Result<Json, Error> {
        let seat = subject
            .seat()
            .ok_or_else(|| Error::forbidden("only a seat has a notebook"))?;
        let notes = request
            .string_param("notes")?
            .ok_or_else(|| Error::invalid("`notes` is the notebook's new contents"))?;
        // Tuning values come from the rules table, never from a constant
        // (AGENTS.md section 12): `verifier.notebook_max_chars`, 4,000 today.
        let maximum = self
            .rules
            .message()
            .verifier
            .as_ref()
            .map(|verifier| verifier.notebook_max_chars)
            .ok_or_else(|| {
                Error::internal(
                    "this rules table has no verifier block, so the notebook has no size",
                )
            })?;
        // Compared as counts, never through a cast that saturates.
        let bound = usize::try_from(maximum).map_err(|_| {
            Error::internal("the notebook's bound does not fit this platform's sizes")
        })?;
        let characters = notes.chars().count();
        if characters > bound {
            return Err(Error::invalid(said!(
                "the notebook holds {} characters and this is {}; it is never \
                 silently truncated",
                maximum,
                characters
            )));
        }
        let state = self.seat_state_mut(subject, seat)?;
        notes.clone_into(&mut state.notebook);
        Ok(Json::Object(vec![(
            String::from("characters"),
            Json::Number(characters.to_string()),
        )]))
    }

    /// `set_ready`: the seat says the Lull may end.
    fn set_ready(&mut self, subject: Subject, request: &Request) -> Result<Json, Error> {
        let seat = subject
            .seat()
            .ok_or_else(|| Error::forbidden("only a seat is ready"))?;
        let ready = request.bool_param("ready")?.unwrap_or(true);
        let state = self.seat_state_mut(subject, seat)?;
        state.ready = ready;
        let footer = self.time.footer();
        Ok(Json::Object(vec![(String::from("status"), footer)]))
    }

    /// `get_segment_feed`: fog-filtered events, 60-second digests, an opaque
    /// cursor.
    fn segment_feed(
        &self,
        subject: Subject,
        held: scopes::ScopeSet,
        request: &Request,
        captioned: Option<SeatId>,
    ) -> Result<Json, Error> {
        let viewer = self.viewer_of(subject, held);
        let cursor = request.string_param("cursor")?;
        // The detail budget is the ceiling and `limit` asks for no more than it:
        // a client may always ask for less than its budget, and never for more
        // (spec section 12, "Budgets"; [`crate::detail`] for the salience rule
        // that makes the events the part a budget cuts).
        let budget = crate::detail::events(crate::detail::of(request)?);
        let limit = crate::surface::knowledge::limit_param(request, budget)?;
        let page = self.feed.page(viewer, &self.fog, cursor, limit)?;

        let events: Vec<Json> = page
            .events
            .iter()
            .map(|event| {
                let mut entries = vec![
                    (
                        String::from("at_ms"),
                        Json::Number(event.at_ms.raw().to_string()),
                    ),
                    (
                        String::from("kind"),
                        Json::String(event.kind.name().to_owned()),
                    ),
                    (String::from("text"), Json::String(event.text.clone())),
                ];
                // `Event.at`, where the viewer may be told it happened
                // (decisions-log item 279; [`Event::told_at`]). A line the
                // viewer sees was already filtered by that place.
                if let Some(at) = event.told_at() {
                    entries.push((String::from("at"), voxel_json(at)));
                }
                // `Event.seen_ms`, on a line its seat was told later than what
                // it tells was seen ([`Event::seen_ms`]).
                if let Some(seen) = event.seen_ms {
                    entries.push((
                        String::from("seen_ms"),
                        Json::Number(seen.raw().to_string()),
                    ));
                }
                // `Event.told_at`, on a line brought to one of the seat's Stakes
                // ([`Event::brought_to`]).
                if let Some(at) = event.brought_to {
                    entries.push((String::from("told_at"), voxel_json(at)));
                }
                // `Event.ledger_memo`, on a memo's line and no other: the
                // same text as `text`, and which memo (S3's plan, E5).
                if let Some(memo) = event.memo {
                    entries.push((String::from("ledger_memo"), memo.json(&event.text, None)));
                }
                // `Event.caption`, in the reading seat's own words, to the
                // lobby's human seat's own client alone ([`crate::caption`]).
                if let (Some(viewer), Some(caption)) = (captioned, event.caption)
                    && caption.for_reader(viewer)
                {
                    let words =
                        crate::strings::caption(caption, viewer, &|seat| self.seat_title(seat));
                    entries.push((String::from("caption"), Json::String(words)));
                }
                Json::Object(entries)
            })
            .collect();
        let digests: Vec<Json> = page
            .digests
            .iter()
            .map(|digest| {
                let counts: Vec<Json> = digest
                    .counts
                    .iter()
                    .map(|(kind, count)| {
                        Json::Object(vec![
                            (String::from("kind"), Json::String(kind.name().to_owned())),
                            (String::from("count"), Json::Number(count.to_string())),
                        ])
                    })
                    .collect();
                Json::Object(vec![
                    (
                        String::from("from_ms"),
                        Json::Number(digest.from_ms.raw().to_string()),
                    ),
                    (
                        String::from("to_ms"),
                        Json::Number(digest.to_ms.raw().to_string()),
                    ),
                    (String::from("text"), Json::String(digest.text.clone())),
                    (String::from("counts"), Json::Array(counts)),
                ])
            })
            .collect();

        Ok(Json::Object(vec![
            (String::from("events"), Json::Array(events)),
            (String::from("digests"), Json::Array(digests)),
            (
                String::from("next_cursor"),
                Json::String(page.next_cursor.render()),
            ),
        ]))
    }
}

/// A place on the wire (`gp.v1.Voxel`).
fn voxel_json(at: pharmakos_proto::gp::v1::Voxel) -> Json {
    Json::Object(vec![
        (String::from("x"), Json::Number(at.x.to_string())),
        (String::from("y"), Json::Number(at.y.to_string())),
        (String::from("z"), Json::Number(at.z.to_string())),
    ])
}

/// The ordinal of the beacon whose raw asset id is `raw`, where that beacon
/// stands: `None` for an id that names no beacon, or one whose row is freed,
/// taken again or holds no living beacon.
fn standing_ordinal(world: &pharmakos_sim::world::World, raw: u32) -> Option<u32> {
    let beacons = world.beacons();
    for (row, (id, ordinal)) in beacons.ids().iter().zip(beacons.ordinals()).enumerate() {
        if let Ok(asset) =
            pharmakos_sim::knowledge::AssetId::of_beacon(pharmakos_sim::tables::BeaconId::new(*id))
            && asset.raw() == raw
            && beacons.stands(row)
        {
            return Some(*ordinal);
        }
    }
    None
}

/// The beacon a tampering event is about, by its id: `subject` itself where it
/// is a beacon, and the home of the machine it names otherwise. `None` for a
/// machine whose row or home is gone.
fn home_stake(
    world: &pharmakos_sim::world::World,
    subject: pharmakos_sim::knowledge::AssetId,
) -> Option<u32> {
    use pharmakos_sim::knowledge::AssetId;
    if subject.tag() == AssetId::TAG_BEACON {
        return Some(subject.index());
    }
    let structures = world.structures();
    let row = structures.ids().iter().position(|id| {
        AssetId::of_structure(pharmakos_sim::tables::StructureId::new(*id))
            .is_ok_and(|asset| asset == subject)
    })?;
    structures
        .homes()
        .get(row)
        .filter(|home| home.is_some())
        .map(|home| home.raw())
}

/// Each standing Stake its seat knows to be in doubt ([`HeldLines::tells_doubt`]),
/// by its seat and its own name's ordinal, ascending ([`Tampering::doubt`]).
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a beacon column shorter than its
/// table.
fn stakes_in_doubt(
    world: &pharmakos_sim::world::World,
    held: &HeldLines,
) -> Result<Vec<(SeatId, u32)>, Error> {
    let beacons = world.beacons();
    let mut found: Vec<(u8, u32)> = Vec::new();
    for row in 0..beacons.ids().len() {
        let stake = BeaconId::new(column_of(beacons.ids(), row, "id")?);
        if held.tells_doubt(world, stake) && beacons.stands(row) {
            found.push((
                column_of(beacons.seats(), row, "seat")?,
                column_of(beacons.ordinals(), row, "ordinal")?,
            ));
        }
    }
    found.sort_unstable();
    Ok(found
        .into_iter()
        .map(|(seat, ordinal)| (SeatId::new(seat), ordinal))
        .collect())
}

/// The Stake of `seat` whose machine passed the challenge `event` tells of, as
/// [`stake_at`] gives it.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for an event that names no place, which the
/// sim never writes.
fn challenged_stake(
    world: &pharmakos_sim::world::World,
    seat: SeatId,
    event: &pharmakos_sim::events::Event,
) -> Result<Option<(u32, u32)>, Error> {
    let at = event
        .at
        .ok_or_else(|| Error::internal("a challenge was passed and the sim named no place"))?;
    Ok(stake_at(world, seat, crate::view::voxel_of_position(at)))
}

/// The row of `rows`, kept in the order of `key_of`, that `key` names, `opened`
/// in its place when there is none.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a place past the rows, which a search of
/// them never gives.
fn row_of<'a, T, K: Ord>(
    rows: &'a mut Vec<T>,
    key: &K,
    key_of: impl Fn(&T) -> K,
    opened: impl FnOnce() -> T,
) -> Result<&'a mut T, Error> {
    let at = match rows.binary_search_by(|row| key_of(row).cmp(key)) {
        Ok(at) => at,
        Err(at) => {
            rows.insert(at, opened());
            at
        }
    };
    rows.get_mut(at)
        .ok_or_else(|| Error::internal("a recap's row is not where it was put"))
}

/// What a `fired_on_card` counts by in the recap's record, and whether the unit
/// the gun opened on was its own seat's.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for an event the sim never writes: no seat
/// or place, a card past a rote's places, or a reading or a machine this build
/// does not name.
fn card_fire(event: &pharmakos_sim::events::Event) -> Result<(SentryFireKey, bool), Error> {
    let seat = event.seat.ok_or_else(|| {
        Error::internal("a Sentry fired on a card and the sim named no seat for it")
    })?;
    let at = event.at.ok_or_else(|| {
        Error::internal("a Sentry fired on a card and the sim named no place for it")
    })?;
    let at = crate::view::voxel_of_position(at);
    let fire = crate::strings::CardFire::of(event.value);
    // A card's place in a rote, from 1: the bound the save holds a
    // record to (`last_push`'s `check_sentry_fire`), held here too,
    // so the gateway never writes a save it would refuse.
    let card = match u8::try_from(fire.card) {
        Ok(card) if card >= 1 && usize::from(card) <= pharmakos_sim::rote::MAX_ROTE_CARDS => card,
        _ => {
            return Err(Error::internal(said!(
                "a Sentry fired on card {}, which is not a card's place in a rote",
                fire.card
            )));
        }
    };
    // The card's reading (S4's slice 2), one this build names: the
    // bound the save holds a record to, held here too. The sim writes
    // one on every line, so none (0) is a line this build never wrote.
    let reading = u8::try_from(fire.reading)
        .ok()
        .and_then(pharmakos_sim::rote::Reading::from_id)
        .ok_or_else(|| {
            Error::internal(said!(
                "a Sentry fired on a card whose reading {} this build does not name",
                fire.reading
            ))
        })?;
    let machine = fire.machine.ok_or_else(|| {
        Error::internal("a gun fired on a card and named a machine this build does not")
    })?;
    Ok((
        (
            seat.raw(),
            [at.x, at.y, at.z],
            machine.id(),
            card,
            reading.id(),
        ),
        fire.target_seat == i64::from(seat.raw()),
    ))
}

/// Whether `event`'s line and its note in the recap can be told: what a line held
/// in a save is held to, since the sim never writes one that cannot.
fn reads_when_told(event: &pharmakos_sim::events::Event) -> bool {
    use pharmakos_sim::events::{CardSkipped, EventKind, KillingShot};
    event.subject.is_some()
        && match event.kind {
            EventKind::FiredOnCard => card_fire(event).is_ok(),
            EventKind::MarkedAgainst => TamperTold::of(event).is_some() && event.at.is_some(),
            EventKind::ChallengePassed => event.at.is_some(),
            EventKind::KillingShot => KillingShot::of_value(event.value).is_some(),
            EventKind::CardSkipped => CardSkipped::of_value(event.value).is_some(),
            _ => true,
        }
}

/// The feed's name for a kind of the sim's.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a name the feed's rule refuses, which
/// would mean the two spellings of item 97's rule had drifted apart.
fn kind_of(kind: pharmakos_sim::events::EventKind) -> Result<Kind, Error> {
    Kind::new(kind.name()).map_err(|error| {
        Error::internal(said!(
            "the sim emitted `{}`, which this feed will not carry: {}",
            kind.name(),
            error.said()
        ))
    })
}

/// The standing beacon of `seat` at `at`, as its raw beacon id and its
/// ordinal (M5's `study4`): where a `challenge_passed` says its Stake stands.
/// `None` where none of the seat's standing beacons is there, as after the
/// Stake fell in the tick that told it.
fn stake_at(
    world: &pharmakos_sim::world::World,
    seat: SeatId,
    at: pharmakos_proto::gp::v1::Voxel,
) -> Option<(u32, u32)> {
    let beacons = world.beacons();
    (0..beacons.ids().len()).find_map(|row| {
        let here = beacons
            .positions()
            .get(row)
            .map(|position| crate::view::voxel_of(*position));
        (beacons.stands(row)
            && beacons.seats().get(row) == Some(&seat.raw())
            && here.as_ref() == Some(&at))
        .then(|| Some((*beacons.ids().get(row)?, *beacons.ordinals().get(row)?)))
        .flatten()
    })
}

/// Count one bench closed at `stake` on `line` onto its seat's row in
/// `rows`, or open the row ([`StudyNote::BenchLost`]): a House rebuilt and
/// lost again closes the same bench again, so a Push of churn is one row.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a count past its integer.
fn count_bench_closed(
    rows: &mut Vec<StudyNote>,
    seat: SeatId,
    stake: Option<u32>,
    line: pharmakos_sim::study::Line,
    loose: u64,
) -> Result<(), Error> {
    for row in rows.iter_mut() {
        if let StudyNote::BenchLost {
            seat: held,
            stake: at,
            line: on,
            times,
            loose: lost,
        } = row
            && *held == seat
            && *at == stake
            && *on == line
        {
            *times = times
                .checked_add(1)
                .ok_or_else(|| Error::internal("a bench closed more times than a count holds"))?;
            *lost = lost
                .checked_add(loose)
                .ok_or_else(|| Error::internal("more loose proof lost than a count holds"))?;
            return Ok(());
        }
    }
    rows.push(StudyNote::BenchLost {
        seat,
        stake,
        line,
        times: 1,
        loose,
    });
    Ok(())
}

/// Count one challenge passed at `stake` onto its seat's row in `rows`, or
/// open the row ([`StudyNote::Challenges`]).
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a count past a `u32`.
fn count_challenge(
    rows: &mut Vec<StudyNote>,
    seat: SeatId,
    stake: Option<u32>,
    kept: u32,
) -> Result<(), Error> {
    for row in rows.iter_mut() {
        if let StudyNote::Challenges {
            seat: held,
            stake: at,
            passed,
            kept: kept_count,
        } = row
            && *held == seat
            && *at == stake
        {
            *passed = passed
                .checked_add(1)
                .ok_or_else(|| Error::internal("more challenges passed than a count holds"))?;
            *kept_count = kept_count
                .checked_add(kept)
                .ok_or_else(|| Error::internal("more challenges kept than a count holds"))?;
            return Ok(());
        }
    }
    rows.push(StudyNote::Challenges {
        seat,
        stake,
        passed: 1,
        kept,
    });
    Ok(())
}

/// Every standing guarantor's name, its ordinal, by its raw asset id, into
/// `names` ([`Surface::guarantor_names`]).
fn name_guarantors(
    world: &pharmakos_sim::world::World,
    names: &mut std::collections::BTreeMap<u32, u32>,
) {
    let beacons = world.beacons();
    let rows = beacons
        .ids()
        .iter()
        .zip(beacons.ordinals())
        .zip(beacons.pressed());
    for (row, ((id, ordinal), record)) in rows.enumerate() {
        if pharmakos_sim::holdfast::is_guarantor(*record)
            && beacons.stands(row)
            && let Ok(asset) = pharmakos_sim::knowledge::AssetId::of_beacon(
                pharmakos_sim::tables::BeaconId::new(*id),
            )
        {
            names.insert(asset.raw(), *ordinal);
        }
    }
}

/// Every seat's own living beacons that are dark as the world stands, by
/// per-seat ordinal, with the kW their going dark sheds now (zero or less
/// where their load left them, or the supply that went dark with them came to
/// count again, after the tick's settle) and the seat's headroom: the seats in
/// ascending id and each seat's ordinals ascending, which is
/// `gp.api.v1.Shortfall.beacon_ids`' order. A seat with no dark beacon is
/// left out. A beacon that has died is not dark: it is gone, and the recap's
/// shortfall line is about the grid.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the grid's shed read refuses a seat
/// ([`pharmakos_sim::power::PowerError`]: its rules, its seat, or an
/// overflow), which is never told as a 0, and when a beacon row has no
/// dormancy, hit points, seat or ordinal: the beacon table's columns are one length by
/// construction, so a short column is the sim and this crate disagreeing,
/// and a beacon dropped from the recap over it would be a shortfall told
/// short.
fn dark_beacons(world: &pharmakos_sim::world::World) -> Result<Vec<DarkAtEnd>, Error> {
    let beacons = world.beacons();
    let column = |name: &str, row: usize| {
        Error::internal(said!(
            "the beacon table has no {} for row {}",
            pharmakos_proto::json::grammar::quoted(name),
            row
        ))
    };
    let mut found: Vec<(u8, u32)> = Vec::new();
    for row in 0..beacons.ids().len() {
        let dormant = *beacons
            .dormant()
            .get(row)
            .ok_or_else(|| column("dormancy", row))?;
        let alive = beacons
            .hit_points()
            .get(row)
            .ok_or_else(|| column("hit points", row))?
            .is_alive();
        if !(dormant && alive) {
            continue;
        }
        let seat = *beacons
            .seats()
            .get(row)
            .ok_or_else(|| column("seat", row))?;
        let ordinal = *beacons
            .ordinals()
            .get(row)
            .ok_or_else(|| column("ordinal", row))?;
        found.push((seat, ordinal));
    }
    found.sort_unstable();
    let mut grouped: Vec<(SeatId, Vec<u32>)> = Vec::new();
    for (seat, ordinal) in found {
        match grouped.last_mut() {
            Some((held, ordinals)) if held.raw() == seat => ordinals.push(ordinal),
            _ => grouped.push((SeatId::new(seat), vec![ordinal])),
        }
    }
    grouped
        .into_iter()
        .map(|(seat, ordinals)| {
            let refused = |refused: pharmakos_sim::power::PowerError| {
                Error::internal(said!(
                    "the grid's shed read refused seat {}: {}",
                    seat.raw(),
                    crate::error::engine(&refused)
                ))
            };
            let load = pharmakos_sim::power::dark_load(world, seat).map_err(refused)?;
            // A shed of nothing or less is the grid as the sim keeps it, not a
            // disagreement: the brownout sheds a beacon only while that
            // relieves the grid, but the load can leave a dark beacon in the
            // phases after the segment's last settle, before another settle
            // relights it (decisions-log item 335 (1)). The recap tells a
            // shortfall from the shed and the headroom together
            // (`surface::knowledge`'s `dark_lines`).
            Ok(DarkAtEnd {
                seat,
                ordinals,
                shed: load.shed().map_err(refused)?,
                headroom: Some(load.headroom),
            })
        })
        .collect()
}

/// Every enemy beacon the seat sighted, as a known beacon of its scope (the
/// register's S3-04; [`Surface::verifier_scope`] says what it carries). Run
/// after every sighting is in the scope, so a beacon both in sight and
/// remembered stands where the scope's freshest sighting of it puts it.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a handle the scope holds no sighting
/// of, or one already held as the seat's own beacon: neither is a view the
/// sighting table and the handle table can give.
fn push_enemy_beacons(
    sighted: &[(String, SeatId)],
    scope: &mut VerifierScope,
) -> Result<(), Error> {
    for (handle, owner) in sighted {
        let at = scope
            .beacon_sighting(handle)
            .map(|sighting| sighting.at)
            .ok_or_else(|| {
                Error::internal(said!(
                    "the verifier scope holds no sighting of `{}`, which was just pushed",
                    pharmakos_proto::json::grammar::quoted(handle)
                ))
            })?;
        if scope
            .beacon(handle)
            .is_some_and(|known| known.side == pharmakos_verifier::Ownership::Own)
        {
            return Err(Error::internal(said!(
                "`{}` names a sighted enemy beacon and one of the seat's own",
                pharmakos_proto::json::grammar::quoted(handle)
            )));
        }
        scope.push_beacon(pharmakos_verifier::KnownBeacon {
            beacon_id: handle.clone(),
            owner: *owner,
            side: pharmakos_verifier::Ownership::EnemyKnown,
            mandate: pharmakos_proto::gp::v1::beacon_filter::MandateKind::Unspecified,
            tags: Vec::new(),
            at,
            is_core: false,
        });
    }
    Ok(())
}

/// The verifier scope's licence half for the seat's own facts (S3's `lic`, a
/// named place; decisions-log item 157 (5)), each beacon's after
/// [`push_own_beacons`] has pushed it: every licence the sim's licence table
/// holds for the seat ([`pharmakos_verifier::Scope::grant_licence`]); each
/// living own beacon's sphere radius from the sim's one radius function, set
/// only where it is above the base row, so that unset means base
/// ([`pharmakos_verifier::Scope::set_sphere_radius`]); and each living own
/// beacon a Resonance Spire stands at, finished or going up, by the sim's own
/// one-Spire-per-beacon rule ([`pharmakos_verifier::Scope::set_spire`]); and,
/// from S4's slice 2, each living own beacon's holdfast, whether its pressed
/// record holds a hand vouch and whether the Ledger has entered it, by the
/// sim's own reads ([`pharmakos_verifier::Scope::set_holdfast`]), with whether
/// the match enters a Stake the moment it is driven; and, from S4's slice 3,
/// each of the seat's own cables between two of its living Stakes, in the
/// order the sim walks its run, whether it was whole when last reported and
/// the living Stakes whose Build list lays it
/// ([`pharmakos_verifier::Scope::set_cable`]); and, from M8's `voice2a`, which of its
/// Stakes are on the air and whether a Mast of its stands. Every one is a `report_hash`
/// input, the place on the roll and the cables through the snapshot's bytes.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the scope refuses a fact the sim
/// handed it: a beacon it was not told of, or a radius past a voxel length,
/// neither of which a world that loaded can hold.
fn push_own_licence_facts(
    world: &pharmakos_sim::world::World,
    held: &HeldLines,
    seat: SeatId,
    scope: &mut VerifierScope,
) -> Result<(), Error> {
    let refused = |error: pharmakos_verifier::ScopeError| scope_refused(&error);
    for licence in world.licences().held_by(seat) {
        scope.grant_licence(licence).map_err(refused)?;
    }
    let base = world.rules().sphere_radius_voxels();
    let beacons = world.beacons();
    for index in 0..beacons.ids().len() {
        if beacons.seats().get(index).copied() != Some(seat.raw())
            || !column_of(beacons.hit_points(), index, "hit points")?.is_alive()
        {
            continue;
        }
        let (Some(id), Some(ordinal)) = (
            beacons.ids().get(index).copied(),
            beacons.ordinals().get(index).copied(),
        ) else {
            return Err(Error::internal(said!(
                "the beacon table has no id or ordinal in row {}",
                index
            )));
        };
        let beacon = pharmakos_sim::tables::BeaconId::new(id);
        let name = pharmakos_sim::tables::own_beacon_name(ordinal);
        let radius = world.sphere_radius_voxels_of(beacon);
        if radius > base {
            let grown = u32::try_from(radius)
                .ok()
                .and_then(core::num::NonZeroU32::new)
                .ok_or_else(|| {
                    Error::internal(said!(
                        "the sim sized {}'s sphere at {} voxels, which is no radius",
                        pharmakos_proto::json::grammar::quoted(&name),
                        radius
                    ))
                })?;
            scope.set_sphere_radius(&name, grown).map_err(refused)?;
        }
        if world.spire_on(beacon) {
            scope.set_spire(&name).map_err(refused)?;
        }
        if world.on_the_air().page(index).is_some() {
            scope.set_on_the_air(&name).map_err(refused)?;
        }
        let unread = || {
            Error::internal(said!(
                "the sim holds no holdfast for {}, a living beacon of the seat's",
                pharmakos_proto::json::grammar::quoted(&name)
            ))
        };
        let pressed = world.pressed_grade(beacon).ok_or_else(unread)?;
        let facts = pharmakos_verifier::StakeHoldfast {
            vouched: pressed >= pharmakos_sim::holdfast::Grade::Vouched,
            entered: world.is_entered(beacon).ok_or_else(unread)?,
            roll: match (
                pressed == pharmakos_sim::holdfast::Grade::Commissioned,
                world.is_joined(beacon),
            ) {
                (false, _) => pharmakos_verifier::Roll::Off,
                (true, false) => pharmakos_verifier::Roll::SetApart,
                (true, true) => pharmakos_verifier::Roll::Joined,
            },
            warded: world.is_warded(beacon),
            doubt: if held.tells_doubt(world, beacon) {
                pharmakos_verifier::Doubt::InDoubt
            } else {
                pharmakos_verifier::Doubt::Clear
            },
        };
        scope.set_holdfast(&name, facts).map_err(refused)?;
    }
    scope.set_enters_at_once(world.match_state().first_round().enters_at_once());
    scope.set_has_a_mast(world.has_a_mast(seat));
    Ok(())
}

/// The voxel a machine on the column `at` would stand in, as the seat whose
/// `ground` it is believes it: one above the top it was last told of, or the
/// generated one where it was told nothing, and never the world's own
/// (decisions-log item 377). A word that waits its turn is read, as every look
/// the scope holds is once the seat was told it: the wait spreads the cost of
/// mending the seat's paths and keeps nothing from the player. `None` where the
/// seat believes the column holds no ground.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a column off the map, where no feature
/// lies.
fn believed_height(
    ground: &pharmakos_sim::ground::SeatGround<'_>,
    at: [i32; 2],
) -> Result<Option<i32>, Error> {
    let [x, y] = at;
    let known = ground
        .grid()
        .column(x, y)
        .and_then(|column| match ground.queued(column) {
            Some(waiting) => Some(waiting.what),
            None => ground.column(column),
        })
        .ok_or_else(|| Error::internal(said!("the feature at ({}, {}) lies off the map", x, y)))?;
    Ok((known.top >= 0).then(|| i32::from(known.top).saturating_add(1)))
}

/// The verifier scope's refusal of a fact the sim handed it, which a world
/// that loaded cannot hold.
fn scope_refused(error: &pharmakos_verifier::ScopeError) -> Error {
    Error::internal(said!(
        "the verifier scope refused a fact the sim handed it: {}",
        pharmakos_proto::json::grammar::Said::engine_error(error)
    ))
}

/// Each of `seat`'s living own Stakes' handle, by its id, for its cables.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the beacon table lacks a column for
/// one of the seat's rows.
fn own_stake_names(
    world: &pharmakos_sim::world::World,
    seat: SeatId,
) -> Result<std::collections::BTreeMap<pharmakos_sim::tables::BeaconId, String>, Error> {
    let beacons = world.beacons();
    let mut names = std::collections::BTreeMap::new();
    for index in 0..beacons.ids().len() {
        if beacons.seats().get(index).copied() != Some(seat.raw())
            || !column_of(beacons.hit_points(), index, "hit points")?.is_alive()
        {
            continue;
        }
        let (Some(id), Some(ordinal)) = (
            beacons.ids().get(index).copied(),
            beacons.ordinals().get(index).copied(),
        ) else {
            return Err(Error::internal(said!(
                "the beacon table has no id or ordinal in row {}",
                index
            )));
        };
        names.insert(
            pharmakos_sim::tables::BeaconId::new(id),
            pharmakos_sim::tables::own_beacon_name(ordinal),
        );
    }
    Ok(names)
}

/// The verifier scope's cables (S4's slice 3; decisions-log item 268 (1)),
/// after its own beacons: each of the seat's own cables between two of its
/// living Stakes (`names`, [`own_stake_names`]), its run's ends in the order
/// the sim walks it, whether it was whole when last reported (what a seal's
/// price reads; decisions-log item 291) and the living Stakes whose Build
/// list lays it ([`pharmakos_verifier::Scope::set_cable`]).
///
/// # Errors
///
/// As [`pharmakos_verifier::Scope::set_cable`], for a Stake the scope was
/// not told of, which a world that loaded cannot hold.
fn push_own_cables(
    world: &pharmakos_sim::world::World,
    seat: SeatId,
    names: &std::collections::BTreeMap<pharmakos_sim::tables::BeaconId, String>,
    scope: &mut VerifierScope,
) -> Result<(), pharmakos_verifier::ScopeError> {
    // A cable one of whose ends is gone joins nothing and is
    // laid by nobody (the sim forgets its targets), so it is not the view's.
    let targets = world.targets();
    for cable in world.cables().rows() {
        let (true, Some(from), Some(to)) = (
            cable.seat == seat.raw(),
            names.get(&cable.ends[0]),
            names.get(&cable.ends[1]),
        ) else {
            continue;
        };
        let build = pharmakos_sim::tables::TargetKind::Build.id();
        let laid_by = targets
            .beacons()
            .iter()
            .zip(targets.kinds())
            .zip(targets.cable_ends())
            .filter(|((_, kind), ends)| {
                **kind == build
                    && **ends != pharmakos_sim::tables::NO_CABLE
                    && pharmakos_sim::cable::ends_of(ends[0], ends[1]) == cable.ends
            })
            .filter_map(|((holder, _), _)| names.get(holder).cloned())
            .collect();
        scope.set_cable(pharmakos_verifier::KnownCable {
            from: from.clone(),
            to: to.clone(),
            whole: cable.reported_whole,
            laid_by,
        })?;
    }
    Ok(())
}

/// The verifier scope's guarantors (M4's `sur2`; decisions-log item 317):
/// each of the seat's living Stakes that is a ward at the frozen tick, with
/// the guarantors whose holdings cover it, the sim's own list
/// ([`pharmakos_sim::world::World::guarantors_of`]), by the seat's own names
/// (`names`, [`own_stake_names`]).
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a guarantor that is not one of the
/// seat's living Stakes, which the sim never names, and as
/// [`pharmakos_verifier::Scope::set_guarantors`] for a ward the scope was
/// not told of.
fn push_own_guarantors(
    world: &pharmakos_sim::world::World,
    names: &std::collections::BTreeMap<pharmakos_sim::tables::BeaconId, String>,
    scope: &mut VerifierScope,
) -> Result<(), Error> {
    for (beacon, ward) in names {
        let mut guarantors = Vec::new();
        for guarantor in world.guarantors_of(*beacon) {
            let name = names.get(&guarantor).ok_or_else(|| {
                Error::internal(said!(
                    "the sim names a guarantor of {} that is no living Stake of its seat",
                    pharmakos_proto::json::grammar::quoted(ward)
                ))
            })?;
            guarantors.push(name.clone());
        }
        scope
            .set_guarantors(ward, guarantors)
            .map_err(|error| scope_refused(&error))?;
    }
    Ok(())
}

/// The seat's own beacons in its verifier scope, by ordinal, then every name
/// it placed whose beacon is gone ([`Surface::verifier_scope`] says why).
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the beacon table lacks a column for
/// one of the seat's rows, or the seat table its placement counter; and as
/// [`pharmakos_verifier::Scope::set_gone`], which finds the name just pushed.
fn push_own_beacons(
    world: &pharmakos_sim::world::World,
    seat: SeatId,
    row: usize,
    scope: &mut VerifierScope,
) -> Result<(), Error> {
    let seats = world.seats();
    let beacons = world.beacons();
    let column = |name: &str, index: usize| {
        Error::internal(said!(
            "the beacon table has no {} in row {}",
            pharmakos_proto::json::grammar::quoted(name),
            index
        ))
    };
    // A freed row is nobody's (S2's plan, E1), so the seat filter leaves it
    // out with no test of its own. By per-seat ordinal, which is what the
    // seat's `b_NN` names: `b_00`, its core, first (decisions-log item
    // 127 (13)).
    let mut own: Vec<(u32, usize)> = Vec::new();
    for index in 0..beacons.ids().len() {
        if beacons.seats().get(index).copied() != Some(seat.raw()) {
            continue;
        }
        let ordinal = beacons
            .ordinals()
            .get(index)
            .copied()
            .ok_or_else(|| column("ordinal", index))?;
        own.push((ordinal, index));
    }
    own.sort_unstable();
    let core = crate::surface::knowledge::core_beacon_of(world, seat);
    let mut told: Vec<(u32, usize)> = Vec::new();
    // A beacon dead but not yet settled is told as a gone one is, at the site
    // below: its place no longer holds it (decisions-log item 246, `E0422`).
    let mut dead: Vec<u32> = Vec::new();
    for (ordinal, index) in own {
        if column_of(beacons.hit_points(), index, "hit points")?.is_alive() {
            told.push((ordinal, index));
        } else {
            dead.push(ordinal);
            continue;
        }
        let id = beacons
            .ids()
            .get(index)
            .copied()
            .ok_or_else(|| column("id", index))?;
        let mandate = beacons
            .mandates()
            .get(index)
            .copied()
            .ok_or_else(|| column("mandate", index))?;
        let at = beacons
            .positions()
            .get(index)
            .copied()
            .ok_or_else(|| column("position", index))?;
        scope.push_beacon(pharmakos_verifier::KnownBeacon {
            beacon_id: pharmakos_sim::tables::own_beacon_name(ordinal),
            owner: seat,
            side: pharmakos_verifier::Ownership::Own,
            mandate: crate::view::mandate_of(crate::view::mandate_from_id(mandate)?),
            // No tag column exists in the sim, and inventing one here would
            // be a proto change wearing a disguise (AGENTS.md section 5).
            tags: Vec::new(),
            at: crate::view::voxel_of(at),
            is_core: core == Some(id),
        });
    }
    // **A gone `b_NN` stays a name the seat placed** (S2's plan, E1): its
    // row is freed once its death settles and may hold another asset, but
    // the placement counter keeps the ordinal from being handed out again,
    // so a playbook naming it qualifies as it did when the dead row stayed,
    // and the step fails at run time. The verifier is told the name with
    // no writ and the site below: the gone beacon's own place is not kept
    // anywhere, and that site's sphere is in the scope already, so no
    // sphere test answers differently for it.
    let placed = seats.placed().get(row).copied().ok_or_else(|| {
        Error::internal(said!(
            "seat {} has no placement counter beside its seat row",
            seat.raw()
        ))
    })?;
    // The site is the seat's lowest-ordinal living beacon's -- its core while
    // the core stands -- whose sphere the scope holds already. A seat with no
    // living beacon is out of the match (spec section 3), so no name it placed
    // reaches anything: its scope tells none of them, and a playbook naming one
    // is refused as naming nothing, which is the truth about that seat. Before
    // S2's `wgw` a missing core put every gone name at the origin, a sphere no
    // beacon of the seat's stood in.
    let Some(&(_, anchor)) = told.first() else {
        return Ok(());
    };
    let at = column_of(beacons.positions(), anchor, "position")?;
    for ordinal in 0..placed {
        if beacons.ordinal(seat, ordinal, placed) != pharmakos_sim::tables::Ordinal::Gone
            && !dead.contains(&ordinal)
        {
            continue;
        }
        let name = pharmakos_sim::tables::own_beacon_name(ordinal);
        scope.push_beacon(pharmakos_verifier::KnownBeacon {
            beacon_id: name.clone(),
            owner: seat,
            side: pharmakos_verifier::Ownership::Own,
            mandate: crate::view::mandate_of(pharmakos_sim::seams::MandateKind::None),
            tags: Vec::new(),
            at: crate::view::voxel_of(at),
            is_core: false,
        });
        // M7's `sense2a`: marked, so the Ledger never takes it for the Stake
        // that speaks for the seat (`W0721`).
        scope
            .set_gone(&name)
            .map_err(|error| scope_refused(&error))?;
    }
    Ok(())
}

/// One column's entry for a beacon row, or the typed refusal naming it.
fn column_of<T: Copy>(column: &[T], index: usize, name: &str) -> Result<T, Error> {
    column.get(index).copied().ok_or_else(|| {
        Error::internal(said!(
            "the beacon table has no {} in row {}",
            pharmakos_proto::json::grammar::quoted(name),
            index
        ))
    })
}

/// Every seat's tally in `world`, ascending by seat ([`RecapFacts::tallies`]).
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a seat the seat table lists and holds
/// no tally for: the table's columns are one length by construction.
fn tallies_of(
    world: &pharmakos_sim::world::World,
) -> Result<Vec<(SeatId, pharmakos_sim::tables::Tally)>, Error> {
    let mut seats: Vec<SeatId> = world
        .seats()
        .seats()
        .iter()
        .copied()
        .map(SeatId::new)
        .collect();
    seats.sort_unstable_by_key(|seat| seat.raw());
    seats
        .into_iter()
        .map(|seat| {
            let tally = world.tally(seat).ok_or_else(|| {
                Error::internal(said!(
                    "the seat table holds no tally for seat {}",
                    seat.raw()
                ))
            })?;
            Ok((seat, tally))
        })
        .collect()
}

/// A refusal's words for what a report lists: its rows, and each entry of the
/// report's own `left_out` field (S3's `vcap` and `leftout`), worded from the
/// field (`crate::strings::left_out_entry`) and never from a sentence.
fn listed_words(report: &VerifyReport) -> pharmakos_proto::json::grammar::Said {
    let rows = report.diagnostics.len();
    let listed = if rows == 1 {
        "diagnostic"
    } else {
        "diagnostics"
    };
    let mut gaps = report.left_out.iter().map(|gap| {
        let listed_any = report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == gap.code);
        crate::strings::left_out_entry(&gap.code, gap.count, gap.max, listed_any)
    });
    match gaps.next() {
        None => said!("{} {}", rows, listed),
        Some(first) => {
            let rest = gaps.fold(first, |words, next| said!("{}; {}", &words, &next));
            said!("{} {} listed, and {}", rows, listed, &rest)
        }
    }
}

/// How many diagnostics a report lists, as `Continuity.diagnostics`, a
/// `uint32`.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a report with more diagnostics than a
/// `u32` counts, which the verifier's own caps keep far below; never clamped.
fn diagnostic_count(report: &VerifyReport) -> Result<u32, Error> {
    u32::try_from(report.diagnostics.len()).map_err(|_| {
        Error::internal(said!(
            "a report carries {} diagnostics, past a uint32",
            report.diagnostics.len()
        ))
    })
}

/// Every seat's held value as the world stands, by seat index, `None` for a
/// seat out of the match ([`RecapFacts::held`]): the sim's own
/// [`pharmakos_sim::world::World::held_value`], over the seats its seat table
/// counts alive, as `crates/sim/tests/settlement.rs` builds the ladder.
pub(crate) fn held_values(world: &pharmakos_sim::world::World) -> Vec<(SeatId, Option<Money>)> {
    let seats = world.seats();
    seats
        .seats()
        .iter()
        .enumerate()
        .map(|(index, raw)| {
            let seat = SeatId::new(*raw);
            (seat, seats.is_alive(index).then(|| world.held_value(seat)))
        })
        .collect()
}

/// What the audit log records for a call, resolved against the schema.
///
/// **The method string a client sent never reaches the log.** The log is
/// tab-separated and one record to a line, so a method name holding a tab or a
/// newline would be a forged record -- a seat writing a line that says another
/// seat submitted a plan -- and a very long one would be a way to fill the
/// private match cache from a single authenticated call. Neither is a formatting
/// problem; both are the log failing at the one thing it is for. So an unknown
/// method is logged as an unknown method, which is what the reader needs to
/// know, and the name it asked for is in the refusal the caller gets back.
pub(crate) fn call_action(method: &str) -> String {
    scopes::method_from_wire(method).map_or_else(
        || String::from("call <unknown>"),
        |resolved| format!("call {}", scopes::method_wire_name(resolved)),
    )
}

/// True for a scope whose methods are planning methods.
///
/// Derived from the scope rather than from a list of method names, so a method
/// added at T13 is phase-gated by the annotation it already carries.
const fn planning(scope: Scope) -> bool {
    matches!(scope, Scope::Plan | Scope::PlanSubmit)
}

/// One tick of the Push, open between its phases ([`Surface::phased_step`]).
///
/// A type-state holding the surface's mutable borrow for the tick's length,
/// so nothing holding it can save, file or step a whole tick. Each call reaches
/// the host's own [`Host::phased_tick`], which resumes the open tick.
#[derive(Debug)]
pub struct SurfaceTick<'a> {
    surface: &'a mut Surface,
}

impl SurfaceTick<'_> {
    /// Run the next phase and say which it was, or `None` when only the hash
    /// is left.
    ///
    /// # Errors
    ///
    /// As [`Surface::host`], and [`crate::error::Code::Internal`] when the sim
    /// refuses the phase.
    pub fn run_next_phase(&mut self) -> Result<Option<pharmakos_sim::world::Phase>, Error> {
        let Some(mut tick) = self.surface.host_mut()?.phased_tick()? else {
            return Err(Error::internal("no tick is open to run a phase of"));
        };
        tick.run_next_phase().map_err(|refused| {
            Error::internal(said!(
                "the phase would not run: {}",
                crate::error::engine(&refused)
            ))
        })
    }

    /// Run whatever phases are left and close the tick, with the bookkeeping
    /// [`Surface::step`] does: the report it would have given.
    ///
    /// # Errors
    ///
    /// As [`SurfaceTick::run_next_phase`].
    pub fn finish(self) -> Result<Option<TickReport>, Error> {
        let report = {
            let Some(tick) = self.surface.host_mut()?.phased_tick()? else {
                return Err(Error::internal("no tick is open to finish"));
            };
            tick.finish().map_err(|refused| {
                Error::internal(said!(
                    "the tick would not end: {}",
                    crate::error::engine(&refused)
                ))
            })?
        };
        self.surface.after_tick(Some(report))
    }
}

/// The match's view feed, and the test switch's while there is one: what the
/// world did reaches both.
fn each_feed<'a>(
    views: &'a mut ViewFeed,
    unreported: &'a mut Option<UnreportedView>,
) -> impl Iterator<Item = &'a mut ViewFeed> {
    std::iter::once(views).chain(unreported.as_mut().and_then(UnreportedView::feed_mut))
}

/// Whether `event`, told to `audience`, is about a unit, a structure or a Stake
/// of a seat's own that is out of touch, or fell so in the tick just run
/// ([`crate::own::LastTold::asset_out`]; M7's `sense2-push`;
/// `docs/design/sensing.md`, sections 3.2 and 7): no news its seat has had, so
/// it is told to who saw it, its seat among them, as any other
/// line of the world is. Never one about a thing in touch, one that names no
/// thing (a shell landed, a charge went off, a crater refilled), one of a Lull,
/// where a seat knows all its own, or a seat's private line, which waits for its
/// machine ([`crate::held`]).
fn about_one_out_of_touch(
    host: &Host,
    fog: &FogPolicy,
    last_told: &crate::own::LastTold,
    event: &pharmakos_sim::events::Event,
    audience: &Audience,
) -> bool {
    let Audience::World {
        owner: Some(owner), ..
    } = audience
    else {
        return false;
    };
    crate::own::told_by_report(Viewer::Seat(*owner), host.runner().phase(), fog)
        && event
            .subject
            .is_some_and(|subject| last_told.asset_out(host.world(), subject))
}

/// Who of `seats` witnessed `event`, told to `audience`, by `sight`, and
/// whether it is about a thing of its owner's that is out of touch
/// ([`about_one_out_of_touch`]): its owner is then among the witnesses where it
/// saw it, since owning the thing tells it nothing.
///
/// # Errors
///
/// As [`Witnesses::of`].
fn stamp_of(
    host: &Host,
    fog: &FogPolicy,
    last_told: &crate::own::LastTold,
    sight: WorldSight<'_>,
    seats: impl IntoIterator<Item = SeatId>,
    (event, audience): (&pharmakos_sim::events::Event, &Audience),
) -> Result<(Witnesses, bool), Error> {
    let seen = Witnesses::of(&sight, seats, audience)?;
    if !about_one_out_of_touch(host, fog, last_told, event, audience) {
        return Ok((seen, false));
    }
    match audience {
        Audience::World {
            owner: Some(owner),
            at,
            top,
        } if sight.sees(*owner, at, *top) => Ok((seen.with(*owner)?, true)),
        _ => Ok((seen, true)),
    }
}

/// Where a private line's event happened, as its seat may be told it
/// (decisions-log item 279; [`Event::place`]): the sim's place, where the seat
/// sees it by `sight`, which holds only the sensors that tell their seat what
/// they see, as the event reaches the bus or `fog` has lifted its fog, and
/// nothing otherwise, and nothing for a line that is not private. The sim
/// places some private events where fog may hide them from the seat -- the
/// victim of a shot whose splash killed out of sight (`killing_shot`), an
/// asset a seat once damaged destroyed far away (`kill_credited`), a breach
/// found in an enemy wall the carrier never reached (`charge_lost`), a height
/// read from fogged ground -- and the seat is told those lines without the
/// place, as it is told a world line only where it saw the place.
fn private_place<V: crate::fog::Vision>(
    audience: &Audience,
    at: Option<pharmakos_sim::knowledge::Position>,
    fog: &FogPolicy,
    sight: &V,
) -> Option<pharmakos_proto::gp::v1::Voxel> {
    let (Audience::Private(seat), Some(at)) = (audience, at) else {
        return None;
    };
    let at = crate::view::voxel_of_position(at);
    (fog.unfogged(*seat) || sight.sees(*seat, &at, Height::PLACE)).then_some(at)
}

/// Where a find's line happened, when the line is itself the word of it (M7's
/// `sense2-told`; decisions-log item 357 (3)): a Survey scout's find or
/// refresh, `enemy_beacon_found` or `sighting_refreshed`, reaches the bus on
/// the tick the seat is told the look, on foot from the field as often as not,
/// where nothing that tells the seat sees the place any more. The place is
/// told where the seat's own picture holds that look: of the line's subject, at
/// the line's place, told on the line's tick. It is then a place the seat's
/// knowledge already lists, and the line adds nothing to it. News told is the
/// word of its place itself (M7's `sense1b3`): where a hand was at work, a cable
/// is cut or a thing of the seat's own fell. `None` for every other kind, whose
/// line may be about a place the seat was never told.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a slot of the sighting table whose
/// place or told tick its columns do not hold.
fn told_place(
    world: &pharmakos_sim::world::World,
    event: &pharmakos_sim::events::Event,
) -> Result<Option<pharmakos_proto::gp::v1::Voxel>, Error> {
    use pharmakos_sim::events::EventKind;
    if matches!(
        event.kind,
        EventKind::HandReported | EventKind::CutFound | EventKind::LossReported
    ) {
        return Ok(event.at.map(crate::view::voxel_of_position));
    }
    if !matches!(
        event.kind,
        EventKind::EnemyBeaconFound | EventKind::SightingRefreshed
    ) {
        return Ok(None);
    }
    let (Some(seat), Some(subject), Some(at)) = (event.seat, event.subject, event.at) else {
        return Ok(None);
    };
    let at = crate::view::voxel_of_position(at);
    // The one row of the seat's picture that holds the subject, looked up by
    // its key rather than by listing every row of the seat's.
    let table = world.sightings();
    let Some(slot) = table.slot_of(seat, subject.raw()) else {
        return Ok(None);
    };
    let short = |name: &str| {
        Error::internal(said!(
            "the sighting table has a slot {} and no {} in it",
            slot,
            pharmakos_proto::json::grammar::quoted(name)
        ))
    };
    let place = table
        .places()
        .get(slot)
        .copied()
        .ok_or_else(|| short("place"))?;
    let told = table
        .told()
        .get(slot)
        .copied()
        .ok_or_else(|| short("told tick"))?;
    Ok((crate::view::voxel_of(place) == at && told == event.tick.raw()).then_some(at))
}

/// A feed line's words for `event` as its audience may be told them
/// ([`Surface::absorb_events`]), or `None` for a Survey refresh another line of
/// its tick already stands for (item 155 (3) 6's flood): the first refresh of a
/// seat's tick carries the count and the oldest age. A killing shot is said as
/// its firer saw it (`shot_sight`, item 258), and a cable's cut as its seat saw
/// it (`place_seen`, item 288). One told later than what it tells was seen says
/// both `times` ([`report_times`]).
fn line_text(
    event: &pharmakos_sim::events::Event,
    refreshed: &[Refreshes],
    refresh_said: &mut Vec<SeatId>,
    shot_sight: crate::strings::ShotSight,
    place_seen: bool,
    times: Option<crate::strings::ReportTimes>,
) -> Option<String> {
    use pharmakos_sim::events::EventKind;
    let line = match (event.kind, event.seat) {
        (EventKind::SightingRefreshed, Some(seat)) => {
            if refresh_said.contains(&seat) {
                return None;
            }
            refresh_said.push(seat);
            match refreshed.iter().find(|held| held.seat == seat) {
                Some(held) if held.count > 1 => crate::strings::sightings_refreshed(
                    seat,
                    held.count,
                    held.oldest_ms,
                    held.by_scouts,
                ),
                _ => crate::strings::event_text(event),
            }
        }
        (EventKind::KillingShot, _) => crate::strings::killing_shot_line(event, shot_sight),
        (EventKind::CableCut, _) => {
            crate::strings::cable_cut_line(event, crate::strings::CutSight::of_seen(place_seen))
        }
        _ => crate::strings::event_text(event),
    };
    Some(match times {
        Some(times) if event.kind == EventKind::GunfireHeard => {
            crate::strings::with_times_heard(&line, times)
        }
        Some(times) => crate::strings::with_times(&line, times),
        None => line,
    })
}

/// How long the sim says what `event` tells was carried before it was told, in
/// game milliseconds: 0 for a kind that says no such time.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a value no such line writes.
fn carried_ms(event: &pharmakos_sim::events::Event) -> Result<u32, Error> {
    use pharmakos_sim::events::{EventKind, NewsLine, SightingLine};
    let carried = match event.kind {
        EventKind::EnemyBeaconFound | EventKind::SightingRefreshed => {
            SightingLine::of_value(event.value).map(|line| line.carried_ms)
        }
        EventKind::HandReported
        | EventKind::CutFound
        | EventKind::LossReported
        | EventKind::ReportTaken => NewsLine::of_value(event.value).map(|line| line.carried_ms),
        EventKind::MarkedAgainst => pharmakos_sim::tamper::Mark::carried_ms(event.value),
        _ => return Ok(0),
    };
    carried.ok_or_else(|| {
        Error::internal(said!(
            "the sim told `{}` with the value {}, which this build does not read",
            pharmakos_proto::json::grammar::quoted(event.kind.name()),
            event.value
        ))
    })
}

/// Both times of the report `event`'s line tells, on the segment's clock, where
/// its seat was told at `at_ms`, later than what it tells was seen
/// (`docs/design/sensing.md`, section 7): a find or a refresh a Survey scout
/// carried home, or one of a cut-off group's that the seat's commander told as
/// the Push closed ([`pharmakos_sim::events::SightingLine`]); news told, and a
/// mark made of a hand another machine saw (M7's `sense1b3`); and a report by radio (M8's
/// `voice2a`). A seat's
/// refreshes of one tick are one line, whose seen time is the first of theirs.
/// `None` where the two are one time, and for every other kind.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a value no such line writes, or a time
/// past an `i32` of milliseconds, which no match reaches.
fn report_times(
    event: &pharmakos_sim::events::Event,
    refreshed: &[Refreshes],
    at_ms: Ms,
) -> Result<Option<crate::strings::ReportTimes>, Error> {
    use pharmakos_sim::events::EventKind;
    let own = carried_ms(event)?;
    let group = refreshed
        .iter()
        .find(|held| event.kind == EventKind::SightingRefreshed && Some(held.seat) == event.seat);
    let (carried, several) = match group {
        Some(held) => (held.longest_carried_ms, held.count > 1),
        None => (own, false),
    };
    if carried == 0 {
        return Ok(None);
    }
    let seen = i32::try_from(carried)
        .ok()
        .and_then(|carried| at_ms.raw().checked_sub(carried))
        .map(Ms::new)
        .ok_or_else(|| Error::internal("a line is told too long after it was seen"))?;
    Ok(Some(crate::strings::ReportTimes {
        told: at_ms,
        seen,
        several,
    }))
}

/// One seat's Survey refreshes in one drained batch ([`refreshes_by_seat`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Refreshes {
    /// Whose they are.
    seat: SeatId,
    /// How many there were.
    count: usize,
    /// The oldest memory one replaced, in game milliseconds.
    oldest_ms: i64,
    /// The longest one was carried before its seat was told, in game
    /// milliseconds: the first of them seen, since all are told at once.
    longest_carried_ms: u32,
    /// Whether a Survey scout brought every one of them.
    by_scouts: bool,
}

/// What a killing shot's firer saw (decisions-log item 258), by the same test
/// as a private line's place ([`private_place`]): its seat saw where the victim
/// fell, or its fog is lifted. Any other event is `Unseen`, which no line but a
/// killing shot's reads.
fn shot_sight<V: crate::fog::Vision>(
    event: &pharmakos_sim::events::Event,
    fog: &FogPolicy,
    sight: &V,
) -> crate::strings::ShotSight {
    let seen = event.kind == pharmakos_sim::events::EventKind::KillingShot
        && event
            .seat
            .zip(event.at.map(crate::view::voxel_of_position))
            .is_some_and(|(seat, at)| fog.unfogged(seat) || sight.sees(seat, &at, Height::PLACE));
    if seen {
        crate::strings::ShotSight::Seen
    } else {
        crate::strings::ShotSight::Unseen
    }
}

/// Each seat's Survey refreshes in one drained batch, in the order each seat
/// first refreshed: what the one line that stands for them says
/// ([`Surface::absorb_events`]).
fn refreshes_by_seat(events: &[pharmakos_sim::events::Event]) -> Vec<Refreshes> {
    let refreshes = || {
        events
            .iter()
            .filter(|event| event.kind == pharmakos_sim::events::EventKind::SightingRefreshed)
    };
    let mut seats: Vec<SeatId> = Vec::new();
    for seat in refreshes().filter_map(|event| event.seat) {
        if !seats.contains(&seat) {
            seats.push(seat);
        }
    }
    seats
        .into_iter()
        .filter_map(|seat| {
            let lines = || {
                refreshes()
                    .filter(move |event| event.seat == Some(seat))
                    .filter_map(|event| pharmakos_sim::events::SightingLine::of_value(event.value))
            };
            Some(Refreshes {
                seat,
                count: lines().count(),
                oldest_ms: lines().map(|line| i64::from(line.replaced_ms)).max()?,
                longest_carried_ms: lines().map(|line| line.carried_ms).max()?,
                by_scouts: refreshes()
                    .filter(|event| event.seat == Some(seat))
                    .all(|event| event.knower.is_some()),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Draft, Event, Surface};
    use crate::detail::Detail;

    use crate::error::Code;
    use crate::fog::{Blind, FogPolicy};
    use crate::rpc;
    use crate::scopes::{Scope, ScopeSet};
    use crate::time::MatchTime;
    use crate::token::{Subject, Token};
    use pharmakos_proto::gp::api::v1::status::Phase;
    use pharmakos_proto::json::Json;
    use pharmakos_sim::math::quantity::{Ms, Tick};
    use pharmakos_sim::rules::RulesTable;
    use pharmakos_sim::tables::SeatId;
    use std::path::Path;

    /// S3's `gwu`, fix pass 1 (the review's surviving mutant): the footer's
    /// pair as a pure function. A Lull untimed by rule is untimed **even with a
    /// countdown reported**, so the implication holds by the rule itself and not
    /// by the refusals that keep a countdown off a Probation Lull.
    #[test]
    fn untimed_by_rule_implies_untimed_without_the_refusals_help() {
        use super::untimed_pair;
        use pharmakos_sim::runner::MatchPhase;
        let some = Some(Ms::new(5_000));
        let zero = Some(Ms::ZERO);
        assert_eq!(untimed_pair(MatchPhase::Lull, true, some), (true, true));
        assert_eq!(untimed_pair(MatchPhase::Lull, true, zero), (true, true));
        assert_eq!(untimed_pair(MatchPhase::Lull, true, None), (true, true));
        assert_eq!(untimed_pair(MatchPhase::Lull, false, None), (true, false));
        assert_eq!(untimed_pair(MatchPhase::Lull, false, some), (false, false));
        for untimed_lulls in [false, true] {
            assert_eq!(
                untimed_pair(MatchPhase::Push, untimed_lulls, some),
                (false, false)
            );
            for phase in [MatchPhase::Recap, MatchPhase::Ended] {
                assert_eq!(untimed_pair(phase, untimed_lulls, some), (true, false));
            }
        }
    }

    fn rules() -> RulesTable {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("rules")
            .join("rules.v1.json");
        RulesTable::load(&path).expect("the shipped rules table")
    }

    /// Decisions-log item 333's stop, from the segment's end to the recap: a
    /// segment can end on a dark beacon that sheds nothing (the arena's own
    /// figure) or less, its load gone in the phases after the last settle. The
    /// record takes it as the grid stands instead of refusing the step, and
    /// the recap tells it. The next settle relights such a beacon (item 335
    /// (1)) unless a gun there arms itself (item 338 (1)), so this test sets
    /// it.
    #[test]
    fn a_dark_beacon_that_sheds_nothing_or_less_is_recorded_and_told() {
        use pharmakos_sim::events::{Event as SimEvent, EventKind};
        use pharmakos_sim::runner::Runner;
        use pharmakos_sim::snapshot::Snapshot;
        use pharmakos_sim::tables::BeaconId;

        let seat = SeatId::new(0);
        // The opening Lull of a match whose core's surplus is `less` kW under
        // the committed table's, resumed from a save that holds the core dark.
        let hosted_dark = |less: u32| {
            let mut message = rules().message().clone();
            let power = message.power.as_mut().expect("the power block");
            power.core_surplus_kw = power.core_surplus_kw.strict_sub(less);
            let config = pharmakos_sim::world::WorldConfig {
                rules: RulesTable::from_message(&message).expect("the edited table loads"),
                ..short_config()
            };
            let mut runner =
                Runner::new(pharmakos_sim::world::World::new(&config).expect("a world"))
                    .expect("a runner");
            let core = runner
                .world()
                .beacons()
                .ids()
                .first()
                .copied()
                .expect("a core beacon");
            runner.world_mut().set_dormant(BeaconId::new(core), true);
            let saved = Snapshot::capture(runner.world())
                .expect("between ticks")
                .to_bytes()
                .expect("it encodes");
            let mut host = crate::host::Host::open(&config, None).expect("a match");
            host.resume(&saved).expect("it resumes");
            let mut surface = Surface::new(
                "m-0001",
                config.match_seed,
                config.rules.clone(),
                FogPolicy::fogged(),
                &[SeatId::new(0), SeatId::new(1)],
            )
            .expect("a match id");
            surface.attach(host).expect("attached");
            surface.open_lull().expect("the opening Lull");
            surface
        };
        let shed_of = |surface: &Surface| {
            pharmakos_sim::power::dark_load(surface.host().expect("hosted").world(), seat)
                .and_then(pharmakos_sim::power::DarkLoad::shed)
                .expect("the grid's read")
                .raw()
        };
        // What the committed core's surplus has over its starting load: with
        // that much less surplus the dark core sheds exactly nothing.
        let over = shed_of(&hosted_dark(0)).strict_neg();
        let less = u32::try_from(over).expect("the surplus outruns the load");
        assert!(less > 0, "the surplus outruns the load");

        for (less, shed) in [(0, over.strict_neg()), (less, 0)] {
            let mut surface = hosted_dark(less);
            assert_eq!(shed_of(&surface), shed);
            surface
                .note_for_the_recap(
                    &SimEvent {
                        seq: 0,
                        tick: Tick::new(20),
                        kind: EventKind::SegmentEnded,
                        seat: None,
                        subject: None,
                        at: None,
                        value: 20,
                        told_at: None,
                        knower: None,
                    },
                    crate::surface::Told::AsItHappened,
                )
                .expect("the segment's end is recorded");
            let recap = surface.recap.as_ref().expect("a record");
            let [row] = recap.dark.as_slice() else {
                panic!("one seat has a dark beacon: {:?}", recap.dark);
            };
            assert_eq!((row.ordinals.len(), row.shed.raw()), (1, shed));
            let token = seat_token(&mut surface, 0);
            let told = result(&surface.call(Some(&token), &request("get_recap", "{}"), &Blind));
            assert!(told.get("shortfall").is_none(), "{told:?}");
            let Some(Json::String(prose)) = told.get("prose") else {
                panic!("a recap has prose: {told:?}");
            };
            assert!(
                prose.contains(
                    "When the segment ended, b_00 was dark, though supply would cover draw with \
                     it lit: during a Push a dark beacon relights at once if lighting it, with \
                     its guns armed, costs the grid nothing, and otherwise waits until the grid, \
                     with it lit and its guns armed, has at least 2 kW spare. Raising its priority can relight it sooner, \
                     where beacons that then rank below it can go dark instead."
                ),
                "a shed of {shed} kW: {prose}"
            );
        }
    }

    /// A two-seat settlement record: both seats in the match, held at
    /// `held` after the Ledger paid `settled`, with `dropped` events lost.
    fn settlement(settled: &[(u8, i64)], dropped: u64) -> super::RecapFacts {
        use pharmakos_sim::math::quantity::Money;
        super::RecapFacts {
            round: 1,
            ticks: 20,
            settled: settled
                .iter()
                .map(|(seat, credit)| (SeatId::new(*seat), *credit))
                .collect(),
            dark: Vec::new(),
            held: vec![
                (SeatId::new(0), Some(Money::new(400))),
                (SeatId::new(1), Some(Money::new(410))),
            ],
            failures: Vec::new(),
            dropped,
            tallies: Vec::new(),
            sentry_fire: Some(Vec::new()),
            blast_own: Some(Vec::new()),
            ward_drops: Some(Vec::new()),
            study: Some(Vec::new()),
            tampering: Some(super::Tampering::default()),
            reports: Some(Vec::new()),
        }
    }

    #[test]
    fn a_band_reads_the_ladder_the_ledger_read_from_1() {
        let facts = settlement(&[(0, 95), (1, 110)], 0);
        // Held before payment: seat 0 at 305 leads seat 1 at 300.
        let band = facts
            .band(&rules(), SeatId::new(0))
            .expect("a band")
            .expect("seat 0 was settled");
        assert_eq!(band.rank, 1);
        let other = facts
            .band(&rules(), SeatId::new(1))
            .expect("a band")
            .expect("seat 1 was settled");
        assert_eq!(other.rank, 2);
    }

    #[test]
    fn a_settled_lost_with_the_feed_refuses_only_the_band_and_names_the_loss() {
        // Seat 1's `settled` was dropped: with a counted loss the band says
        // so; with none it is the sim and the gateway disagreeing.
        let lost = settlement(&[(0, 95)], 3);
        assert_eq!(
            lost.band(&rules(), SeatId::new(0)),
            Err(super::BandError::FeedLost { dropped: 3 })
        );
        let unexplained = settlement(&[(0, 95)], 0);
        match unexplained.band(&rules(), SeatId::new(0)) {
            Err(super::BandError::Gateway(error)) => assert_eq!(error.code(), Code::Internal),
            other => panic!("a missing credit with no loss is INTERNAL, and it was {other:?}"),
        }
        // A seat whose own credit is missing was not settled: no band.
        assert_eq!(lost.band(&rules(), SeatId::new(1)), Ok(None));
    }

    fn surface() -> Surface {
        let mut surface = Surface::new(
            "m-0001",
            0x00ca_5cad_ed00_0001,
            rules(),
            FogPolicy::fogged(),
            &[SeatId::new(0), SeatId::new(1)],
        )
        .expect("a match id");
        surface.set_time(MatchTime {
            tick: Tick::new(10),
            phase: Phase::Lull,
            phase_remaining_ms: Ms::new(174_000),
            segment_length_ms: Ms::new(180_000),
            round: 1,
            untimed: false,
            untimed_by_rule: false,
        });
        surface
    }

    fn seat_token(surface: &mut Surface, seat: u8) -> Token {
        let scopes = ScopeSet::of(&[Scope::Observe, Scope::Plan, Scope::PlanSubmit, Scope::Docs]);
        let (token, _) = surface
            .tokens()
            .mint(
                Subject::Seat(SeatId::new(seat)),
                "m-0001",
                scopes,
                Tick::ZERO,
            )
            .expect("minted");
        token
    }

    fn request(method: &str, params: &str) -> rpc::Request {
        let text = format!(r#"{{"jsonrpc":"2.0","id":1,"method":"{method}","params":{params}}}"#);
        rpc::parse(&text).expect("well formed")
    }

    fn result(response: &Json) -> Json {
        response.get("result").cloned().unwrap_or(Json::Null)
    }

    fn code(response: &Json) -> String {
        response
            .get("error")
            .and_then(|error| error.get("data"))
            .and_then(|data| data.get("code"))
            .map_or_else(
                || String::from("<no error>"),
                |value| match value {
                    Json::String(text) => text.clone(),
                    other => format!("{other:?}"),
                },
            )
    }

    #[test]
    fn a_call_with_no_token_is_unauthenticated_and_is_still_logged() {
        let mut surface = surface();
        let response = surface.call(None, &request("get_status", "{}"), &Blind);
        assert_eq!(code(&response), "UNAUTHENTICATED");
        assert_eq!(surface.audit().entries().len(), 1);
    }

    #[test]
    fn every_result_carries_the_status_footer() {
        let mut surface = surface();
        let token = seat_token(&mut surface, 0);
        let response = surface.call(Some(&token), &request("get_status", "{}"), &Blind);
        let result = result(&response);
        let footer = result.get("_status").expect("the footer");
        assert_eq!(
            footer.get("phase"),
            Some(&Json::String(String::from("lull")))
        );
        assert_eq!(
            footer.get("segment_length_ms"),
            Some(&Json::Number(String::from("180000")))
        );
    }

    #[test]
    fn an_unknown_method_never_reaches_a_handler() {
        let mut surface = surface();
        let token = seat_token(&mut surface, 0);
        let response = surface.call(Some(&token), &request("connect", "{}"), &Blind);
        assert_eq!(code(&response), "INVALID_ARGUMENT");
    }

    /// Spec section 12's `detail` budget, applied to the one read method T9
    /// serves. The parameter's shape is what v1.1 publishes, so it is frozen
    /// here rather than added once clients exist ([`crate::detail`]).
    #[test]
    fn a_read_method_takes_a_detail_budget_and_the_digest_ignores_it() {
        let mut surface = surface();
        let token = seat_token(&mut surface, 0);
        for index in 0..40_i32 {
            surface
                .publish(Event {
                    at_ms: Ms::new(index.saturating_mul(100)),
                    kind: crate::feed::Kind::new("commander_moved").expect("a kind"),
                    text: String::from("."),
                    audience: crate::fog::Audience::Public,
                    memo: None,
                    place: None,
                    seen_ms: None,
                    brought_to: None,
                    caption: None,
                    out_of_touch: false,
                })
                .expect("published");
        }

        let events_of = |response: &Json| match result(response).get("events") {
            Some(Json::Array(events)) => events.len(),
            _ => panic!("a feed"),
        };
        let digest_of = |response: &Json| match result(response).get("digests") {
            Some(Json::Array(digests)) => digests.clone(),
            _ => panic!("digests"),
        };

        let brief = surface.call(
            Some(&token),
            &request("get_segment_feed", r#"{"detail":"brief"}"#),
            &Blind,
        );
        let full = surface.call(
            Some(&token),
            &request("get_segment_feed", r#"{"detail":"full"}"#),
            &Blind,
        );
        assert_eq!(events_of(&brief), crate::detail::events(Detail::Brief));
        assert_eq!(events_of(&full), 40, "everything there is");
        assert_eq!(
            digest_of(&brief),
            digest_of(&full),
            "the digest is the segment's: item 97's counts do not move with a budget"
        );

        // `limit` asks for less than the budget, never for more.
        let asked = surface.call(
            Some(&token),
            &request("get_segment_feed", r#"{"detail":"brief","limit":4}"#),
            &Blind,
        );
        assert_eq!(events_of(&asked), 4);
        let over = surface.call(
            Some(&token),
            &request("get_segment_feed", r#"{"detail":"brief","limit":1000}"#),
            &Blind,
        );
        assert_eq!(events_of(&over), crate::detail::events(Detail::Brief));

        // And a rung that does not exist is a refusal, not a silent default: a
        // budget the gateway ignored would be read as a complete answer.
        let wrong = surface.call(
            Some(&token),
            &request("get_segment_feed", r#"{"detail":"verbose"}"#),
            &Blind,
        );
        assert_eq!(code(&wrong), "INVALID_ARGUMENT");
    }

    #[test]
    fn a_method_needs_the_scope_the_schema_annotates_it_with() {
        let mut surface = surface();
        let (token, _) = surface
            .tokens()
            .mint(
                Subject::Seat(SeatId::new(0)),
                "m-0001",
                ScopeSet::of(&[Scope::Observe]),
                Tick::ZERO,
            )
            .expect("minted");
        let response = surface.call(
            Some(&token),
            &request("save_notes", r#"{"notes":"hello"}"#),
            &Blind,
        );
        assert_eq!(code(&response), "FORBIDDEN_SCOPE");
        // And the same token may read status, which needs `observe`.
        let response = surface.call(Some(&token), &request("get_status", "{}"), &Blind);
        assert!(response.get("result").is_some());
    }

    #[test]
    fn planning_is_closed_during_the_push_and_the_recap() {
        let mut surface = surface();
        let token = seat_token(&mut surface, 0);
        for phase in [Phase::Push, Phase::Recap, Phase::Lobby, Phase::Ended] {
            let mut time = surface.time();
            time.phase = phase;
            surface.set_time(time);
            let response = surface.call(
                Some(&token),
                &request("save_notes", r#"{"notes":"hello"}"#),
                &Blind,
            );
            assert_eq!(code(&response), "PHASE_CLOSED", "{phase:?}");
            // Reading is open in every phase.
            let response = surface.call(Some(&token), &request("get_status", "{}"), &Blind);
            assert!(response.get("result").is_some(), "{phase:?}");
        }
    }

    /// `estimate_route` answers in a Lull only (the owner's answer of
    /// 2026-11-21, "Refuse in a Push"): a Push, a recap, the lobby and an
    /// ended match are `PHASE_CLOSED`, for a route of plain voxel legs as for
    /// any other, and before the waypoints are read (a request with none is
    /// refused for its phase, not for its shape); the Lull answers.
    #[test]
    fn estimate_route_answers_in_a_lull_only() {
        let mut surface = hosted();
        let token = seat_token(&mut surface, 0);
        let route =
            r#"{"waypoints":[{"voxel":{"x":20,"y":20,"z":0}},{"voxel":{"x":24,"y":20,"z":0}}]}"#;
        let response = surface.call(Some(&token), &request("estimate_route", route), &Blind);
        assert!(
            response.get("result").is_some(),
            "the Lull answers: {response:?}"
        );
        for phase in [Phase::Push, Phase::Recap, Phase::Lobby, Phase::Ended] {
            let mut time = surface.time();
            time.phase = phase;
            surface.set_time(time);
            // A fresh token a phase, so the rate limit is not what answers.
            let token = seat_token(&mut surface, 0);
            for params in [route, "{}"] {
                let response =
                    surface.call(Some(&token), &request("estimate_route", params), &Blind);
                assert_eq!(code(&response), "PHASE_CLOSED", "{phase:?}, {params}");
            }
        }
    }

    #[test]
    fn the_notebooks_size_comes_from_the_rules_table() {
        let mut surface = surface();
        let token = seat_token(&mut surface, 0);
        let maximum = rules()
            .message()
            .verifier
            .as_ref()
            .map(|verifier| verifier.notebook_max_chars)
            .expect("the verifier block");
        assert_eq!(
            maximum, 4_000,
            "item 90's row; if this moved, so did tuning"
        );

        let notes = "a".repeat(usize::try_from(maximum).expect("fits"));
        let response = surface.call(
            Some(&token),
            &request("save_notes", &format!(r#"{{"notes":"{notes}"}}"#)),
            &Blind,
        );
        assert_eq!(
            result(&response).get("characters"),
            Some(&Json::Number(maximum.to_string()))
        );

        let notes = "a".repeat(usize::try_from(maximum).expect("fits").saturating_add(1));
        let response = surface.call(
            Some(&token),
            &request("save_notes", &format!(r#"{{"notes":"{notes}"}}"#)),
            &Blind,
        );
        assert_eq!(
            code(&response),
            "INVALID_ARGUMENT",
            "never a silent truncation"
        );
    }

    #[test]
    fn a_seat_reads_its_own_drafts_and_no_others() {
        let mut surface = surface();
        surface
            .store_draft(
                Subject::Seat(SeatId::new(0)),
                SeatId::new(0),
                Draft {
                    draft_id: String::from("d1"),
                    label: String::from("east push"),
                    round: 1,
                    playbook_jsonc: String::from("{}"),
                },
            )
            .expect("its own");
        let token = seat_token(&mut surface, 1);
        let response = surface.call(Some(&token), &request("list_drafts", "{}"), &Blind);
        let drafts = result(&response).get("drafts").cloned().expect("a listing");
        assert_eq!(
            drafts,
            Json::Array(Vec::new()),
            "seat 1 has none of its own"
        );
    }

    #[test]
    fn a_method_this_build_does_not_serve_says_so_without_pretending_the_caller_erred() {
        let mut surface = surface();
        let token = seat_token(&mut surface, 0);
        let response = surface.call(Some(&token), &request("get_briefing", "{}"), &Blind);
        assert_eq!(code(&response), "INTERNAL");
    }

    #[test]
    fn the_rate_limiter_refuses_and_the_refusal_is_logged() {
        let mut surface = surface();
        surface.set_limits(crate::limit::Limits {
            per_tick: 2,
            per_window: 100,
            window_ticks: 100,
        });
        let token = seat_token(&mut surface, 0);
        for _ in 0..2 {
            let response = surface.call(Some(&token), &request("get_status", "{}"), &Blind);
            assert!(response.get("result").is_some());
        }
        let response = surface.call(Some(&token), &request("get_status", "{}"), &Blind);
        assert_eq!(code(&response), "RATE_LIMITED");
        let last = surface.audit().entries().last().cloned().expect("logged");
        assert_eq!(last.outcome.render(), "RATE_LIMITED");
    }

    #[test]
    fn two_tokens_have_two_budgets() {
        let mut surface = surface();
        surface.set_limits(crate::limit::Limits {
            per_tick: 1,
            per_window: 100,
            window_ticks: 100,
        });
        let first = seat_token(&mut surface, 0);
        let second = seat_token(&mut surface, 1);
        assert!(
            surface
                .call(Some(&first), &request("get_status", "{}"), &Blind)
                .get("result")
                .is_some()
        );
        assert!(
            surface
                .call(Some(&second), &request("get_status", "{}"), &Blind)
                .get("result")
                .is_some(),
            "one token's budget is not another's"
        );
        assert_eq!(
            code(&surface.call(Some(&first), &request("get_status", "{}"), &Blind)),
            "RATE_LIMITED"
        );
    }

    #[test]
    fn set_ready_records_the_seats_own_flag() {
        let mut surface = surface();
        let token = seat_token(&mut surface, 1);
        let response = surface.call(
            Some(&token),
            &request("set_ready", r#"{"ready":true}"#),
            &Blind,
        );
        assert!(response.get("result").is_some());
        let state = surface
            .seat_state(Subject::Seat(SeatId::new(1)), SeatId::new(1))
            .expect("its own");
        assert!(state.ready);
        let other = surface
            .seat_state(Subject::Seat(SeatId::new(1)), SeatId::new(0))
            .expect_err("not its own");
        assert_eq!(other.code(), Code::ForbiddenScope);
    }

    #[test]
    fn a_seat_the_match_does_not_have_is_not_found() {
        let surface = surface();
        let error = surface
            .seat_state(Subject::Seat(SeatId::new(7)), SeatId::new(7))
            .expect_err("no such seat");
        assert_eq!(error.code(), Code::NotFound);
    }

    #[test]
    fn a_match_id_the_filesystem_would_refuse_never_starts_a_match() {
        let error = Surface::new(
            "../escape",
            0,
            rules(),
            FogPolicy::fogged(),
            &[SeatId::new(0)],
        )
        .expect_err("refused");
        assert_eq!(error.code(), Code::InvalidArgument);
    }

    fn sim_event(
        kind: pharmakos_sim::events::EventKind,
        seat: Option<u8>,
    ) -> pharmakos_sim::events::Event {
        pharmakos_sim::events::Event {
            tick: Tick::new(7),
            seq: 0,
            kind,
            seat: seat.map(SeatId::new),
            subject: None,
            // Every world line the sim emits carries its place, and the
            // filter refuses one that does not (`audience_of`).
            at: Some(pharmakos_sim::knowledge::Position::from_array([
                pharmakos_sim::math::fixed::Fx::from_voxels(5),
                pharmakos_sim::math::fixed::Fx::from_voxels(6),
                pharmakos_sim::math::fixed::Fx::from_voxels(7),
            ])),
            value: 3,
            told_at: None,
            knower: None,
        }
    }

    #[test]
    fn a_seats_orders_are_private_to_it_whatever_the_fog_policy() {
        use crate::fog::{Audience, FogFilter, Viewer};
        use pharmakos_sim::events::EventKind;
        let mut private = 0;
        for kind in EventKind::ALL {
            let audience = Surface::audience_of(&sim_event(kind, Some(1))).expect("an audience");
            let Audience::Private(owner) = audience else {
                continue;
            };
            private += 1;
            assert_eq!(owner, SeatId::new(1), "{kind:?}");
            for policy in [FogPolicy::fogged(), FogPolicy::casual()] {
                let filter = FogFilter::new(&policy, &Blind);
                assert!(filter.visible(Viewer::Seat(SeatId::new(1)), &audience));
                for viewer in [
                    Viewer::Seat(SeatId::new(0)),
                    Viewer::Spectator { nofog: true },
                    Viewer::Admin,
                ] {
                    assert!(
                        !filter.visible(viewer, &audience),
                        "{kind:?} reached {viewer:?}"
                    );
                }
            }
        }
        // The seal, four step lines, two rule lines, two reflex lines, three
        // visit lines and the fallback: thirteen of T11's fourteen kinds.
        // `beacon_placed` is a thing in the world and fog decides it.
        //
        // Plus T14's nine economy lines: the two brownout lines, the two spend
        // lines, and the five that carry a treasury or a credit figure.
        // `structure_completed` is the tenth kind T14 adds and is the one it
        // puts on the world's side, for the reason `beacon_placed` is there.
        //
        // Plus S2's `fire`'s two: `returned_fire` and `retreat_announced`, a
        // seat's own rules of engagement and retreat threshold acting; and S2's
        // `site`'s one, `structure_recycled`, which carries a refund.
        //
        // Plus S2's `surv`'s three, `area_surveyed`, `enemy_beacon_found` and
        // `sighting_refreshed`: a seat's Survey reporting its own knowledge.
        //
        // Plus S2's `atk`'s three, `attack_launched`, `attack_ended` and
        // `charge_lost`: an Attack beacon's own orders acting.
        //
        // Plus S3's `lic`'s two, `licence_awarded` and `licence_voided`: the
        // seat's own licences, announced to it alone until the recap's fog
        // rule opens them at the match's end (item 145 (7)).
        //
        // Plus S4's slice 1's three, `rote_installed`, `sentry_turned` and
        // `fired_on_card`: a seat's own machines and orders; and item 246's
        // `build_target_blocked`, a seat's own Build target waiting.
        //
        // Plus item 258's `killing_shot`: the firer's seat's own machine's
        // shot, its words fogged by what that seat sees.
        //
        // Plus S4's slice 2's three, `stake_entered`, `stake_vouched` and
        // `card_skipped`: a seat's own Stakes' trust and its own machines'
        // skipped cards (`holdfast.md`, section 13).
        //
        // Plus item 264's `challenge_read`: a seat's own Sentry's challenge.
        //
        // Plus S4's slice 3's four, `stake_commissioned`, `stake_struck`,
        // `cable_cut` and `cable_whole`: a seat's own roll and cables.
        //
        // Plus item 267's `mark_posted`: a seat's own Sentry's mark.
        //
        // Plus item 274's three, `cable_laid`, `stake_set_apart` and
        // `stake_joined`: a seat's own cable and its own Stakes' joins.
        //
        // Plus M3's `blast_hit_own` (decisions-log item 302 (7)): a seat's
        // own gun's shell landing on its own.
        //
        // Plus M4's three, `stake_underwritten`, `ward_covered` and
        // `ward_dropped` (decisions-log item 314 (4)): a seat's own surety.
        //
        // Plus M5's five, `book_clean`, `challenge_passed`,
        // `stake_countersigned`, `proof_entered` and `bench_lost`
        // (decisions-log item 324 (11)): a seat's own research.
        //
        // Plus M5's `own_fire` (decisions-log item 325): what a seat's own
        // House logged of its own machines.
        //
        // Plus M6's two, `tamper_done` and `tamper_broken` (decisions-log
        // item 339): a seat's own commander's work at an enemy's machines; and
        // its two for the other side, `marked_against` and `stake_scanned`
        // (item 341): what a seat learns of its own Stakes.
        //
        // Plus M7's three of news brought home, `hand_reported`,
        // `cable_cut_found` and `loss_reported`: what a seat's own machines saw.
        //
        // Plus M8's `gunfire_heard`: what they heard. And `voice2a`'s
        // four, `stake_on_the_air`, `own_call_known`, `report_taken` and `voice_placed`:
        // how a seat's own sets use the air, and what they heard on it.
        assert_eq!(
            private,
            13 + 9
                + 2
                + 1
                + 3
                + 3
                + 2
                + 3
                + 1
                + 1
                + 3
                + 1
                + 4
                + 1
                + 3
                + 1
                + 3
                + 5
                + 1
                + 2
                + 2
                + 3
                + 1
                + 4
        );
        assert!(matches!(
            Surface::audience_of(&sim_event(EventKind::BeaconPlaced, Some(1))),
            Ok(Audience::World { .. })
        ));
    }

    #[test]
    fn a_private_kind_that_names_no_seat_is_refused_rather_than_shown() {
        use pharmakos_sim::events::EventKind;
        let error = Surface::audience_of(&sim_event(EventKind::StepStarted, None))
            .expect_err("nobody to show it to");
        assert_eq!(error.code(), Code::Internal);
    }

    /// A two-seat match on the golden seed, hosted and in its opening Lull.
    /// Item 258: nothing is kept until the host asks; once it asks, every
    /// event the bus reported is kept whole and in the bus's order, each kind
    /// as often as the feed carries it (the feed's one merge, a seat's
    /// sighting refreshes of one tick, apart), and a take empties the list.
    #[test]
    fn the_host_keeps_the_sim_events_whole_only_when_it_asks() {
        use pharmakos_sim::events::EventKind;
        let mut surface = hosted();
        assert!(surface.begin_push().expect("the Push begins"));
        for _ in 0..20 {
            assert!(surface.step().expect("a tick").is_some());
        }
        let mut taken = Vec::new();
        surface.take_kept_events(&mut taken);
        assert!(taken.is_empty(), "nothing is kept unasked");

        let mut surface = hosted();
        surface.keep_events();
        assert!(surface.begin_push().expect("the Push begins"));
        for _ in 0..400 {
            assert!(surface.step().expect("a tick").is_some());
        }
        surface.take_kept_events(&mut taken);
        assert!(
            taken
                .iter()
                .any(|event| event.kind == EventKind::PushStarted),
            "the Push's own opening is kept"
        );
        assert!(
            taken
                .iter()
                .zip(taken.iter().skip(1))
                .all(|(a, b)| (a.tick, a.seq) < (b.tick, b.seq)),
            "in the bus's order"
        );
        let counted = |names: &mut Vec<&'static str>| {
            names.retain(|name| *name != EventKind::SightingRefreshed.name());
            names.sort_unstable();
        };
        let mut kept: Vec<&'static str> = taken.iter().map(|event| event.kind.name()).collect();
        let mut fed: Vec<&'static str> = surface
            .feed()
            .events()
            .iter()
            .filter_map(|event| EventKind::from_name(event.kind.name()).map(EventKind::name))
            .collect();
        counted(&mut kept);
        counted(&mut fed);
        assert_eq!(kept, fed, "each kind as often as the feed carries it");
        let mut again = Vec::new();
        surface.take_kept_events(&mut again);
        assert!(again.is_empty(), "a take empties the list");
    }

    fn hosted() -> Surface {
        use pharmakos_sim::runner::MatchSettings;
        use pharmakos_sim::world::WorldConfig;
        let seed = 0x0000_0000_ca5c_aded;
        let mut surface = Surface::new(
            "m-0001",
            seed,
            rules(),
            FogPolicy::fogged(),
            &[SeatId::new(0), SeatId::new(1)],
        )
        .expect("a match id");
        let host = crate::host::Host::open(
            &WorldConfig {
                match_seed: seed,
                seats: 2,
                rules: rules(),
                match_settings: MatchSettings {
                    segment_lengths_ms: vec![60_000],
                    round_limit: 3,
                    first_round: None,
                },
            },
            None,
        )
        .expect("a match");
        surface.attach(host).expect("attached");
        surface
            .set_phase_remaining_ms(Ms::new(300_000))
            .expect("a custom match takes a countdown");
        surface.open_lull().expect("the opening Lull");
        surface
    }

    // -----------------------------------------------------------------------
    // What a seat sees of another seat's beacon, live and from memory (S2's
    // plan, decision 5 and E9), and its verifier scope's sightings
    // -----------------------------------------------------------------------

    /// S3's `gwu`, fix pass 2: `with_preset` on a surface that already hosts a
    /// match syncs the footer to the preset, whatever the order it was built in.
    #[test]
    fn with_preset_on_a_hosted_surface_moves_the_footer() {
        let surface = hosted();
        assert!(!surface.time().untimed_by_rule);
        let probation =
            surface.with_preset(crate::probation::Preset::Probation, Some(SeatId::new(0)));
        assert!(
            probation.time().untimed_by_rule,
            "the footer follows the preset"
        );
        assert!(probation.time().untimed);
    }

    /// S3's `gwu`, fix pass 2: the two refusals `Surface::resume` makes before
    /// it touches the save. A surface that already hosts a match resumes
    /// nothing, and one made with a rules table other than its host's is
    /// refused, never read beside it.
    #[test]
    fn resume_refuses_a_hosted_surface_and_a_rules_table_not_the_hosts() {
        let saved = hosted().lull_save().expect("a Lull saves");
        let continuation = crate::save::Continuation {
            generation: 1,
            last_tick: 0,
        };
        let host = || crate::host::Host::open(&short_config(), None).expect("a match");
        let error = hosted()
            .resume(host(), &saved, continuation)
            .expect_err("already hosting");
        assert_eq!(error.code(), Code::Internal);
        assert!(error.message().contains("once"), "{}", error.message());

        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("rules")
            .join("rules.v1.json");
        let json = std::fs::read_to_string(path).expect("the rules table");
        let other = json.replace("\"lull_ms\": 300000", "\"lull_ms\": 300001");
        assert_ne!(other, json, "the table changed");
        let other = RulesTable::from_canonical_json(&other).expect("another table loads");
        let error = Surface::new(
            "m-0001",
            0x0000_0000_ca5c_aded,
            other,
            FogPolicy::fogged(),
            &[SeatId::new(0), SeatId::new(1)],
        )
        .expect("a surface")
        .resume(host(), &saved, continuation)
        .expect_err("another rules table");
        assert_eq!(error.code(), Code::Internal);
        assert_eq!(
            error.message(),
            "this surface was made with a rules table other than the one the save's host \
             regenerated its world under",
            "one line, no stray line break"
        );
    }

    /// The config the intelligence tests host: two seats, one-second segments.
    fn short_config() -> pharmakos_sim::world::WorldConfig {
        pharmakos_sim::world::WorldConfig {
            match_seed: 0x0000_0000_ca5c_aded,
            seats: 2,
            rules: rules(),
            match_settings: pharmakos_sim::runner::MatchSettings {
                segment_lengths_ms: vec![1_000],
                round_limit: 3,
                first_round: None,
            },
        }
    }

    /// A vision that sees everything: another seat's beacon in live vision.
    struct Everywhere;

    impl crate::fog::Vision for Everywhere {
        fn sees(
            &self,
            _seat: SeatId,
            _at: &pharmakos_proto::gp::v1::Voxel,
            _top: pharmakos_sim::sight::rows::Height,
        ) -> bool {
            true
        }

        fn ground_shown_from(&self, _seat: SeatId, _x: i32, _y: i32) -> Option<i32> {
            Some(i32::MIN)
        }
    }

    /// Round 2's Lull of a match whose seat 0 **remembers** seat 1's core and
    /// commander, both seen at tick 0 and neither in its sight now: round 1's
    /// one-second Push is played out, and the sightings are written into its
    /// frozen planning snapshot, which a fresh host resumes from -- the one
    /// way a test outside the sim puts a memory in a seat's head.
    ///
    /// Returns the surface, seat 1's core's voxel and seat 1's commander's.
    fn remembering() -> (Surface, [i32; 3], [i32; 3]) {
        let (bytes, core_at, commander_at) = remembered();
        let surface = round_two_from(bytes);
        let voxel = |at: [pharmakos_sim::math::fixed::Fx; 3]| {
            let voxel = crate::view::voxel_of(at);
            [voxel.x, voxel.y, voxel.z]
        };
        (surface, voxel(*core_at), voxel(*commander_at))
    }

    /// Round 2's Lull of a fresh host resumed from `bytes`, a round-2 frozen
    /// snapshot of [`short_config`]'s match ([`remembering`]).
    fn round_two_from(bytes: &[u8]) -> Surface {
        let seats = [SeatId::new(0), SeatId::new(1)];
        let mut surface = Surface::new(
            "m-0001",
            0x0000_0000_ca5c_aded,
            rules(),
            FogPolicy::fogged(),
            &seats,
        )
        .expect("a match id");
        surface
            .attach(crate::host::Host::open(&short_config(), None).expect("a match"))
            .expect("attached");
        surface
            .host_mut()
            .expect("hosted")
            .resume(bytes)
            .expect("a remembering snapshot resumes");
        surface
            .set_phase_remaining_ms(Ms::new(300_000))
            .expect("a custom match takes a countdown");
        surface.open_lull().expect("round 2's Lull");
        surface
    }

    /// [`remembering`]'s Lull, where seat 0 also remembers two Stakes of seat
    /// 1's that no longer stand (beacons 900 and 901, which no row holds),
    /// seen at tick 0 forty and sixty voxels east of seat 1's core; where
    /// `overseen`, a structure of seat 1's seen on the first one's column at
    /// tick 10, after it; and where `left`, seat 1 out of the match. Returns
    /// the surface and the two gone Stakes' voxels.
    fn remembering_gone_stakes(overseen: bool, left: bool) -> (Surface, [[i32; 3]; 2]) {
        remembering_gone_stakes_seen(overseen, left, [SeenWhen::At(0), SeenWhen::At(0)])
    }

    /// When a planted Stake was seen: at a tick, or on the frozen snapshot's
    /// own tick, the one the Lull began on.
    #[derive(Clone, Copy)]
    enum SeenWhen {
        At(u32),
        Now,
    }

    /// [`remembering_gone_stakes`], each gone Stake seen when `seen` says.
    fn remembering_gone_stakes_seen(
        overseen: bool,
        left: bool,
        seen: [SeenWhen; 2],
    ) -> (Surface, [[i32; 3]; 2]) {
        use pharmakos_sim::knowledge::{AssetId, AssetKind};
        use pharmakos_sim::math::fixed::Fx;
        use pharmakos_sim::snapshot::Snapshot;
        use pharmakos_sim::tables::{BeaconId, NO_BLUEPRINT, StructureId, StructureKind};
        let (bytes, core_at, _) = remembered();
        let mut snapshot = Snapshot::from_bytes(bytes).expect("it decodes");
        let seen_at = seen.map(|seen| match seen {
            SeenWhen::At(tick) => tick,
            SeenWhen::Now => snapshot.tick,
        });
        let [x, y, z] = *core_at;
        let east = |voxels: i32| [Fx::from_raw(x.raw() + (voxels << 16)), y, z];
        let places = [east(40), east(60)];
        let mut planted = vec![
            (
                AssetId::of_beacon(BeaconId::new(900)).expect("an asset"),
                AssetKind::Beacon,
                NO_BLUEPRINT,
                places[0],
                seen_at[0],
            ),
            (
                AssetId::of_beacon(BeaconId::new(901)).expect("an asset"),
                AssetKind::Beacon,
                NO_BLUEPRINT,
                places[1],
                seen_at[1],
            ),
        ];
        if overseen {
            planted.push((
                AssetId::of_structure(StructureId::new(900)).expect("an asset"),
                AssetKind::Structure,
                StructureKind::SurveyPost.id(),
                places[0],
                10,
            ));
        }
        // After the core in `(seat, asset)` order: a beacon's tag sorts
        // below a structure's, and 900 above the core's id.
        for (asset, kind, blueprint, at, seen_at) in planted {
            snapshot.sighting_seat.push(0);
            snapshot.sighting_asset.push(asset.raw());
            snapshot.sighting_owner.push(1);
            snapshot.sighting_kind.push(kind.id());
            snapshot.sighting_blueprint.push(blueprint);
            snapshot.sighting_at.extend(at.map(Fx::raw));
            snapshot.sighting_seen_at.push(seen_at);
            snapshot.sighting_told.push(seen_at);
        }
        if left {
            let seat = snapshot
                .seat_id
                .iter()
                .position(|seat| *seat == 1)
                .expect("seat 1's row");
            *snapshot
                .seat_eliminated_at
                .get_mut(seat)
                .expect("its column") = 10;
        }
        let surface = round_two_from(&snapshot.to_bytes().expect("it encodes"));
        let voxel = |at: [Fx; 3]| {
            let voxel = crate::view::voxel_of(at);
            [voxel.x, voxel.y, voxel.z]
        };
        (surface, places.map(voxel))
    }

    /// A vision that sees one column only.
    struct SeesColumn(i32, i32);

    impl crate::fog::Vision for SeesColumn {
        fn sees(
            &self,
            _seat: SeatId,
            at: &pharmakos_proto::gp::v1::Voxel,
            _top: pharmakos_sim::sight::rows::Height,
        ) -> bool {
            (at.x, at.y) == (self.0, self.1)
        }

        fn ground_shown_from(&self, _seat: SeatId, x: i32, y: i32) -> Option<i32> {
            ((x, y) == (self.0, self.1)).then_some(i32::MIN)
        }
    }

    /// The `list_beacons` rows of seat 1's that stand at `at`.
    fn listed_at(listed: &Json, at: [i32; 3]) -> Vec<Json> {
        let Some(Json::Array(rows)) = listed.get("beacons") else {
            panic!("beacons: {listed:?}");
        };
        rows.iter()
            .filter(|row| {
                let place = row.get("at").expect("a place");
                ["x", "y", "z"]
                    .iter()
                    .zip(at)
                    .all(|(axis, value)| place.get(axis) == Some(&Json::Number(value.to_string())))
            })
            .cloned()
            .collect()
    }

    /// Item 345 (5)'s gap, closed (item 349): a Stake the seat remembers is
    /// listed while its place is out of sight, and not once the seat sees the
    /// place and nothing standing there, so the operator, which walks to a
    /// Stake `list_beacons` names, is never sent to one its seat sees is gone.
    /// `get_beacon` answers its handle as it answers one never shown. The
    /// core, out of sight, is still remembered.
    #[test]
    fn a_remembered_stake_whose_place_is_in_sight_and_empty_is_not_listed() {
        let (mut surface, [gone, _]) = remembering_gone_stakes(false, false);
        let token = seat_token(&mut surface, 0);
        let listed = result(&surface.call(Some(&token), &request("list_beacons", "{}"), &Blind));
        let rows = listed_at(&listed, gone);
        assert_eq!(rows.len(), 1, "out of sight, it is remembered: {listed:?}");
        let handle = match rows.first().and_then(|row| row.get("beacon_id")) {
            Some(Json::String(handle)) => handle.clone(),
            other => panic!("a handle: {other:?}"),
        };
        let asked = format!("{{\"beacon_id\":\"{handle}\"}}");
        let found = surface.call(Some(&token), &request("get_beacon", &asked), &Blind);
        assert!(found.get("result").is_some(), "{found:?}");

        let sees = SeesColumn(gone[0], gone[1]);
        let listed = result(&surface.call(Some(&token), &request("list_beacons", "{}"), &sees));
        assert!(
            listed_at(&listed, gone).is_empty(),
            "in sight, gone: {listed:?}"
        );
        let Some(Json::Array(rows)) = listed.get("beacons") else {
            panic!("beacons: {listed:?}");
        };
        assert!(
            rows.iter()
                .any(|row| row.get("owner") == Some(&Json::String(String::from("seat.1")))),
            "the core, out of sight, is still remembered: {listed:?}"
        );
        let gone_answer = surface.call(Some(&token), &request("get_beacon", &asked), &sees);
        let never = surface.call(
            Some(&token),
            &request("get_beacon", r#"{"beacon_id":"e_77"}"#),
            &sees,
        );
        // The whole error, with the asked name spelt the same: one answer.
        let error = |response: &Json, asked: &str| {
            let error = response.get("error").expect("refused");
            pharmakos_proto::json::write(error).replace(asked, "<asked>")
        };
        assert_eq!(
            error(&gone_answer, &handle),
            error(&never, "e_77"),
            "one answer for both"
        );
    }

    /// A Stake remembered on a column the seat has since seen something else
    /// on is not listed, in sight or not: the fresher sighting says what
    /// stands there, as it does for a remembered gun.
    #[test]
    fn a_remembered_stake_on_a_column_since_seen_holding_something_else_is_not_listed() {
        let (mut surface, [overseen, other]) = remembering_gone_stakes(true, false);
        let token = seat_token(&mut surface, 0);
        let listed = result(&surface.call(Some(&token), &request("list_beacons", "{}"), &Blind));
        assert!(listed_at(&listed, overseen).is_empty(), "{listed:?}");
        assert_eq!(listed_at(&listed, other).len(), 1, "the other: {listed:?}");
    }

    /// A remembered Stake that rejoins the listing between two pages, its
    /// place gone out of sight again, is on the next page when its name is
    /// above the last row the first page showed: the cursor holds the key
    /// just past that row, not the next row's.
    #[test]
    fn a_stake_that_rejoins_the_listing_between_pages_is_on_the_next_page() {
        let (mut surface, [first, second]) = remembering_gone_stakes(false, false);
        let token = seat_token(&mut surface, 0);
        let name_at = |listed: &Json, at: [i32; 3]| {
            listed_at(listed, at)
                .first()
                .and_then(|row| row.get("beacon_id").cloned())
                .expect("listed")
        };
        let whole = result(&surface.call(Some(&token), &request("list_beacons", "{}"), &Blind));
        let (rejoins, after) = (name_at(&whole, first), name_at(&whole, second));
        // The first gone Stake's place is in sight: two rows come first.
        let sees = SeesColumn(first[0], first[1]);
        let page = result(&surface.call(
            Some(&token),
            &request("list_beacons", r#"{"limit":2}"#),
            &sees,
        ));
        assert!(listed_at(&page, first).is_empty(), "{page:?}");
        let cursor = match page.get("next_cursor") {
            Some(Json::String(cursor)) => cursor.clone(),
            other => panic!("a cursor: {other:?}"),
        };
        // Its place leaves sight again: it is back, ahead of the other.
        let rest = result(&surface.call(
            Some(&token),
            &request("list_beacons", &format!(r#"{{"cursor":"{cursor}"}}"#)),
            &Blind,
        ));
        let Some(Json::Array(rows)) = rest.get("beacons") else {
            panic!("beacons: {rest:?}");
        };
        let names: Vec<Json> = rows
            .iter()
            .map(|row| row.get("beacon_id").cloned().expect("a name"))
            .collect();
        assert_eq!(names, [rejoins, after], "{rest:?}");
    }

    /// Any listing key a client sends starts the page at the first row at or
    /// above it, so a key that names a Stake the seat is not told of now (a
    /// gone one in sight) answers exactly as the key of the next row it is
    /// told of: paging names no hidden row.
    #[test]
    fn a_cursor_at_a_hidden_stakes_key_answers_as_the_next_rows() {
        use crate::feed::{Cursor, Listing};
        let (mut surface, [first, second]) = remembering_gone_stakes(false, false);
        let token = seat_token(&mut surface, 0);
        let whole = result(&surface.call(Some(&token), &request("list_beacons", "{}"), &Blind));
        let key_at = |at: [i32; 3]| match listed_at(&whole, at)
            .first()
            .and_then(|row| row.get("beacon_id"))
        {
            Some(Json::String(name)) => match pharmakos_sim::tables::parse_beacon_name(name) {
                Some(pharmakos_sim::tables::BeaconName::Foreign(number)) => (1 << 31) | number,
                other => panic!("another seat's name: {other:?}"),
            },
            other => panic!("listed: {other:?}"),
        };
        let (hidden, next) = (key_at(first), key_at(second));
        let snapshot = surface.feed().snapshot();
        let sees = SeesColumn(first[0], first[1]);
        let mut page_at = |key: u32| {
            let cursor = Cursor::at(snapshot, Listing::Beacons, key).render();
            let response = surface.call(
                Some(&token),
                &request("list_beacons", &format!(r#"{{"cursor":"{cursor}"}}"#)),
                &sees,
            );
            pharmakos_proto::json::write(&result(&response))
        };
        assert_eq!(page_at(hidden), page_at(next));
    }

    /// A Stake of a seat that has left the match is not remembered: its
    /// structures fell with it, and every seat is told it left.
    #[test]
    fn no_stake_of_a_seat_that_left_is_remembered() {
        let (mut surface, _) = remembering_gone_stakes(false, true);
        let token = seat_token(&mut surface, 0);
        let listed = result(&surface.call(Some(&token), &request("list_beacons", "{}"), &Blind));
        let Some(Json::Array(rows)) = listed.get("beacons") else {
            panic!("beacons: {listed:?}");
        };
        assert!(
            !rows.iter().any(|row| row.get("sighting_age_ms").is_some()),
            "nothing of seat 1's from memory: {listed:?}"
        );
    }

    /// A page of `list_beacons` holds the next row's name, so a remembered
    /// Stake that leaves the listing between two pages (its place came into
    /// sight) moves no other row: the page after it starts where the first
    /// page stopped. An index into the listing would have skipped a row.
    #[test]
    fn a_stake_that_leaves_the_listing_between_pages_moves_no_other_row() {
        let (mut surface, [first, second]) = remembering_gone_stakes(false, false);
        let token = seat_token(&mut surface, 0);
        let names = |page: &Json| -> Vec<Json> {
            let Some(Json::Array(rows)) = page.get("beacons") else {
                panic!("beacons: {page:?}");
            };
            rows.iter()
                .map(|row| row.get("beacon_id").cloned().expect("a name"))
                .collect()
        };
        let whole = result(&surface.call(Some(&token), &request("list_beacons", "{}"), &Blind));
        let all = names(&whole);
        assert_eq!(
            all.len(),
            4,
            "b_00, the core and two gone Stakes: {whole:?}"
        );
        let last = listed_at(&whole, second)
            .first()
            .and_then(|row| row.get("beacon_id").cloned())
            .expect("the second gone Stake is listed");
        assert_eq!(all.last(), Some(&last), "it sorts last: {whole:?}");
        let page = result(&surface.call(
            Some(&token),
            &request("list_beacons", r#"{"limit":3}"#),
            &Blind,
        ));
        assert_eq!(names(&page), all.get(..3).expect("three"));
        let cursor = match page.get("next_cursor") {
            Some(Json::String(cursor)) => cursor.clone(),
            other => panic!("a cursor: {other:?}"),
        };
        // The first gone Stake's place comes into sight: it leaves the list.
        let sees = SeesColumn(first[0], first[1]);
        let rest = result(&surface.call(
            Some(&token),
            &request("list_beacons", &format!(r#"{{"cursor":"{cursor}"}}"#)),
            &sees,
        ));
        assert_eq!(names(&rest), [last], "{rest:?}");
        assert_eq!(rest.get("next_cursor"), Some(&Json::String(String::new())));
    }

    /// [`remembering`]'s snapshot, seat 1's core's place and its commander's:
    /// round 1 played out and the sightings written in, once per test binary.
    /// The match is the same in every call (a seed, a config, no orders), so
    /// each test resumes a fresh host from the same immutable bytes rather
    /// than playing the round again.
    fn remembered() -> &'static Remembered {
        static REMEMBERED: std::sync::OnceLock<Remembered> = std::sync::OnceLock::new();
        REMEMBERED.get_or_init(play_and_remember)
    }

    /// Round 2's frozen snapshot with seat 0's sightings written in, seat 1's
    /// core's place and seat 1's commander's.
    type Remembered = (
        Vec<u8>,
        [pharmakos_sim::math::fixed::Fx; 3],
        [pharmakos_sim::math::fixed::Fx; 3],
    );

    /// Plays [`remembered`]'s round 1 and writes seat 0's sightings into round
    /// 2's frozen snapshot.
    fn play_and_remember() -> Remembered {
        use pharmakos_sim::knowledge::{AssetId, AssetKind};
        use pharmakos_sim::snapshot::Snapshot;
        use pharmakos_sim::tables::{BeaconId, UnitId, UnitKind};
        let seats = [SeatId::new(0), SeatId::new(1)];
        let mut first = Surface::new(
            "m-0001",
            0x0000_0000_ca5c_aded,
            rules(),
            FogPolicy::fogged(),
            &seats,
        )
        .expect("a match id");
        first
            .attach(crate::host::Host::open(&short_config(), None).expect("a match"))
            .expect("attached");
        first.open_lull().expect("the opening Lull");
        assert!(first.begin_push().expect("the Push begins"));
        while first.step().expect("a tick").is_some() {}
        assert!(first.end_recap().expect("the recap ends"));
        first.open_lull().expect("round 2's Lull");

        let world = first.host().expect("hosted").world();
        let beacons = world.beacons();
        let core = (0..beacons.ids().len())
            .find(|row| {
                beacons.seats().get(*row) == Some(&1) && beacons.ordinals().get(*row) == Some(&0)
            })
            .expect("seat 1's core");
        let core_id = BeaconId::new(*beacons.ids().get(core).expect("an id"));
        let core_at = *beacons.positions().get(core).expect("a place");
        let units = world.units();
        let commander = (0..units.ids().len())
            .find(|row| {
                units.seats().get(*row) == Some(&1)
                    && units.kinds().get(*row) == Some(&UnitKind::Commander.id())
            })
            .expect("seat 1's commander");
        let commander_id = UnitId::new(*units.ids().get(commander).expect("an id"));
        let commander_at = *units.positions().get(commander).expect("a place");

        let mut snapshot =
            Snapshot::from_bytes(&first.snapshot_bytes().expect("the frozen snapshot"))
                .expect("it decodes");
        assert!(
            snapshot.sighting_seat.is_empty(),
            "nobody has seen anybody yet"
        );
        // In `(seat, asset)` order: a unit's tag sorts below a beacon's.
        for (asset, kind, at) in [
            (
                AssetId::of_unit(commander_id).expect("an asset"),
                AssetKind::Commander,
                commander_at,
            ),
            (
                AssetId::of_beacon(core_id).expect("an asset"),
                AssetKind::Beacon,
                core_at,
            ),
        ] {
            snapshot.sighting_seat.push(0);
            snapshot.sighting_asset.push(asset.raw());
            snapshot.sighting_owner.push(1);
            snapshot.sighting_kind.push(kind.id());
            snapshot
                .sighting_blueprint
                .push(pharmakos_sim::tables::NO_BLUEPRINT);
            snapshot
                .sighting_at
                .extend(at.map(pharmakos_sim::math::fixed::Fx::raw));
            snapshot.sighting_seen_at.push(0);
            snapshot.sighting_told.push(0);
        }
        let bytes = snapshot.to_bytes().expect("it encodes");
        (bytes, core_at, commander_at)
    }

    /// The keys of one JSON object, in order.
    fn keys(value: &Json) -> Vec<String> {
        match value {
            Json::Object(entries) => entries.iter().map(|(key, _)| key.clone()).collect(),
            other => panic!("an object, and this is {other:?}"),
        }
    }

    /// Decision 5, from memory: another seat's beacon the seat remembers is
    /// listed at the place it was last seen, with the sighting's age, and
    /// with no hit points; nothing else of it is shown.
    #[test]
    fn a_remembered_enemy_beacon_is_listed_where_it_was_seen_with_its_age() {
        let (mut surface, core_at, _) = remembering();
        let token = seat_token(&mut surface, 0);
        let listed = result(&surface.call(Some(&token), &request("list_beacons", "{}"), &Blind));
        let Some(Json::Array(rows)) = listed.get("beacons") else {
            panic!("beacons: {listed:?}");
        };
        let theirs = rows
            .iter()
            .find(|row| row.get("owner") == Some(&Json::String(String::from("seat.1"))))
            .expect("seat 1's core, remembered");
        assert_eq!(
            keys(theirs),
            ["beacon_id", "at", "owner", "sighting_age_ms"],
            "from memory: its place and the sighting's age, nothing else"
        );
        assert_eq!(
            theirs.get("beacon_id"),
            Some(&Json::String(String::from("e_01")))
        );
        // Seen at tick 0, and round 1's Push ran 20 ticks of 50 ms.
        assert_eq!(
            theirs.get("sighting_age_ms"),
            Some(&Json::Number(String::from("1000")))
        );
        let at = theirs.get("at").expect("a place");
        for (axis, value) in ["x", "y", "z"].iter().zip(core_at) {
            assert_eq!(at.get(axis), Some(&Json::Number(value.to_string())));
        }
        let own = rows
            .iter()
            .find(|row| row.get("owner") == Some(&Json::String(String::from("seat.0"))))
            .expect("seat 0's core");
        assert_eq!(
            keys(own),
            [
                "beacon_id",
                "at",
                "owner",
                "core",
                "priority",
                "powered",
                "hp",
                "max_hp",
                "sphere_radius_voxels",
                "mandate"
            ],
            "a seat's own beacon carries its hit points and its sphere too"
        );
    }

    /// M6's `tamp0`: a visit that tampers walks to another seat's beacon, so
    /// the route's estimate answers an `e_NN` where the seat last saw it, and
    /// one the seat was never shown as it answers an absent one.
    #[test]
    fn a_route_to_a_remembered_enemy_beacon_ends_where_it_was_seen() {
        let (mut surface, core_at, _) = remembering();
        let token = seat_token(&mut surface, 0);
        let ask = |surface: &mut Surface, name: &str| {
            let from = core_at;
            surface.call(
                Some(&token),
                &request(
                    "estimate_route",
                    &format!(
                        r#"{{"waypoints":[{{"voxel":{{"x":{},"y":{},"z":{}}}}},{{"beacon_anchor":{{"beacon_id":"{name}"}}}}]}}"#,
                        from[0], from[1], from[2]
                    ),
                ),
                &Blind,
            )
        };
        let answer = result(&ask(&mut surface, "e_01"));
        let Some(Json::Array(legs)) = answer.get("legs") else {
            panic!("legs: {answer:?}");
        };
        let to = legs
            .first()
            .and_then(|leg| leg.get("to"))
            .and_then(|to| to.get("voxel"))
            .expect("a leg ends at a voxel");
        for (axis, value) in ["x", "y", "z"].iter().zip(core_at) {
            assert_eq!(to.get(axis), Some(&Json::Number(value.to_string())));
        }
        assert_eq!(code(&ask(&mut surface, "e_02")), "NOT_FOUND");
    }

    /// E9: `get_beacon`'s prose says what the summary says. Another seat's
    /// beacon in sight is its owner and its hit points; one remembered is its
    /// owner, where and how long ago it was seen; neither is ever its mandate.
    #[test]
    fn an_enemy_beacons_prose_says_what_its_summary_says() {
        // Remembered.
        let (mut surface, core_at, _) = remembering();
        let token = seat_token(&mut surface, 0);
        let _ = surface.call(Some(&token), &request("list_beacons", "{}"), &Blind);
        let one = result(&surface.call(
            Some(&token),
            &request("get_beacon", r#"{"beacon_id":"e_01"}"#),
            &Blind,
        ));
        let summary = one.get("summary").expect("a summary");
        assert!(summary.get("hp").is_none(), "memory shows no hit points");
        let Some(Json::String(prose)) = one.get("prose") else {
            panic!("prose: {one:?}");
        };
        assert_eq!(
            prose,
            &format!(
                "Not yours. Beacon e_01 is seat 1's, last seen at ({}, {}, {}) 1 s ago.",
                core_at[0], core_at[1], core_at[2]
            )
        );

        // In sight now: a casual match, where seat 1's core is in live vision
        // when the Lull opens and is named then.
        let mut surface = resumed_with(FogPolicy::casual(), |_, _| {});
        let token = seat_token(&mut surface, 0);
        let one = result(&surface.call(
            Some(&token),
            &request("get_beacon", r#"{"beacon_id":"e_01"}"#),
            &Everywhere,
        ));
        let summary = one.get("summary").expect("a summary");
        assert_eq!(
            keys(summary),
            [
                "beacon_id",
                "at",
                "owner",
                "hp",
                "max_hp",
                "sighting_age_ms"
            ],
            "in live vision: its place, exact HP and an age of 0"
        );
        let number = |key: &str| match summary.get(key) {
            Some(Json::Number(text)) => text.clone(),
            other => panic!("{key}: {other:?}"),
        };
        let Some(Json::String(prose)) = one.get("prose") else {
            panic!("prose: {one:?}");
        };
        assert_eq!(
            prose,
            &format!(
                "Not yours. Beacon e_01 is seat 1's and in sight now, with {} of {} HP.",
                number("hp"),
                number("max_hp")
            )
        );
        assert!(!prose.contains("mandate"), "never another seat's mandate");
    }

    /// A handle the seat was never shown names nothing, remembered or not:
    /// `get_beacon` mints no name.
    #[test]
    fn a_remembered_beacon_is_named_only_once_the_seat_was_given_its_handle() {
        let (mut surface, _, _) = remembering();
        let token = seat_token(&mut surface, 0);
        // `open_lull` named it for the verifier, so the handle is held ...
        let one = surface.call(
            Some(&token),
            &request("get_beacon", r#"{"beacon_id":"e_01"}"#),
            &Blind,
        );
        assert!(result(&one).get("summary").is_some(), "{one:?}");
        // ... and one past it names nothing.
        let none = surface.call(
            Some(&token),
            &request("get_beacon", r#"{"beacon_id":"e_02"}"#),
            &Blind,
        );
        assert_eq!(code(&none), "NOT_FOUND", "{none:?}");
    }

    /// The verifier's view carries the seat's own sightings of other seats'
    /// beacons and commanders, with their ages (S2's Attack freshness; the
    /// layout is `vfy2`'s): only what the seat itself saw, the remembered
    /// at their age and nothing the other seat saw.
    #[test]
    fn the_verifier_scope_carries_the_seats_own_sightings_with_their_ages() {
        let (surface, core_at, commander_at) = remembering();
        let voxel = |at: [i32; 3]| pharmakos_proto::gp::v1::Voxel {
            x: at[0],
            y: at[1],
            z: at[2],
        };
        let scope = surface.verifier_scope(SeatId::new(0)).expect("a scope");
        assert_eq!(
            scope.sightings(),
            [
                pharmakos_verifier::Sighting {
                    what: pharmakos_verifier::Sighted::Beacon(String::from("e_01")),
                    at: voxel(core_at),
                    age_ms: 1_000,
                },
                pharmakos_verifier::Sighting {
                    what: pharmakos_verifier::Sighted::Commander(SeatId::new(1)),
                    at: voxel(commander_at),
                    age_ms: 1_000,
                },
            ]
        );
        let theirs = surface.verifier_scope(SeatId::new(1)).expect("a scope");
        assert!(
            theirs.sightings().is_empty(),
            "seat 1 saw nothing, and seat 0's memory is not its"
        );
    }

    /// The register's S3-04 (S3's `gwr`; decisions-log item 157 (5)): the
    /// enemy beacon the seat sighted joins its verifier scope as a known
    /// beacon under the sighting's handle, where the sighting puts it, with
    /// its owner and nothing the seat cannot see -- no writ, no tags, no core
    /// mark, and no grown sphere or Spire, which the licence half sets for
    /// the seat's own beacons only. A seat that sighted nothing is told of no
    /// enemy beacon.
    #[test]
    fn the_verifier_scope_carries_the_enemy_beacons_the_seat_sighted() {
        let (surface, core_at, _) = remembering();
        let scope = surface.verifier_scope(SeatId::new(0)).expect("a scope");
        assert_eq!(
            scope.beacon("e_01"),
            Some(&pharmakos_verifier::KnownBeacon {
                beacon_id: String::from("e_01"),
                owner: SeatId::new(1),
                side: pharmakos_verifier::Ownership::EnemyKnown,
                mandate: pharmakos_proto::gp::v1::beacon_filter::MandateKind::Unspecified,
                tags: Vec::new(),
                at: pharmakos_proto::gp::v1::Voxel {
                    x: core_at[0],
                    y: core_at[1],
                    z: core_at[2],
                },
                is_core: false,
            })
        );
        assert_eq!(scope.sphere_radius("e_01"), None);
        assert!(!scope.spire_at("e_01"));
        assert!(
            scope
                .own_beacons()
                .all(|known| known.beacon_id.starts_with("b_")),
            "the sighted beacon is not the seat's own"
        );
        let theirs = surface.verifier_scope(SeatId::new(1)).expect("a scope");
        assert!(
            theirs
                .beacons()
                .iter()
                .all(|known| known.side == pharmakos_verifier::Ownership::Own),
            "seat 1 sighted nothing, so it knows no enemy beacon"
        );
    }

    /// A match whose seat 1 has three machines of its own beside its core: a
    /// Sentry facing south, a mortar, and a Generator, which is no gun; with
    /// `secrets`, its core's Stake also holds a rote that holds fire, its
    /// Sentry is stripped and the Stake is in doubt, none of which seat 0 may
    /// learn. The Sentry's place and the mortar's.
    fn seat_one_armed(policy: FogPolicy, secrets: bool) -> (Surface, [i32; 3], [i32; 3]) {
        use pharmakos_sim::math::fixed::Fx;
        use pharmakos_sim::rote::{Act, Card, Machine, Reading};
        use pharmakos_sim::tables::{BeaconId, StructureKind};
        let places = std::cell::Cell::new(None);
        let surface = resumed_with(policy, |snapshot, world| {
            let mut world = world.clone();
            let (_, core, at) = seat_one_core(&world);
            let core = BeaconId::new(core);
            let mut raised = Vec::new();
            for (kind, east) in [
                (StructureKind::Sentry, 4_i16),
                (StructureKind::Mortar, 8),
                (StructureKind::Generator, 12),
            ] {
                let place = [at[0].saturating_add(Fx::from_voxels(east)), at[1], at[2]];
                world
                    .raise_structure(SeatId::new(1), core, kind, place)
                    .expect("room for the machine");
                let voxel = crate::view::voxel_of(place);
                raised.push([voxel.x, voxel.y, voxel.z]);
            }
            if secrets {
                world
                    .install_rote(
                        core,
                        Machine::Structure(StructureKind::Sentry),
                        &[Card {
                            when: Reading::MotionInArc,
                            act: Act::HoldFire,
                        }],
                    )
                    .expect("the rote installs");
                assert!(world.strip_directly(core), "its machines are stripped");
                assert!(world.doubt_directly(core), "a live Stake falls in doubt");
            }
            *snapshot =
                pharmakos_sim::snapshot::Snapshot::capture(&world).expect("a world between ticks");
            let sentry = snapshot
                .structure_kind
                .iter()
                .position(|kind| *kind == StructureKind::Sentry.id())
                .expect("the Sentry's row");
            *snapshot
                .structure_rotation
                .get_mut(sentry)
                .expect("its facing") = 2;
            let [sentry, mortar, _] = raised[..] else {
                panic!("three machines were raised: {raised:?}");
            };
            places.set(Some((sentry, mortar)));
        });
        let (sentry, mortar) = places.get().expect("the fixture ran");
        (surface, sentry, mortar)
    }

    /// M6's `tamp2`: an enemy's guns in the seat's sight now join its
    /// verifier scope at an age of 0, a Sentry with the way it faces, the
    /// core as a gun and no machine that is none; and so does the grade in
    /// force at the Stake. What rote a gun runs, whether it is stripped and
    /// whether its Stake is in doubt are the owner's, so two worlds that
    /// differ in those alone make one scope.
    #[test]
    fn the_verifier_scope_carries_the_enemy_guns_in_sight_and_no_secret_of_theirs() {
        use pharmakos_sim::holdfast::Grade;
        use pharmakos_sim::rote::Machine;
        use pharmakos_sim::tables::{QuarterTurns, StructureKind};
        let (plain, sentry_at, mortar_at) = seat_one_armed(FogPolicy::casual(), false);
        let scope = plain.verifier_scope(SeatId::new(0)).expect("a scope");
        let voxel = |at: [i32; 3]| pharmakos_proto::gp::v1::Voxel {
            x: at[0],
            y: at[1],
            z: at[2],
        };
        let gun = |machine, at, facing| pharmakos_verifier::KnownGun {
            owner: SeatId::new(1),
            machine,
            at,
            facing,
            age_ms: 0,
        };
        let core_at = scope.beacon("e_01").expect("seat 1's core").at;
        let mut expected = vec![
            gun(Machine::Core, core_at, None),
            gun(
                Machine::Structure(StructureKind::Sentry),
                voxel(sentry_at),
                QuarterTurns::new(2),
            ),
            gun(
                Machine::Structure(StructureKind::Mortar),
                voxel(mortar_at),
                None,
            ),
        ];
        expected.sort_by_key(|gun| (gun.at.x, gun.at.y));
        assert_eq!(scope.known_guns(), expected);
        assert_eq!(scope.enemy_grade("e_01"), Some(Grade::Unkeyed));

        let (secret, ..) = seat_one_armed(FogPolicy::casual(), true);
        assert_eq!(
            secret.verifier_scope(SeatId::new(0)).expect("a scope"),
            scope,
            "a rote, a strip and a doubt of seat 1's reach no scope of seat 0's"
        );
        let own = |surface: &Surface| {
            surface
                .verifier_scope(SeatId::new(1))
                .expect("a scope")
                .holdfast("b_00")
                .doubt
        };
        assert_eq!(
            (own(&plain), own(&secret)),
            (
                pharmakos_verifier::Doubt::Clear,
                pharmakos_verifier::Doubt::InDoubt
            ),
            "its own seat is told of its doubt"
        );

        // Under the fog, with nothing of seat 0's near, it has seen none.
        let (fogged, ..) = seat_one_armed(FogPolicy::fogged(), false);
        let unseen = fogged.verifier_scope(SeatId::new(0)).expect("a scope");
        assert!(unseen.known_guns().is_empty(), "{:?}", unseen.known_guns());
        assert_eq!(unseen.enemy_grade("e_01"), None);
    }

    /// `value`, the message `name` as the wire spells it, as the schema does.
    fn canonical(name: &str, value: &Json) -> Json {
        super::knowledge::canonical_enums(name, value).expect("the schema's own spellings")
    }

    /// `known2` (item 350 (1a)): the briefing marks each gun the seat sees now
    /// `in_sight`, so the client draws it once, from the view, and not again
    /// as a memory; and seat 1's core, in sight, is told as its gun and not
    /// among the Stakes.
    #[test]
    fn the_briefing_marks_the_guns_in_sight_and_leaves_out_a_core_in_sight() {
        let (mut surface, ..) = seat_one_armed(FogPolicy::casual(), false);
        let token = seat_token(&mut surface, 0);
        let briefing = result(&surface.call(Some(&token), &request("get_briefing", "{}"), &Blind));
        let Some(Json::Array(guns)) = briefing.get("known_guns") else {
            panic!("seat 0 is told: {briefing:?}");
        };
        assert_eq!(
            guns.len(),
            3,
            "the core, the Sentry and the Mortar: {guns:?}"
        );
        for gun in guns {
            let typed: pharmakos_proto::gp::api::v1::KnownGun =
                pharmakos_proto::json::decode_json(&canonical("gp.api.v1.KnownGun", gun))
                    .expect("the schema's KnownGun");
            assert!(
                typed.in_sight && typed.sighting_age_ms == 0,
                "in sight: {typed:?}"
            );
        }
        assert_eq!(
            briefing.get("known_stakes"),
            None,
            "the core in sight is its gun: {briefing:?}"
        );
    }

    /// A fogged match in which seat 0 remembers, of seat 1's, its core, a
    /// Sentry four voxels east of it, a Generator there and a Mortar beside
    /// seat 0's own core, where none stands: the match, and where the core and
    /// the Sentry were.
    fn remembering_guns() -> (Surface, [pharmakos_proto::gp::v1::Voxel; 2]) {
        use pharmakos_sim::knowledge::{AssetId, AssetKind};
        use pharmakos_sim::math::fixed::Fx;
        use pharmakos_sim::tables::{BeaconId, StructureId, StructureKind};
        let far = std::cell::Cell::new(None);
        let surface = resumed_with(FogPolicy::fogged(), |snapshot, world| {
            let (_, core, at) = seat_one_core(world);
            let beacons = world.beacons();
            let own = (0..beacons.ids().len())
                .find(|row| beacons.seats().get(*row) == Some(&0))
                .expect("seat 0's core");
            let mut near = *beacons.positions().get(own).expect("its place");
            near[0] = near[0].saturating_add(Fx::from_voxels(2));
            let mut east = at;
            east[0] = east[0].saturating_add(Fx::from_voxels(4));
            far.set(Some((
                crate::view::voxel_of(at),
                crate::view::voxel_of(east),
            )));
            let structure = |id: u32| {
                AssetId::of_structure(StructureId::new(id))
                    .expect("an asset")
                    .raw()
            };
            let core = AssetId::of_beacon(BeaconId::new(core))
                .expect("an asset")
                .raw();
            let mut rows = vec![
                (
                    core,
                    AssetKind::Beacon,
                    pharmakos_sim::tables::NO_BLUEPRINT,
                    at,
                ),
                (
                    structure(900),
                    AssetKind::Structure,
                    StructureKind::Sentry.id(),
                    east,
                ),
                (
                    structure(901),
                    AssetKind::Structure,
                    StructureKind::Generator.id(),
                    at,
                ),
                (
                    structure(902),
                    AssetKind::Structure,
                    StructureKind::Mortar.id(),
                    near,
                ),
            ];
            rows.sort_unstable_by_key(|row| row.0);
            for (asset, kind, blueprint, at) in rows {
                snapshot.sighting_seat.push(0);
                snapshot.sighting_asset.push(asset);
                snapshot.sighting_owner.push(1);
                snapshot.sighting_kind.push(kind.id());
                snapshot.sighting_blueprint.push(blueprint);
                snapshot.sighting_at.extend(at.map(Fx::raw));
                snapshot.sighting_seen_at.push(0);
                snapshot.sighting_told.push(0);
            }
        });
        let (core_at, sentry_at) = far.get().expect("the fixture ran");
        (surface, [core_at, sentry_at])
    }

    /// M6's `tamp2`, from memory: a remembered Sentry is told where it was
    /// last seen, at its age and with no facing, whatever has become of it,
    /// for the structure table holds none here; a remembered core has its
    /// gun, and no grade; a remembered machine that is no gun is not told;
    /// and one remembered at a place in sight now, where nothing stands, is
    /// not told from memory.
    #[test]
    fn the_verifier_scope_carries_the_enemy_guns_the_seat_remembers() {
        use pharmakos_sim::rote::Machine;
        use pharmakos_sim::tables::StructureKind;
        let (surface, [core_at, sentry_at]) = remembering_guns();
        let scope = surface.verifier_scope(SeatId::new(0)).expect("a scope");
        let age_ms = scope
            .sightings()
            .first()
            .expect("the remembered core")
            .age_ms;
        let gun = |machine, at| pharmakos_verifier::KnownGun {
            owner: SeatId::new(1),
            machine,
            at,
            facing: None,
            age_ms,
        };
        assert_eq!(
            scope.known_guns(),
            [
                gun(Machine::Core, core_at),
                gun(Machine::Structure(StructureKind::Sentry), sentry_at),
            ]
        );
        assert_eq!(
            scope.enemy_grade("e_01"),
            None,
            "a grade is told only in sight"
        );
        let theirs = surface.verifier_scope(SeatId::new(1)).expect("a scope");
        assert!(theirs.known_guns().is_empty(), "seat 1 remembers nothing");

        let again = resumed_from(FogPolicy::fogged(), &surface);
        assert_eq!(
            again.verifier_scope(SeatId::new(0)).expect("a scope"),
            scope,
            "a resume remembers the same"
        );
    }

    /// M6's `tamp3`: the briefing tells a seat the enemy guns it remembers, the
    /// Ledger's own list, in a Lull; not in a Push; and another seat's briefing
    /// says nothing of them.
    #[test]
    fn the_briefing_tells_the_guns_a_seat_remembers_to_it_alone_in_a_lull() {
        let (mut surface, [core_at, sentry_at]) = remembering_guns();
        let [ours, theirs] = [0, 1].map(|seat| seat_token(&mut surface, seat));
        let told = |surface: &mut Surface, token: &Token| {
            result(&surface.call(Some(token), &request("get_briefing", "{}"), &Blind))
                .get("known_guns")
                .cloned()
        };
        let Some(Json::Array(guns)) = told(&mut surface, &ours) else {
            panic!("seat 0 is told");
        };
        let shown: Vec<(Option<&Json>, Option<&Json>, Option<&Json>)> = guns
            .iter()
            .map(|gun| (gun.get("owner"), gun.get("machine"), gun.get("at")))
            .collect();
        let word = |text: &str| Json::String(text.to_owned());
        let [core_json, sentry_json] = [core_at, sentry_at].map(|at| {
            pharmakos_proto::json::read(&format!(
                r#"{{"x": {}, "y": {}, "z": {}}}"#,
                at.x, at.y, at.z
            ))
            .expect("a place")
        });
        let owner = word("seat.1");
        assert_eq!(
            shown,
            [
                (Some(&owner), Some(&word("core")), Some(&core_json)),
                (Some(&owner), Some(&word("sentry")), Some(&sentry_json)),
            ]
        );
        for gun in &guns {
            let typed: pharmakos_proto::gp::api::v1::KnownGun =
                pharmakos_proto::json::decode_json(&canonical("gp.api.v1.KnownGun", gun))
                    .expect("the schema's KnownGun");
            assert_eq!(typed.owner, "seat.1");
            assert!(
                typed.at.is_some() && typed.sighting_age_ms >= 0,
                "{typed:?}"
            );
        }
        assert_eq!(told(&mut surface, &theirs), None, "seat 1 remembers none");

        assert!(surface.begin_push().expect("the Push begins"));
        assert_eq!(told(&mut surface, &ours), None, "no orders to write");
    }

    /// `known2` (item 350): the briefing tells a seat, in a Lull, the enemy
    /// Stakes it remembers out of sight, each by its handle with the age of
    /// the sighting, the freshest first; never a core, which its gun in
    /// `known_guns` stands for; not in a Push; and under `list_beacons`' rule
    /// (item 349): not one whose column the seat has since seen something else
    /// on, nor one of a seat that has left.
    #[test]
    fn the_briefing_tells_the_stakes_a_seat_remembers_but_the_core_in_a_lull() {
        let told = |surface: &mut Surface, token: &Token| {
            result(&surface.call(Some(token), &request("get_briefing", "{}"), &Blind))
        };
        let place = |at: [i32; 3]| {
            pharmakos_proto::json::read(&format!(
                r#"{{"x": {}, "y": {}, "z": {}}}"#,
                at[0], at[1], at[2]
            ))
            .expect("a place")
        };
        // The farther one is seen on the tick the Lull began, so the age
        // order and the place order disagree, and it is told at an age of 0
        // though out of sight.
        let (mut surface, [nearer, farther]) =
            remembering_gone_stakes_seen(false, false, [SeenWhen::At(0), SeenWhen::Now]);
        let token = seat_token(&mut surface, 0);
        let briefing = told(&mut surface, &token);
        let Some(Json::Array(stakes)) = briefing.get("known_stakes") else {
            panic!("seat 0 is told: {briefing:?}");
        };
        let listed = result(&surface.call(Some(&token), &request("list_beacons", "{}"), &Blind));
        let mut ages = Vec::new();
        for (stake, at) in stakes.iter().zip([farther, nearer]) {
            let typed: pharmakos_proto::gp::api::v1::KnownStake =
                pharmakos_proto::json::decode_json(&canonical("gp.api.v1.KnownStake", stake))
                    .expect("the schema's KnownStake");
            assert_eq!(typed.owner, "seat.1", "{typed:?}");
            assert_eq!(stake.get("at"), Some(&place(at)), "{stakes:?}");
            let rows = listed_at(&listed, at);
            assert_eq!(
                rows.first().and_then(|row| row.get("beacon_id")),
                Some(&Json::String(typed.name.clone())),
                "the handle list_beacons names it by: {listed:?}"
            );
            assert!(!typed.in_sight, "remembered: {typed:?}");
            assert_eq!(stake.get("in_sight"), None, "written only where true");
            ages.push(typed.sighting_age_ms);
        }
        assert_eq!(
            stakes.len(),
            2,
            "the two gone Stakes and no core: {stakes:?}"
        );
        assert!(
            ages.first() == Some(&0) && ages.last() > Some(&0),
            "the freshest first: {ages:?}"
        );
        let Some(Json::Array(guns)) = briefing.get("known_guns") else {
            panic!("the core's gun stands for the core: {briefing:?}");
        };
        assert!(
            guns.iter()
                .any(|gun| gun.get("machine") == Some(&Json::String(String::from("core")))),
            "{guns:?}"
        );
        assert!(surface.begin_push().expect("the Push begins"));
        assert_eq!(
            told(&mut surface, &token).get("known_stakes"),
            None,
            "no orders to write"
        );

        let (mut surface, [overseen, other]) = remembering_gone_stakes(true, false);
        let token = seat_token(&mut surface, 0);
        let briefing = told(&mut surface, &token);
        let Some(Json::Array(stakes)) = briefing.get("known_stakes") else {
            panic!("seat 0 is told: {briefing:?}");
        };
        let places: Vec<Option<&Json>> = stakes.iter().map(|stake| stake.get("at")).collect();
        assert_eq!(
            places,
            [Some(&place(other))],
            "not {overseen:?}: {stakes:?}"
        );

        let (mut surface, _) = remembering_gone_stakes(false, true);
        let token = seat_token(&mut surface, 0);
        let briefing = told(&mut surface, &token);
        assert_eq!(briefing.get("known_stakes"), None, "seat 1 has left");
    }

    /// M6's `tamp2`, under the fog: a Sentry of seat 1's that stands in seat
    /// 0's sight is told with the way it faces, and nothing of seat 1's out of
    /// its sight is.
    #[test]
    fn the_verifier_scope_under_fog_carries_only_the_guns_in_sight() {
        use pharmakos_sim::math::fixed::Fx;
        use pharmakos_sim::rote::Machine;
        use pharmakos_sim::tables::{BeaconId, QuarterTurns, StructureKind};
        let place = std::cell::Cell::new(None);
        let surface = resumed_with(FogPolicy::fogged(), |snapshot, world| {
            let mut world = world.clone();
            let (_, core, _) = seat_one_core(&world);
            let own = (0..world.beacons().ids().len())
                .find(|row| world.beacons().seats().get(*row) == Some(&0))
                .expect("seat 0's core");
            let mut near = *world.beacons().positions().get(own).expect("its place");
            near[0] = near[0].saturating_add(Fx::from_voxels(3));
            world
                .raise_structure(
                    SeatId::new(1),
                    BeaconId::new(core),
                    StructureKind::Sentry,
                    near,
                )
                .expect("room for the Sentry");
            place.set(Some(crate::view::voxel_of(near)));
            *snapshot =
                pharmakos_sim::snapshot::Snapshot::capture(&world).expect("a world between ticks");
            *snapshot.structure_rotation.last_mut().expect("its facing") = 3;
        });
        let scope = surface.verifier_scope(SeatId::new(0)).expect("a scope");
        assert_eq!(
            scope.known_guns(),
            [pharmakos_verifier::KnownGun {
                owner: SeatId::new(1),
                machine: Machine::Structure(StructureKind::Sentry),
                at: place.get().expect("the fixture ran"),
                facing: QuarterTurns::new(3),
                age_ms: 0,
            }]
        );
        assert_eq!(scope.enemy_grade("e_01"), None);
    }

    /// M6's `tamp2`: the guns told at an age of 0, the core's own apart, are
    /// the ones seat 0's own view lists, at the same places and facing the
    /// same ways; and a match resumed from its frozen snapshot makes both
    /// seats' scopes as the match it was taken from did
    /// ([`the_verifier_scope_carries_the_enemy_guns_the_seat_remembers`] holds
    /// the same of what is remembered).
    #[test]
    fn the_verifier_scopes_guns_are_the_views_and_survive_a_resume() {
        use pharmakos_sim::rote::Machine;
        let (mut first, ..) = seat_one_armed(FogPolicy::casual(), true);
        let scopes = |surface: &Surface| {
            [0, 1].map(|seat| surface.verifier_scope(SeatId::new(seat)).expect("a scope"))
        };
        let told = scopes(&first);
        let again = resumed_from(FogPolicy::casual(), &first);
        assert_eq!(scopes(&again), told);

        let number = |json: Option<&Json>| match json {
            Some(Json::Number(number)) => number.parse::<i32>().expect("a whole number"),
            // proto3 JSON leaves a zero out.
            None => 0,
            other => panic!("a number: {other:?}"),
        };
        let mut listed: Vec<(i32, i32, i32, Option<i32>)> = structures_seen(&mut first, 0)
            .iter()
            .filter(|entity| {
                matches!(
                    entity.get("subtype"),
                    Some(Json::String(id)) if ["sentry", "autocannon", "mortar"].contains(&id.as_str())
                )
            })
            .map(|entity| {
                let at = entity.get("at").expect("its place");
                let heading = entity.get("heading").map(|_| number(entity.get("heading")));
                (
                    number(at.get("x")),
                    number(at.get("y")),
                    number(at.get("z")),
                    heading,
                )
            })
            .collect();
        listed.sort_unstable();
        let mut known: Vec<(i32, i32, i32, Option<i32>)> = told[0]
            .known_guns()
            .iter()
            .filter(|gun| gun.machine != Machine::Core)
            .map(|gun| {
                // The view's units: 65 536 to the turn, east 0, north 16 384.
                let heading = gun.facing.map(|facing| match facing.raw() {
                    0 => 16_384,
                    1 => 0,
                    2 => 49_152,
                    _ => 32_768,
                });
                (gun.at.x, gun.at.y, gun.at.z, heading)
            })
            .collect();
        known.sort_unstable();
        assert_eq!(listed.len(), 2, "{listed:?}");
        assert_eq!(known, listed);
    }

    /// M6's `tamp2`: what a seat remembers of a column is the last thing it
    /// saw stand there, so a gun seen before something else on its column is
    /// not told, though one a drone was last seen over is; and nothing is told
    /// of a seat that has left the match.
    #[test]
    fn the_verifier_scope_forgets_a_gun_replaced_and_a_seat_gone() {
        use pharmakos_sim::knowledge::{AssetId, AssetKind};
        use pharmakos_sim::math::fixed::Fx;
        use pharmakos_sim::tables::{StructureId, StructureKind, UnitId, UnitKind};
        let told = |later: StructureKind, gone: bool| {
            let surface = resumed_with(FogPolicy::fogged(), |snapshot, world| {
                let (_, _, mut at) = seat_one_core(world);
                at[0] = at[0].saturating_add(Fx::from_voxels(4));
                snapshot.tick = 40;
                let structure = |id: u32| {
                    AssetId::of_structure(StructureId::new(id))
                        .expect("an asset")
                        .raw()
                };
                let drone = AssetId::of_unit(UnitId::new(900)).expect("an asset").raw();
                let mut rows = vec![
                    (
                        structure(900),
                        AssetKind::Structure,
                        StructureKind::Sentry.id(),
                        10,
                    ),
                    (structure(901), AssetKind::Structure, later.id(), 20),
                    (drone, AssetKind::Unit, UnitKind::RepairDrone.id(), 30),
                ];
                rows.sort_unstable_by_key(|row| row.0);
                for (asset, kind, blueprint, seen_at) in rows {
                    snapshot.sighting_seat.push(0);
                    snapshot.sighting_asset.push(asset);
                    snapshot.sighting_owner.push(1);
                    snapshot.sighting_kind.push(kind.id());
                    snapshot.sighting_blueprint.push(blueprint);
                    snapshot.sighting_at.extend(at.map(Fx::raw));
                    snapshot.sighting_seen_at.push(seen_at);
                    snapshot.sighting_told.push(seen_at);
                }
                if gone {
                    let seat = snapshot
                        .seat_id
                        .iter()
                        .position(|seat| *seat == 1)
                        .expect("seat 1's row");
                    *snapshot
                        .seat_eliminated_at
                        .get_mut(seat)
                        .expect("its column") = 30;
                }
            });
            surface
                .verifier_scope(SeatId::new(0))
                .expect("a scope")
                .known_guns()
                .iter()
                .map(|gun| gun.machine)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            told(StructureKind::Mortar, false),
            [pharmakos_sim::rote::Machine::Structure(
                StructureKind::Mortar
            )],
            "the last gun seen there"
        );
        assert_eq!(told(StructureKind::Generator, false), [], "no gun now");
        assert_eq!(told(StructureKind::Mortar, true), [], "its seat has left");
    }

    /// A match whose seat 0 has a Stake six voxels east of its core and a
    /// whole cable between the two, which the core's Build list lays (S4's
    /// slice 3); the core's and the Stake's beacon ids.
    fn cable_from_seat_zeros_core(
        policy: FogPolicy,
        lay: bool,
    ) -> (
        Surface,
        pharmakos_sim::tables::BeaconId,
        pharmakos_sim::tables::BeaconId,
    ) {
        let ids = std::cell::Cell::new(None);
        let surface = resumed_with(policy, |snapshot, world| {
            let mut world = world.clone();
            let seat = SeatId::new(0);
            let row = (0..world.beacons().ids().len())
                .find(|row| world.beacons().seats().get(*row) == Some(&0))
                .expect("seat 0's core");
            let core = pharmakos_sim::tables::BeaconId::new(
                world.beacons().ids().get(row).copied().expect("a core id"),
            );
            let at = world
                .beacons()
                .positions()
                .get(row)
                .copied()
                .expect("a core place");
            let east = [
                at[0].saturating_add(pharmakos_sim::math::fixed::Fx::from_voxels(6)),
                at[1],
                at[2],
            ];
            let stake = world
                .place_beacon_directly(seat, east, pharmakos_sim::seams::MandateKind::Build, 1)
                .expect("room for a Stake");
            if lay {
                assert!(
                    world.lay_cable_directly(seat, core, stake),
                    "the cable is named"
                );
            }
            // The core's Build list names it too.
            world
                .add_cable_target_directly(core, [0, 1])
                .expect("the core lays the cable");
            // The edits land, and the cable is reported whole, on the tick.
            world
                .step(&mut pharmakos_sim::encoding::Enc::default())
                .expect("the edits settle");
            ids.set(Some((core, stake)));
            *snapshot =
                pharmakos_sim::snapshot::Snapshot::capture(&world).expect("a world between ticks");
        });
        let (core, stake) = ids.get().expect("the fixture ran");
        (surface, core, stake)
    }

    /// The first array named `key` anywhere in `value`.
    fn array_named<'a>(value: &'a Json, key: &str) -> Option<&'a Vec<Json>> {
        match value {
            Json::Object(entries) => entries.iter().find_map(|(name, value)| match value {
                Json::Array(list) if name == key => Some(list),
                _ => array_named(value, key),
            }),
            _ => None,
        }
    }

    /// A playbook that writes a cable target is sealed (decisions-log item
    /// 270): before, the Ledger did not price a cable, so `submit_plan`'s
    /// price door refused every such playbook though it qualified.
    #[test]
    fn a_playbook_that_lays_a_cable_is_sealed() {
        let (mut surface, _, _) = cable_from_seat_zeros_core(FogPolicy::fogged(), false);
        let ours = seat_token(&mut surface, 0);
        let playbook = r#"{"schema_version":{"major":1,"minor":0},"meta":{"title":"Lay","author_kind":"HUMAN"},"kind":"PLAYBOOK","declarative":{"route":[{"label":"lay","interface":{"beacon":{"beacon_id":"b_00"},"rows":[{"add_build_target":{"target":{"blueprint_id":"cable","anchor":{"beacon_anchor":{"beacon_id":"b_00"}},"cable_to":{"beacon_id":"b_01"}}}}]}}]},"fallback":{"hold":{"at":{"beacon_anchor":{"safest":{}}}}}}"#;
        let text = pharmakos_proto::json::write(&Json::String(playbook.to_owned()))
            .trim_end()
            .to_owned();
        let sealed = surface.call(
            Some(&ours),
            &request("submit_plan", &format!(r#"{{"playbook_jsonc":{text}}}"#)),
            &Blind,
        );
        assert_eq!(
            result(&sealed).get("accepted"),
            Some(&Json::Bool(true)),
            "{sealed:?}"
        );
    }

    /// S4's slice 3, cab4: a cable target in `get_beacon`'s detail is named
    /// as it is written, its anchor the near Stake and `cable_to` the far
    /// one, so a removal composed from the detail names it.
    #[test]
    fn a_cable_target_in_a_beacons_detail_names_its_two_stakes() {
        let (mut surface, _, _) = cable_from_seat_zeros_core(FogPolicy::fogged(), true);
        let ours = seat_token(&mut surface, 0);
        let core = result(&surface.call(
            Some(&ours),
            &request("get_beacon", r#"{"beacon_id":"b_00"}"#),
            &Blind,
        ));
        let list = array_named(&core, "build_targets").expect("the core's Build targets");
        assert_eq!(list.len(), 1, "{list:?}");
        let target = list.first().expect("one target");
        let named = |key: &str, inner: Option<&str>| {
            let value = target.get(key)?;
            let value = match inner {
                Some(inner) => value.get(inner)?,
                None => value,
            };
            match value.get("beacon_id") {
                Some(Json::String(id)) => Some(id.clone()),
                _ => None,
            }
        };
        assert_eq!(
            target.get("blueprint_id"),
            Some(&Json::String(String::from("cable")))
        );
        assert_eq!(
            named("anchor", Some("beacon_anchor")).as_deref(),
            Some("b_00"),
            "{target:?}"
        );
        assert_eq!(
            named("cable_to", None).as_deref(),
            Some("b_01"),
            "{target:?}"
        );
        let said = array_named(&core, "build_target_lines")
            .and_then(|list| list.first())
            .cloned();
        assert!(
            matches!(&said, Some(Json::String(line)) if line.contains(r#"to beacon "b_01""#)),
            "the line names the far end, so two cables from one Stake read apart: {said:?}"
        );
    }

    /// S4's slice 3 (decisions-log item 268 (1)): the verifier scope carries
    /// the seat's own cables, each between two of its living Stakes, its run's
    /// ends in the order the sim walks it (from the lower id end), with the
    /// Stakes whose Build list lays it, and no other seat's.
    #[test]
    fn the_verifier_scope_carries_the_seats_own_cables_in_the_order_they_are_walked() {
        let (surface, core, stake) = cable_from_seat_zeros_core(FogPolicy::fogged(), true);
        let ours = surface.verifier_scope(SeatId::new(0)).expect("a scope");
        let [from, to] = if core.raw() <= stake.raw() {
            ["b_00", "b_01"]
        } else {
            ["b_01", "b_00"]
        };
        assert_eq!(ours.cables().len(), 1, "{:?}", ours.cables());
        let cable = ours.cable("b_00", "b_01").expect("the cable");
        assert_eq!((cable.from.as_str(), cable.to.as_str()), (from, to));
        assert!(cable.whole, "laid whole on the tick");
        assert_eq!(cable.laid_by, ["b_00"], "the core's Build list names it");
        let theirs = surface.verifier_scope(SeatId::new(1)).expect("a scope");
        assert!(theirs.cables().is_empty(), "seat 0's cable is not seat 1's");
    }

    /// S3's `lic` (decisions-log item 157 (5)): the verifier scope's licence
    /// half carries the seat's own licences, the grown sphere of a beacon a
    /// finished Spire stands beside, and the beacons a Spire stands at, from
    /// the sim's own tables; another seat's licence and Spire are not in it,
    /// and a base sphere is unset.
    #[test]
    fn the_verifier_scope_carries_the_seats_licence_its_grown_sphere_and_its_spire() {
        use pharmakos_proto::gp::v1::Licence;
        let surface = resumed_with(FogPolicy::fogged(), |snapshot, world| {
            let mut world = world.clone();
            let seat = SeatId::new(0);
            let row = (0..world.beacons().ids().len())
                .find(|row| world.beacons().seats().get(*row) == Some(&0))
                .expect("seat 0's core");
            let core = pharmakos_sim::tables::BeaconId::new(
                world.beacons().ids().get(row).copied().expect("a core id"),
            );
            let at = world
                .beacons()
                .positions()
                .get(row)
                .copied()
                .expect("a core place");
            let beside = [
                at[0].saturating_add(pharmakos_sim::math::fixed::Fx::from_voxels(1)),
                at[1],
                at[2],
            ];
            assert!(world.award_licence_directly(seat, Licence::ResonanceSpire, 1));
            world
                .raise_structure(
                    seat,
                    core,
                    pharmakos_sim::tables::StructureKind::ResonanceSpire,
                    beside,
                )
                .expect("room for a Spire");
            *snapshot =
                pharmakos_sim::snapshot::Snapshot::capture(&world).expect("a world between ticks");
        });
        let ours = surface.verifier_scope(SeatId::new(0)).expect("a scope");
        assert_eq!(ours.licences(), [Licence::ResonanceSpire]);
        let grown = u32::try_from(rules().grown_sphere_radius_voxels()).expect("a radius");
        assert_eq!(
            ours.sphere_radius("b_00").map(core::num::NonZeroU32::get),
            Some(grown)
        );
        assert!(ours.spire_at("b_00"));
        let theirs = surface.verifier_scope(SeatId::new(1)).expect("a scope");
        assert!(
            theirs.licences().is_empty(),
            "seat 0's licence is not seat 1's"
        );
        assert_eq!(
            theirs.sphere_radius("b_00"),
            None,
            "seat 1's core keeps its base"
        );
        assert!(!theirs.spire_at("b_00"));
    }

    /// Seat 0's core with a finished Resonance Spire beside it, in a casual
    /// match, so seat 1 sees the core live: the scene the sphere and licence
    /// reads of S3's `gwr` are pinned on.
    fn spire_at_seat_zeros_core() -> Surface {
        use pharmakos_proto::gp::v1::Licence;
        resumed_with(FogPolicy::casual(), |snapshot, world| {
            let mut world = world.clone();
            let seat = SeatId::new(0);
            let row = (0..world.beacons().ids().len())
                .find(|row| world.beacons().seats().get(*row) == Some(&0))
                .expect("seat 0's core");
            let core = pharmakos_sim::tables::BeaconId::new(
                world.beacons().ids().get(row).copied().expect("a core id"),
            );
            let at = world
                .beacons()
                .positions()
                .get(row)
                .copied()
                .expect("a core place");
            let beside = [
                at[0].saturating_add(pharmakos_sim::math::fixed::Fx::from_voxels(1)),
                at[1],
                at[2],
            ];
            assert!(world.award_licence_directly(seat, Licence::ResonanceSpire, 1));
            world
                .raise_structure(
                    seat,
                    core,
                    pharmakos_sim::tables::StructureKind::ResonanceSpire,
                    beside,
                )
                .expect("room for a Spire");
            *snapshot =
                pharmakos_sim::snapshot::Snapshot::capture(&world).expect("a world between ticks");
        })
    }

    /// S3's plan, E3 (`gwr`): `BeaconSummary.sphere_radius_voxels` is the sim's
    /// one radius function's answer on the seat's own beacons -- the grown
    /// radius beside a finished Spire, the base row elsewhere -- and is never
    /// on another seat's beacon, even one in live vision, because it would
    /// tell whether that beacon's Spire stands.
    #[test]
    fn the_sphere_radius_is_told_on_own_beacons_only() {
        let mut surface = spire_at_seat_zeros_core();
        let grown = rules().grown_sphere_radius_voxels().to_string();
        let base = rules().sphere_radius_voxels().to_string();
        let ours = seat_token(&mut surface, 0);
        let core = result(&surface.call(
            Some(&ours),
            &request("get_beacon", r#"{"beacon_id":"b_00"}"#),
            &Blind,
        ));
        assert_eq!(
            core.get("summary")
                .and_then(|summary| summary.get("sphere_radius_voxels")),
            Some(&Json::Number(grown)),
            "{core:?}"
        );
        let theirs = seat_token(&mut surface, 1);
        let listed = result(&surface.call(Some(&theirs), &request("list_beacons", "{}"), &Blind));
        let Some(Json::Array(beacons)) = listed.get("beacons") else {
            panic!("a listing: {listed:?}");
        };
        let mut own = 0;
        let mut foreign = 0;
        for beacon in beacons {
            let named = |prefix: &str| matches!(beacon.get("beacon_id"), Some(Json::String(id)) if id.starts_with(prefix));
            if named("b_") {
                own += 1;
                assert_eq!(
                    beacon.get("sphere_radius_voxels"),
                    Some(&Json::Number(base.clone())),
                    "{beacon:?}"
                );
            } else {
                foreign += 1;
                assert_eq!(beacon.get("sphere_radius_voxels"), None, "{beacon:?}");
            }
        }
        assert!(own > 0 && foreign > 0, "{listed:?}");
    }

    /// S3's `gwr` (decisions-log item 153 (3)): the briefing tells a seat the
    /// licences it holds, and leaves the field out for a seat that holds none,
    /// in a casual match where it sees the other seat's Spire.
    #[test]
    fn the_briefing_tells_the_seat_its_own_licences() {
        let mut surface = spire_at_seat_zeros_core();
        let ours = seat_token(&mut surface, 0);
        let briefing = result(&surface.call(Some(&ours), &request("get_briefing", "{}"), &Blind));
        assert_eq!(
            briefing.get("licences_held"),
            Some(&Json::Array(vec![Json::String(String::from(
                "resonance_spire"
            ))])),
            "{briefing:?}"
        );
        let theirs = seat_token(&mut surface, 1);
        let briefing = result(&surface.call(Some(&theirs), &request("get_briefing", "{}"), &Blind));
        assert!(briefing.get("prose").is_some(), "{briefing:?}");
        assert_eq!(briefing.get("licences_held"), None, "{briefing:?}");
    }

    /// A world event the sim placed nowhere is refused, never filtered as if it
    /// stood at the origin, where a seat that sees the origin would be told
    /// of it.
    #[test]
    fn a_world_event_with_no_place_is_refused_not_placed_at_the_origin() {
        let mut event = sim_event(pharmakos_sim::events::EventKind::BeaconDestroyed, Some(1));
        event.at = None;
        let refused = Surface::audience_of(&event).expect_err("refused");
        assert_eq!(refused.code(), Code::Internal);
        assert!(
            refused.message().contains("no place"),
            "{}",
            refused.message()
        );
    }

    /// The short-config match's opening Lull, hosted once per test binary: its
    /// frozen snapshot's bytes and its world. The opening Lull is the same in
    /// every call (a seed, a config, nothing played), so [`resumed_with`]
    /// edits a decoded copy of these bytes rather than opening a second host
    /// to make them; the host it resumes is still a fresh one.
    fn opening() -> &'static (Vec<u8>, pharmakos_sim::world::World) {
        static OPENING: std::sync::OnceLock<(Vec<u8>, pharmakos_sim::world::World)> =
            std::sync::OnceLock::new();
        OPENING.get_or_init(|| {
            let mut first = Surface::new(
                "m-0001",
                0x0000_0000_ca5c_aded,
                rules(),
                FogPolicy::fogged(),
                &[SeatId::new(0), SeatId::new(1)],
            )
            .expect("a match id");
            first
                .attach(crate::host::Host::open(&short_config(), None).expect("a match"))
                .expect("attached");
            first.open_lull().expect("the opening Lull");
            let bytes = first.snapshot_bytes().expect("the frozen snapshot");
            let world = first.host().expect("hosted").world().clone();
            (bytes, world)
        })
    }

    /// A fresh match's opening Lull, its frozen snapshot edited by `edit` and
    /// resumed from by a fresh host under `policy`: how a test outside the sim
    /// puts a row the opening map has none of into a hosted world.
    fn resumed_with(
        policy: FogPolicy,
        edit: impl FnOnce(&mut pharmakos_sim::snapshot::Snapshot, &pharmakos_sim::world::World),
    ) -> Surface {
        use pharmakos_sim::snapshot::Snapshot;
        let seats = [SeatId::new(0), SeatId::new(1)];
        let (opening_bytes, opening_world) = opening();
        // Each test edits its own copy of both: the world holds interior-mutable
        // counters, so the shared one is never handed out.
        let world = opening_world.clone();
        let mut snapshot = Snapshot::from_bytes(opening_bytes)
            .expect("the once-built opening Lull snapshot (`opening()`) decodes");
        edit(&mut snapshot, &world);
        let bytes = snapshot.to_bytes().expect("it encodes");
        let mut surface = Surface::new("m-0001", 0x0000_0000_ca5c_aded, rules(), policy, &seats)
            .expect("a match id");
        surface
            .attach(crate::host::Host::open(&short_config(), None).expect("a match"))
            .expect("attached");
        surface
            .host_mut()
            .expect("hosted")
            .resume(&bytes)
            .expect("the edited snapshot resumes");
        surface
            .set_phase_remaining_ms(Ms::new(300_000))
            .expect("a custom match takes a countdown");
        surface.open_lull().expect("the Lull");
        surface
    }

    /// `surface`'s match, resumed by a fresh host from its own frozen snapshot.
    fn resumed_from(policy: FogPolicy, surface: &Surface) -> Surface {
        let bytes = surface.snapshot_bytes().expect("the frozen snapshot");
        resumed_with(policy, |snapshot, _| {
            *snapshot = pharmakos_sim::snapshot::Snapshot::from_bytes(&bytes).expect("it decodes");
        })
    }

    /// Seat 1's core's row in `world`, its id and its place.
    fn seat_one_core(
        world: &pharmakos_sim::world::World,
    ) -> (usize, u32, [pharmakos_sim::math::fixed::Fx; 3]) {
        let beacons = world.beacons();
        let row = (0..beacons.ids().len())
            .find(|row| {
                beacons.seats().get(*row) == Some(&1) && beacons.ordinals().get(*row) == Some(&0)
            })
            .expect("seat 1's core");
        (
            row,
            *beacons.ids().get(row).expect("an id"),
            *beacons.positions().get(row).expect("a place"),
        )
    }

    /// Two structure rows beside seat 1's core: a Generator of seat 1's still
    /// going up, and a ruin, nobody's.
    fn building_and_ruin(
        snapshot: &mut pharmakos_sim::snapshot::Snapshot,
        world: &pharmakos_sim::world::World,
    ) {
        use pharmakos_sim::tables::{BeaconId, StructureKind};
        let (_, core, at) = seat_one_core(world);
        for (offset, seat, home, building, ruined_at) in [
            (3_i16, 1_u8, core, 1_u8, pharmakos_sim::tables::NOT_RUINED),
            (-3, SeatId::NEUTRAL.raw(), BeaconId::NONE.raw(), 0, 0),
        ] {
            let row = u32::try_from(snapshot.structure_id.len()).expect("a row");
            snapshot.structure_id.push(row);
            snapshot.structure_seat.push(seat);
            snapshot.structure_kind.push(StructureKind::Generator.id());
            let [x, y, z] = at;
            let x = x
                .checked_add(pharmakos_sim::math::fixed::Fx::from_voxels(offset))
                .expect("on the map");
            snapshot
                .structure_pos
                .extend([x, y, z].map(pharmakos_sim::math::fixed::Fx::raw));
            snapshot.structure_hp.push(40);
            snapshot.structure_home.push(home);
            snapshot.structure_building.push(building);
            snapshot.structure_rotation.push(0);
            snapshot.structure_ruined_at.push(ruined_at);
            snapshot.structure_free.push(0);
            snapshot.structure_stripped.push(0);
            // S2's `fire` (snapshot version 11): the combat memory, ready and
            // attacked by nobody.
            snapshot.structure_ready_at.push(0);
            snapshot
                .structure_attacker
                .push(pharmakos_sim::tables::NO_ATTACKER);
            snapshot
                .structure_attacked_at
                .push(pharmakos_sim::tables::NEVER_ATTACKED);
            snapshot
                .structure_engaged
                .push(pharmakos_sim::tables::NO_ATTACKER);
        }
    }

    /// The structures one seat's keyframe lists.
    fn structures_seen(surface: &mut Surface, seat: u8) -> Vec<Json> {
        let token = seat_token(surface, seat);
        let vision = crate::host::LiveVision::of(surface.host().expect("hosted").world());
        let page = result(&surface.call(Some(&token), &request("get_view", "{}"), &vision));
        assert_eq!(page.get("complete"), Some(&Json::Bool(true)), "one page");
        match page.get("entities") {
            Some(Json::Array(entities)) => entities
                .iter()
                .filter(|entity| {
                    entity.get("kind") == Some(&Json::String(String::from("structure")))
                })
                .cloned()
                .collect(),
            other => panic!("entities: {other:?}"),
        }
    }

    /// Ruling R2 on #128's reviews (S1): decision 5 shows exact HP on an enemy
    /// structure in live vision, one still going up included, as
    /// `ViewEntity.hp`'s comment says. Seat 0 sees it in a casual match; in a
    /// fogged one it is out of sight and absent, so nothing of it shows; and
    /// seat 1 sees its own, hit points and all.
    #[test]
    fn an_enemy_structure_going_up_shows_its_hp_in_live_vision() {
        let mut casual = resumed_with(FogPolicy::casual(), building_and_ruin);
        let theirs = structures_seen(&mut casual, 0);
        let building = theirs
            .iter()
            .find(|entity| entity.get("owner") == Some(&Json::String(String::from("seat.1"))))
            .expect("seat 1's Generator, in sight");
        assert_eq!(building.get("hp"), Some(&Json::Number(String::from("40"))));
        assert!(building.get("max_hp").is_some());

        let mut fogged = resumed_with(FogPolicy::fogged(), building_and_ruin);
        assert!(
            structures_seen(&mut fogged, 0).is_empty(),
            "out of sight it is not listed, so no HP of it shows"
        );
        let own = structures_seen(&mut fogged, 1);
        let mine = own
            .iter()
            .find(|entity| entity.get("owner") == Some(&Json::String(String::from("seat.1"))))
            .expect("its own Generator");
        assert_eq!(mine.get("hp"), Some(&Json::Number(String::from("40"))));
    }

    /// A vision that sees only a thing of exactly one height, anywhere.
    struct AtTop(pharmakos_sim::sight::rows::Height);

    impl crate::fog::Vision for AtTop {
        fn sees(
            &self,
            _seat: SeatId,
            _at: &pharmakos_proto::gp::v1::Voxel,
            top: pharmakos_sim::sight::rows::Height,
        ) -> bool {
            top == self.0
        }

        fn ground_shown_from(&self, _seat: SeatId, _x: i32, _y: i32) -> Option<i32> {
            None
        }
    }

    /// M7's `sense1a`: the view asks the fog filter of a Stake at the Stake's
    /// own height (`top_height_voxels`, three on the beacon row, where a unit
    /// or an unarmed structure stands one high), so a line that reaches a
    /// Stake's top and not its foot shows it: seat 1's core is listed to seat
    /// 0 by a vision that sees only things the beacon row's height, and not
    /// by one that sees only things a place's.
    #[test]
    fn the_view_draws_a_stake_to_its_own_top() {
        let tall = rules().beacon_row().heights.top;
        assert_ne!(
            tall,
            pharmakos_sim::sight::rows::Height::PLACE,
            "a test of two heights"
        );
        let mut fogged = resumed_with(FogPolicy::fogged(), |_, _| {});
        let mut their_stakes = |vision: &AtTop| -> usize {
            let token = seat_token(&mut fogged, 0);
            let page = result(&fogged.call(Some(&token), &request("get_view", "{}"), vision));
            match page.get("entities") {
                Some(Json::Array(entities)) => entities
                    .iter()
                    .filter(|entity| {
                        entity.get("kind") == Some(&Json::String(String::from("beacon")))
                            && entity.get("owner") == Some(&Json::String(String::from("seat.1")))
                    })
                    .count(),
                other => panic!("entities: {other:?}"),
            }
        };
        assert_eq!(their_stakes(&AtTop(tall)), 1, "seen at its own top");
        assert_eq!(
            their_stakes(&AtTop(pharmakos_sim::sight::rows::Height::PLACE)),
            0,
            "and not by a line to its foot"
        );
    }

    // -----------------------------------------------------------------------
    // SHELL, WRECK and RUIN on the view (`ViewEntity.Kind` 4 to 6)
    // -----------------------------------------------------------------------

    /// Every entity one seat's keyframe lists of `kind`, spelt as the wire
    /// spells it (`shell`, `wreck`, `ruin`).
    fn seen_of(surface: &mut Surface, seat: u8, kind: &str) -> Vec<Json> {
        let token = seat_token(surface, seat);
        let vision = crate::host::LiveVision::of(surface.host().expect("hosted").world());
        let page = result(&surface.call(Some(&token), &request("get_view", "{}"), &vision));
        assert_eq!(page.get("complete"), Some(&Json::Bool(true)), "one page");
        match page.get("entities") {
            Some(Json::Array(entities)) => entities
                .iter()
                .filter(|entity| entity.get("kind") == Some(&Json::String(kind.to_owned())))
                .cloned()
                .collect(),
            other => panic!("entities: {other:?}"),
        }
    }

    // -----------------------------------------------------------------------
    // CABLE and marks on the view (S4's slice 3, cab4)
    // -----------------------------------------------------------------------

    /// A seat's own cable is listed to it, its two Stakes in the order the
    /// sim walks the run, whole, with no cut; another seat is never shown
    /// it, even where it sees both Stakes.
    #[test]
    fn a_cable_is_listed_to_its_own_seat_alone() {
        let (mut surface, core, stake) = cable_from_seat_zeros_core(FogPolicy::casual(), true);
        let ours = seen_of(&mut surface, 0, "cable");
        assert_eq!(ours.len(), 1, "{ours:?}");
        let cable = ours.first().expect("one cable");
        let ends = if core.raw() <= stake.raw() {
            ["b_00", "b_01"]
        } else {
            ["b_01", "b_00"]
        };
        assert_eq!(
            cable.get("cable_ends"),
            Some(&Json::Array(
                ends.iter()
                    .map(|end| Json::String((*end).to_owned()))
                    .collect()
            )),
            "{cable:?}"
        );
        assert_eq!(cable.get("whole"), Some(&Json::Bool(true)));
        assert_eq!(cable.get("cut_at"), None, "a whole cable has no cut");
        assert_eq!(
            cable.get("owner"),
            Some(&Json::String(String::from("seat.0")))
        );
        assert_eq!(cable.get("id"), Some(&Json::String(String::from("c_1"))));
        assert_eq!(
            cable.get("title"),
            Some(&Json::String(String::from("Cable")))
        );
        assert!(
            seen_of(&mut surface, 1, "cable").is_empty(),
            "seat 0's cable is never seat 1's to see"
        );
        assert_eq!(
            spectated_of(&mut surface, true, "cable").len(),
            1,
            "a spectator with no fog sees every cable"
        );
        assert!(
            spectated_of(&mut surface, false, "cable").is_empty(),
            "a spectator with fog sees none"
        );
    }

    /// Every entity a spectator's keyframe lists of `kind`, with or without
    /// `spectate.nofog`.
    fn spectated_of(surface: &mut Surface, nofog: bool, kind: &str) -> Vec<Json> {
        let mut scopes = ScopeSet::of(&[Scope::Observe, Scope::Docs]);
        if nofog {
            scopes = scopes.with(Scope::SpectateNofog);
        }
        let (token, _) = surface
            .tokens()
            .mint(Subject::Spectator, "m-0001", scopes, Tick::ZERO)
            .expect("minted");
        let vision = crate::host::LiveVision::of(surface.host().expect("hosted").world());
        let page = result(&surface.call(Some(&token), &request("get_view", "{}"), &vision));
        match page.get("entities") {
            Some(Json::Array(entities)) => entities
                .iter()
                .filter(|entity| entity.get("kind") == Some(&Json::String(kind.to_owned())))
                .cloned()
                .collect(),
            other => panic!("entities: {other:?}"),
        }
    }

    /// A cable that is not whole says where its run is first missing it, on
    /// a column of the run between the two Stakes.
    #[test]
    fn a_cable_not_yet_laid_says_where_it_is_first_missing() {
        let (mut surface, _, _) = cable_from_seat_zeros_core(FogPolicy::fogged(), false);
        let ours = seen_of(&mut surface, 0, "cable");
        let cable = ours.first().expect("the named cable");
        assert_eq!(cable.get("whole"), Some(&Json::Bool(false)), "{cable:?}");
        let world = surface.host().expect("hosted").world();
        let core = core_at(world, 0);
        let column = |field: &str| match cable.get("cut_at").and_then(|at| at.get(field)) {
            Some(Json::Number(n)) => n.parse::<i32>().expect("a whole number"),
            other => panic!("cut_at.{field}: {other:?}"),
        };
        let core_x = core[0] >> 16;
        assert_eq!(column("y"), core[1] >> 16, "the run lies east of the core");
        assert_eq!(
            column("z"),
            core[2] >> 16,
            "at the first end's height, which tells nothing of the ground"
        );
        assert!(
            column("x") > core_x && column("x") < core_x + 6,
            "between the two Stakes: {cable:?}"
        );
    }

    /// A cable that was whole and then cut, as seat 0 holds it (decisions-log
    /// item 288): seat 0's cable east of its core, laid whole, then one of its
    /// voxels dug out by seat 1, and the tick that reads the cut.
    fn cut_cable_from_seat_zeros_core() -> Surface {
        resumed_with(FogPolicy::fogged(), |snapshot, world| {
            let mut world = world.clone();
            let seat = SeatId::new(0);
            let row = (0..world.beacons().ids().len())
                .find(|row| world.beacons().seats().get(*row) == Some(&0))
                .expect("seat 0's core");
            let core = pharmakos_sim::tables::BeaconId::new(
                world.beacons().ids().get(row).copied().expect("a core id"),
            );
            let at = world
                .beacons()
                .positions()
                .get(row)
                .copied()
                .expect("a core place");
            let east = [
                at[0].saturating_add(pharmakos_sim::math::fixed::Fx::from_voxels(6)),
                at[1],
                at[2],
            ];
            let stake = world
                .place_beacon_directly(seat, east, pharmakos_sim::seams::MandateKind::Build, 1)
                .expect("room for a Stake");
            assert!(
                world.lay_cable_directly(seat, core, stake),
                "the cable is named"
            );
            let mut enc = pharmakos_sim::encoding::Enc::default();
            world.step(&mut enc).expect("the cable is laid");
            world.step(&mut enc).expect("and read whole");
            assert!(world.is_cable_whole(0), "whole before the cut");
            let [core_x, y] = pharmakos_sim::targeting::column_of(at);
            let x = core_x.saturating_add(3);
            let voxel = (-64..256)
                .rev()
                .map(|z| [x, y, z])
                .find(|voxel| {
                    world
                        .voxels()
                        .get(*voxel)
                        .and_then(pharmakos_sim::voxels::Material::cable_of)
                        == Some(seat)
                })
                .expect("a voxel of the cable in the run's middle column");
            world
                .request_voxel_edit(pharmakos_sim::voxels::VoxelEdit::Set {
                    at: voxel,
                    material: pharmakos_sim::voxels::Material::AIR,
                    by: Some(SeatId::new(1)),
                })
                .expect("the dig is filed");
            world.step(&mut enc).expect("the dig lands");
            world.step(&mut enc).expect("and the cut is read");
            assert!(!world.is_cable_whole(0), "cut");
            *snapshot =
                pharmakos_sim::snapshot::Snapshot::capture(&world).expect("a world between ticks");
        })
    }

    /// A cut out of the seat's sight is told only as its link going down:
    /// the cable is not whole and carries no `cut_at`. Where the seat sees
    /// the cut's column, it is told where (decisions-log item 288).
    #[test]
    fn a_cut_out_of_sight_is_told_only_as_its_link_going_down() {
        let mut surface = cut_cable_from_seat_zeros_core();
        let token = seat_token(&mut surface, 0);
        let blind = crate::fog::KnownVoxels::default();
        let page = result(&surface.call(Some(&token), &request("get_view", "{}"), &blind));
        let cable = match page.get("entities") {
            Some(Json::Array(entities)) => entities
                .iter()
                .find(|entity| entity.get("kind") == Some(&Json::String(String::from("cable"))))
                .cloned()
                .expect("seat 0's cable, listed out of sight"),
            other => panic!("entities: {other:?}"),
        };
        assert_eq!(
            cable.get("whole"),
            Some(&Json::Bool(false)),
            "the link is down"
        );
        assert_eq!(
            cable.get("cut_at"),
            None,
            "and nothing says where: {cable:?}"
        );
        let seen = seen_of(&mut surface, 0, "cable");
        let cable = seen.first().expect("seat 0's cable");
        assert_eq!(cable.get("whole"), Some(&Json::Bool(false)));
        assert!(
            cable.get("cut_at").is_some(),
            "in sight of its core, the cut is told where: {cable:?}"
        );
    }

    /// Where nobody's sensors reach, a spectator with no fog and a seat whose
    /// fog is lifted are still told where a cable is cut, as they are told
    /// every other place (decisions-log item 288).
    #[test]
    fn a_cut_is_told_where_the_fog_does_not_apply() {
        let blind = crate::fog::KnownVoxels::default();
        let cable_in = |page: &Json| match page.get("entities") {
            Some(Json::Array(entities)) => entities
                .iter()
                .find(|entity| entity.get("kind") == Some(&Json::String(String::from("cable"))))
                .cloned()
                .expect("the cable"),
            other => panic!("entities: {other:?}"),
        };
        let mut surface = cut_cable_from_seat_zeros_core();
        let (spectator, _) = surface
            .tokens()
            .mint(
                Subject::Spectator,
                "m-0001",
                ScopeSet::of(&[Scope::Observe, Scope::Docs]).with(Scope::SpectateNofog),
                Tick::ZERO,
            )
            .expect("minted");
        let page = result(&surface.call(Some(&spectator), &request("get_view", "{}"), &blind));
        assert!(
            cable_in(&page).get("cut_at").is_some(),
            "a no-fog spectator"
        );
        let mut lifted = cut_cable_from_seat_zeros_core();
        lifted.fog.eliminate(SeatId::new(0));
        let token = seat_token(&mut lifted, 0);
        let page = result(&lifted.call(Some(&token), &request("get_view", "{}"), &blind));
        assert!(
            cable_in(&page).get("cut_at").is_some(),
            "a seat whose fog is lifted"
        );
    }

    /// A cable never yet whole tells where it is first missing only where the
    /// viewer sees that column, as a cut cable does: an enemy's dig behind
    /// the laying would otherwise be told out of sight (item 288).
    #[test]
    fn a_cable_not_yet_laid_tells_its_gap_only_in_sight() {
        let (mut surface, _, _) = cable_from_seat_zeros_core(FogPolicy::fogged(), false);
        let token = seat_token(&mut surface, 0);
        let blind = crate::fog::KnownVoxels::default();
        let page = result(&surface.call(Some(&token), &request("get_view", "{}"), &blind));
        let cable = match page.get("entities") {
            Some(Json::Array(entities)) => entities
                .iter()
                .find(|entity| entity.get("kind") == Some(&Json::String(String::from("cable"))))
                .cloned()
                .expect("the named cable"),
            other => panic!("entities: {other:?}"),
        };
        assert_eq!(cable.get("whole"), Some(&Json::Bool(false)));
        assert_eq!(cable.get("cut_at"), None, "{cable:?}");
    }

    /// A feed line's words follow what its seat may be told (item 288): a cut
    /// the seat saw names its cause, one out of sight only the link going
    /// down; the second Survey refresh of a seat's tick is not a line of its
    /// own; a killing shot is said as its firer saw it.
    #[test]
    fn a_lines_words_follow_what_its_seat_saw() {
        use pharmakos_sim::events::{CableCutValue, CutCause, Event as SimEvent, EventKind};
        let far =
            pharmakos_sim::knowledge::AssetId::of_beacon(pharmakos_sim::tables::BeaconId::new(9))
                .expect("a beacon's asset id");
        let event = |kind, value| SimEvent {
            tick: Tick::new(9),
            seq: 0,
            kind,
            seat: Some(SeatId::new(0)),
            subject: None,
            at: None,
            value,
            told_at: None,
            knower: None,
        };
        let cut = event(
            EventKind::CableCut,
            CableCutValue {
                far,
                cause: Some(CutCause::OwnDig),
            }
            .value(),
        );
        let mut said = Vec::new();
        let unseen = crate::strings::ShotSight::Unseen;
        assert_eq!(
            super::line_text(&cut, &[], &mut said, unseen, true, None).as_deref(),
            Some("A cable of seat 0 was cut by its own seat's drones digging.")
        );
        assert_eq!(
            super::line_text(&cut, &[], &mut said, unseen, false, None).as_deref(),
            Some(
                "A cable of seat 0 no longer joins its two Stakes: that link of its network is down."
            )
        );
        let refresh = event(EventKind::SightingRefreshed, 300);
        let refreshed = [super::Refreshes {
            seat: SeatId::new(0),
            count: 2,
            oldest_ms: 300,
            longest_carried_ms: 90_000,
            by_scouts: true,
        }];
        let times = super::report_times(&refresh, &refreshed, Ms::new(310_000)).expect("a report");
        assert_eq!(
            super::line_text(&refresh, &refreshed, &mut said, unseen, false, times).as_deref(),
            Some(
                "Survey scouts of seat 0 refreshed 2 sightings, the oldest 300 ms old. Reported \
                 at 5:10, the first seen at 3:40."
            )
        );
        assert_eq!(
            super::line_text(&refresh, &refreshed, &mut said, unseen, false, times),
            None,
            "the first refresh stands for the rest"
        );
        // A hit that waited for its set's next beat is not told as one of now.
        let line = pharmakos_sim::events::NewsLine {
            detail: 2,
            carried_ms: 90_000,
        };
        let report = event(EventKind::ReportTaken, line.value());
        let times = super::report_times(&report, &[], Ms::new(310_000)).expect("a report");
        let text = super::line_text(&report, &[], &mut said, unseen, false, times);
        assert!(
            text.as_deref()
                .is_some_and(|text| text.ends_with("was hit. Reported at 5:10, seen at 3:40.")),
            "{text:?}"
        );
        let shot = event(EventKind::KillingShot, 0);
        assert_eq!(
            super::line_text(&shot, &[], &mut said, unseen, true, None),
            Some(crate::strings::killing_shot_line(&shot, unseen))
        );
    }

    /// A unit a seat's machine marked names that Stake to the seat, and to
    /// nobody else.
    #[test]
    fn a_marked_unit_names_its_marking_stake_to_that_seat_alone() {
        let surface = resumed_with(FogPolicy::casual(), |snapshot, world| {
            let mut world = world.clone();
            let theirs = world
                .commander_of(SeatId::new(1))
                .expect("seat 1's commander");
            let row = (0..world.beacons().ids().len())
                .find(|row| world.beacons().seats().get(*row) == Some(&0))
                .expect("seat 0's core");
            let core = pharmakos_sim::tables::BeaconId::new(
                world.beacons().ids().get(row).copied().expect("a core id"),
            );
            assert!(world.post_mark_directly(SeatId::new(0), theirs.raw(), core));
            *snapshot =
                pharmakos_sim::snapshot::Snapshot::capture(&world).expect("a world between ticks");
        });
        let mut surface = surface;
        let marked = |surface: &mut Surface, seat: u8| -> Vec<Json> {
            seen_of(surface, seat, "unit")
                .into_iter()
                .filter(|unit| unit.get("marked_by").is_some())
                .collect()
        };
        let ours = marked(&mut surface, 0);
        assert_eq!(ours.len(), 1, "{ours:?}");
        let unit = ours.first().expect("the marked commander");
        assert_eq!(
            unit.get("owner"),
            Some(&Json::String(String::from("seat.1")))
        );
        assert_eq!(
            unit.get("marked_by"),
            Some(&Json::Array(vec![Json::String(String::from("b_00"))]))
        );
        assert!(
            marked(&mut surface, 1).is_empty(),
            "seat 0's marks are never seat 1's to see"
        );
        let spectated = |surface: &mut Surface, nofog: bool| -> usize {
            spectated_of(surface, nofog, "unit")
                .iter()
                .filter(|unit| unit.get("marked_by").is_some())
                .count()
        };
        assert_eq!(spectated(&mut surface, true), 1, "no fog: every mark");
        assert_eq!(spectated(&mut surface, false), 0, "fog: none");
        assert_eq!(unit.get("unconfirmed"), None, "a trusted Stake's mark");
    }

    /// M6's `tamp4a`: a contact every Stake that marked it is in doubt is
    /// told unconfirmed, to the seat whose marks they are and a spectator with
    /// no fog; one a trusted Stake marked as well is not.
    #[test]
    fn a_contact_only_stakes_in_doubt_marked_is_unconfirmed() {
        for trusted in [false, true] {
            let mut surface = resumed_with(FogPolicy::casual(), |snapshot, world| {
                let mut world = world.clone();
                let ours = SeatId::new(0);
                let theirs = world
                    .commander_of(SeatId::new(1))
                    .expect("seat 1's commander");
                let row = (0..world.beacons().ids().len())
                    .find(|row| world.beacons().seats().get(*row) == Some(&0))
                    .expect("seat 0's core");
                let core = pharmakos_sim::tables::BeaconId::new(
                    world.beacons().ids().get(row).copied().expect("a core id"),
                );
                let at = crate::view::voxel_of(
                    *world.beacons().positions().get(row).expect("its place"),
                );
                let beside = world.standing_point([at.x + 14, at.y, 0]);
                let second = world
                    .place_beacon_directly(
                        ours,
                        beside,
                        pharmakos_sim::seams::MandateKind::None,
                        pharmakos_sim::tables::PRIORITY_NORMAL,
                    )
                    .expect("a second Stake");
                assert!(world.doubt_directly(core), "a live Stake falls in doubt");
                assert!(world.post_mark_directly(ours, theirs.raw(), core));
                if trusted {
                    assert!(world.post_mark_directly(ours, theirs.raw(), second));
                }
                *snapshot = pharmakos_sim::snapshot::Snapshot::capture(&world)
                    .expect("a world between ticks");
            });
            let expected = (!trusted).then_some(Json::Bool(true));
            let units: Vec<Json> = seen_of(&mut surface, 0, "unit")
                .into_iter()
                .chain(spectated_of(&mut surface, true, "unit"))
                .filter(|unit| unit.get("marked_by").is_some())
                .collect();
            assert_eq!(units.len(), 2, "{units:?}");
            for unit in &units {
                assert_eq!(unit.get("unconfirmed"), expected.as_ref(), "{unit:?}");
            }
            assert!(with_member(&mut surface, 1, "unconfirmed").is_empty());
        }
    }

    /// The core of `seat` in `world`: its place, raw.
    fn core_at(world: &pharmakos_sim::world::World, seat: u8) -> [i32; 3] {
        let beacons = world.beacons();
        let row = (0..beacons.ids().len())
            .find(|row| {
                beacons.seats().get(*row) == Some(&seat) && beacons.ordinals().get(*row) == Some(&0)
            })
            .expect("a core");
        beacons
            .positions()
            .get(row)
            .expect("a place")
            .map(pharmakos_sim::math::fixed::Fx::raw)
    }

    /// Two mortar shells of seat 1's in flight, from one mortar, fired on the
    /// snapshot's tick and landing two ticks later, so one tick into the Push
    /// each is at the midpoint of its flight: one flying through the point above seat 0's core, in seat 0's
    /// sight, towards seat 1's core, out of it; and one flying through the
    /// point above seat 1's core, out of seat 0's sight, towards seat 0's
    /// core, in it. Each is launched from the mirror of its aim through that
    /// midpoint. One firer and one landing tick, so only the aim tells them
    /// apart (#133's reviews).
    fn crossing_shells(
        snapshot: &mut pharmakos_sim::snapshot::Snapshot,
        world: &pharmakos_sim::world::World,
    ) {
        use pharmakos_sim::knowledge::AssetId;
        use pharmakos_sim::tables::{Armament, StructureId, StructureKind};
        let weapon = Armament::Structure(StructureKind::Mortar).id();
        let firer = AssetId::of_structure(StructureId::new(0))
            .expect("an asset")
            .raw();
        let above = |seat: u8| {
            let [x, y, z] = core_at(world, seat);
            [x, y.saturating_add(3 << 16), z]
        };
        let now = snapshot.tick;
        for (through, to) in [(0_u8, 1_u8), (1, 0)] {
            let (mid, aim) = (above(through), above(to));
            let launch: Vec<i32> = mid
                .iter()
                .zip(aim)
                .map(|(m, a)| {
                    m.checked_mul(2)
                        .and_then(|m| m.checked_sub(a))
                        .expect("a launch")
                })
                .collect();
            snapshot.shell_launch.extend(launch);
            snapshot.shell_aim.extend(aim);
            snapshot.shell_fired_at.push(now);
            snapshot.shell_lands_at.push(now.saturating_add(2));
            snapshot.shell_seat.push(1);
            snapshot.shell_firer.push(firer);
            snapshot.shell_weapon.push(weapon);
        }
    }

    /// The `at` of a view entity, as a voxel.
    fn at_of(entity: &Json) -> pharmakos_proto::gp::v1::Voxel {
        let axis = |name: &str| match entity.get("at").and_then(|at| at.get(name)) {
            Some(Json::Number(n)) => n.parse::<i32>().expect("an axis"),
            other => panic!("an axis {name}: {other:?}"),
        };
        pharmakos_proto::gp::v1::Voxel {
            x: axis("x"),
            y: axis("y"),
            z: axis("z"),
        }
    }

    /// `ViewEntity.Kind.SHELL` (decisions-log item 148 (3) (h)): a shell in
    /// flight is drawn at the sim's in-flight point
    /// (`ShellTable::position_at` at the world's tick), strictly between its
    /// launch and its aim and never at its aim, with its firer's seat as owner
    /// and no hit points. The firing seat sees both of its shells in flight
    /// under two distinct `p_N` handles. Seat 0 is sent the one whose current
    /// point its live vision covers, and not the one aimed into its sight but
    /// still out of it. A casual match, which hides nothing, sends both to
    /// every seat.
    #[test]
    fn a_shell_is_drawn_in_flight_where_the_seat_sees_it() {
        let mut surface = resumed_with(FogPolicy::fogged(), crossing_shells);
        assert!(surface.begin_push().expect("the Push begins"));
        assert!(surface.step().expect("a tick").is_some(), "one tick in");
        let world = surface.host().expect("hosted").world();
        let tick = world.tick().raw();
        let shells = world.shells();
        assert_eq!(shells.len(), 2, "two rows held");
        let flying: Vec<pharmakos_proto::gp::v1::Voxel> = (0..2)
            .map(|row| {
                let now = shells.position_at(row, tick).expect("a position");
                let launch = *shells.launches().get(row).expect("a launch");
                let aim = *shells.aims().get(row).expect("an aim");
                assert!(now != launch && now != aim, "row {row} is mid-flight");
                assert!(
                    launch
                        .iter()
                        .zip(&now)
                        .zip(&aim)
                        .all(|((a, b), c)| { (a <= b && b <= c) || (c <= b && b <= a) }),
                    "row {row} is between its launch and its aim"
                );
                crate::view::voxel_of(now)
            })
            .collect();
        let aims: Vec<pharmakos_proto::gp::v1::Voxel> = (0..2)
            .map(|row| crate::view::voxel_of(*shells.aims().get(row).expect("an aim")))
            .collect();
        let own = seen_of(&mut surface, 1, "shell");
        assert_eq!(
            own.len(),
            2,
            "the firing seat sees its two in flight: {own:?}"
        );
        let mut ids: Vec<String> = Vec::new();
        for ((shell, at), aim) in own.iter().zip(&flying).zip(&aims) {
            assert_eq!(
                shell.get("owner"),
                Some(&Json::String(String::from("seat.1")))
            );
            assert!(shell.get("hp").is_none() && shell.get("max_hp").is_none());
            assert_eq!(shell.get("subtype"), Some(&Json::String(String::new())));
            assert_eq!(&at_of(shell), at, "drawn at the sim's point");
            assert_ne!(&at_of(shell), aim, "never at its aim point");
            match shell.get("id") {
                Some(Json::String(id)) if id.starts_with("p_") => ids.push(id.clone()),
                other => panic!("a shell handle: {other:?}"),
            }
        }
        ids.dedup();
        assert_eq!(
            ids.len(),
            2,
            "one firer, one landing tick, two shells, two ids"
        );
        let enemy = seen_of(&mut surface, 0, "shell");
        assert_eq!(
            enemy.len(),
            1,
            "seat 0 sees only the shell now in its sight: {enemy:?}"
        );
        assert_eq!(enemy.first().map(at_of), flying.first().copied());
        let mut casual = resumed_with(FogPolicy::casual(), crossing_shells);
        assert!(casual.begin_push().expect("the Push begins"));
        assert!(casual.step().expect("a tick").is_some(), "one tick in");
        assert_eq!(
            seen_of(&mut casual, 0, "shell").len(),
            2,
            "nothing is hidden"
        );
    }

    /// A wreck beside seat 0's core, out of seat 1's sight.
    fn a_wreck(
        snapshot: &mut pharmakos_sim::snapshot::Snapshot,
        world: &pharmakos_sim::world::World,
    ) {
        let [x, y, z] = core_at(world, 0);
        let row = u32::try_from(snapshot.wreck_id.len()).expect("a row");
        snapshot.wreck_id.push(row);
        snapshot.wreck_pos.extend([x.saturating_add(3 << 16), y, z]);
        snapshot.wreck_salvage.push(10);
        snapshot.wreck_free.push(0);
        snapshot.wreck_left_at.push(0);
    }

    /// `ViewEntity.Kind.WRECK`: nobody's, no hit points, shown only where a
    /// seat's live vision reaches it.
    #[test]
    fn a_wreck_is_nobodys_and_shown_where_it_is_seen() {
        let mut surface = resumed_with(FogPolicy::fogged(), a_wreck);
        let seen = seen_of(&mut surface, 0, "wreck");
        assert_eq!(seen.len(), 1, "{seen:?}");
        let wreck = seen.first().expect("the wreck");
        assert_eq!(wreck.get("owner"), Some(&Json::String(String::new())));
        assert!(wreck.get("hp").is_none() && wreck.get("max_hp").is_none());
        assert!(
            matches!(wreck.get("id"), Some(Json::String(id)) if id.starts_with("w_")),
            "{wreck:?}"
        );
        assert!(
            seen_of(&mut surface, 1, "wreck").is_empty(),
            "out of seat 1's sight, it is not sent"
        );
    }

    /// `ViewEntity.Kind.RUIN`: a ruined structure is listed as a ruin, not a
    /// structure, nobody's, with no hit points and the subtype it was.
    #[test]
    fn a_ruin_is_listed_as_a_ruin_not_a_structure() {
        let mut casual = resumed_with(FogPolicy::casual(), building_and_ruin);
        let ruins = seen_of(&mut casual, 0, "ruin");
        assert_eq!(ruins.len(), 1, "{ruins:?}");
        let ruin = ruins.first().expect("the ruin");
        assert_eq!(ruin.get("owner"), Some(&Json::String(String::new())));
        assert_eq!(
            ruin.get("subtype"),
            Some(&Json::String(String::from("generator")))
        );
        assert!(ruin.get("hp").is_none());
        assert!(
            seen_of(&mut casual, 0, "structure")
                .iter()
                .all(|structure| structure.get("owner") != Some(&Json::String(String::new()))),
            "no ruin is listed as a structure"
        );
    }

    /// C10 (1 of 5): a gone `b_NN` is told at the seat's lowest-ordinal living
    /// beacon, its core while the core stands; a seat with no living beacon
    /// is told none of its gone names.
    #[test]
    fn a_gone_beacon_is_told_at_the_seats_lowest_living_beacon() {
        // Seat 0 has placed two beacons, and the second is gone.
        let placed = |snapshot: &mut pharmakos_sim::snapshot::Snapshot,
                      _: &pharmakos_sim::world::World| {
            if let Some(slot) = snapshot.seat_placed.first_mut() {
                *slot = 2;
            }
        };
        let surface = resumed_with(FogPolicy::fogged(), placed);
        let scope = surface.verifier_scope(SeatId::new(0)).expect("a scope");
        let core = scope.beacon("b_00").expect("the core").at;
        assert_eq!(
            scope.beacon("b_01").map(|gone| gone.at),
            Some(core),
            "told at the core"
        );

        // And with the core's hit points gone too, nothing stands to tell it at.
        let dead = |snapshot: &mut pharmakos_sim::snapshot::Snapshot,
                    world: &pharmakos_sim::world::World| {
            placed(snapshot, world);
            let row = (0..snapshot.beacon_seat.len())
                .find(|row| snapshot.beacon_seat.get(*row) == Some(&0))
                .expect("seat 0's core");
            if let Some(hp) = snapshot.beacon_hp.get_mut(row) {
                *hp = 0;
            }
            // A Stake that does not stand is of no group.
            if let Some(holder) = snapshot.pictures.group_of.get_mut(row) {
                *holder = pharmakos_sim::picture::NO_HOLDER;
            }
        };
        let surface = resumed_with(FogPolicy::fogged(), dead);
        let scope = surface.verifier_scope(SeatId::new(0)).expect("a scope");
        assert!(
            scope.beacon("b_01").is_none(),
            "no living beacon, no gone name"
        );
    }

    /// C10 (2 of 5): a negative `limit` counts no page, and is refused.
    #[test]
    fn a_negative_limit_is_refused_not_read_as_the_budget() {
        let mut surface = hosted();
        let token = seat_token(&mut surface, 0);
        for method in ["list_beacons", "get_events"] {
            let refused = surface.call(Some(&token), &request(method, r#"{"limit":-1}"#), &Blind);
            assert_eq!(code(&refused), "INVALID_ARGUMENT", "{method}: {refused:?}");
        }
    }

    /// C10 (3 of 5): an announce line with no fourth field is not one this
    /// host wrote, and is refused rather than read as "no human seat".
    #[test]
    fn an_announce_line_with_no_seat_field_is_refused() {
        assert!(crate::serve::Announce::parse("9500\tm-0001\tadmin-token\t-\n").is_ok());
        let refused =
            crate::serve::Announce::parse("9500\tm-0001\tadmin-token\n").expect_err("refused");
        assert_eq!(refused.code(), Code::InvalidArgument);
    }

    /// R1 on #128's reviews: a seat's `e_NN` names, and every report that
    /// spells them, do not depend on how often a client polled during the
    /// Push. Two matches play the same round 1; one polls `get_view` and
    /// `list_beacons` on every tick, the other never looks; round 2's names
    /// and `report_hash` agree.
    #[test]
    fn names_and_reports_do_not_depend_on_polling() {
        let play = |poll: bool| {
            let seats = [SeatId::new(0), SeatId::new(1)];
            let mut surface = Surface::new(
                "m-0001",
                0x0000_0000_ca5c_aded,
                rules(),
                FogPolicy::casual(),
                &seats,
            )
            .expect("a match id");
            surface
                .attach(crate::host::Host::open(&short_config(), None).expect("a match"))
                .expect("attached");
            surface.open_lull().expect("the opening Lull");
            let token = seat_token(&mut surface, 0);
            assert!(surface.begin_push().expect("the Push begins"));
            loop {
                if poll {
                    let vision =
                        crate::host::LiveVision::of(surface.host().expect("hosted").world());
                    let _ = surface.call(Some(&token), &request("get_view", "{}"), &vision);
                    let _ = surface.call(Some(&token), &request("list_beacons", "{}"), &vision);
                }
                if surface.step().expect("a tick").is_none() {
                    break;
                }
            }
            assert!(surface.end_recap().expect("the recap ends"));
            surface.open_lull().expect("round 2's Lull");
            let vision = crate::host::LiveVision::of(surface.host().expect("hosted").world());
            let listed =
                result(&surface.call(Some(&token), &request("list_beacons", "{}"), &vision));
            let report = surface
                .verify_for(
                    SeatId::new(0),
                    &many_scouts(1),
                    pharmakos_proto::gp::api::v1::verify_plan::Depth::Full,
                )
                .expect("a report");
            (listed, report.report_hash)
        };
        let (polled, polled_hash) = play(true);
        let (quiet, quiet_hash) = play(false);
        assert_eq!(polled, quiet, "the same names, polled or not");
        assert_eq!(polled_hash, quiet_hash, "the same report, polled or not");
        let names = format!("{polled:?}");
        assert!(names.contains("e_01"), "seat 1's core is named: {names}");
    }

    /// R1 on #128's reviews, across a resume: a match resumed from its own
    /// Lull's snapshot names the beacons it remembers as the match it came
    /// from did, and gives the same report.
    #[test]
    fn names_and_reports_survive_a_resume() {
        let (mut surface, _, _) = remembering();
        let token = seat_token(&mut surface, 0);
        let listed = result(&surface.call(Some(&token), &request("list_beacons", "{}"), &Blind));
        let report = surface
            .verify_for(
                SeatId::new(0),
                &many_scouts(1),
                pharmakos_proto::gp::api::v1::verify_plan::Depth::Full,
            )
            .expect("a report");
        let bytes = surface.snapshot_bytes().expect("the frozen snapshot");

        let seats = [SeatId::new(0), SeatId::new(1)];
        let mut again = Surface::new(
            "m-0001",
            0x0000_0000_ca5c_aded,
            rules(),
            FogPolicy::fogged(),
            &seats,
        )
        .expect("a match id");
        again
            .attach(crate::host::Host::open(&short_config(), None).expect("a match"))
            .expect("attached");
        again
            .host_mut()
            .expect("hosted")
            .resume(&bytes)
            .expect("it resumes");
        again
            .set_phase_remaining_ms(Ms::new(300_000))
            .expect("a custom match takes a countdown");
        again.open_lull().expect("the Lull");
        let token = seat_token(&mut again, 0);
        let relisted = result(&again.call(Some(&token), &request("list_beacons", "{}"), &Blind));
        let rereport = again
            .verify_for(
                SeatId::new(0),
                &many_scouts(1),
                pharmakos_proto::gp::api::v1::verify_plan::Depth::Full,
            )
            .expect("a report");
        assert_eq!(listed, relisted);
        assert_eq!(report.report_hash, rereport.report_hash);
    }

    /// R5 on #128's reviews (the owner's ruling, decisions-log item 145 (7)):
    /// between rounds the recap carries no `seat_tallies`, so no seat reads
    /// another's kills and losses there.
    #[test]
    fn a_recap_between_rounds_carries_no_other_seats_tally() {
        let seats = [SeatId::new(0), SeatId::new(1)];
        let mut surface = Surface::new(
            "m-0001",
            0x0000_0000_ca5c_aded,
            rules(),
            FogPolicy::fogged(),
            &seats,
        )
        .expect("a match id");
        surface
            .attach(crate::host::Host::open(&short_config(), None).expect("a match"))
            .expect("attached");
        surface.open_lull().expect("the opening Lull");
        let token = seat_token(&mut surface, 0);
        assert!(surface.begin_push().expect("the Push begins"));
        while surface.step().expect("a tick").is_some() {}
        let recap = result(&surface.call(Some(&token), &request("get_recap", "{}"), &Blind));
        assert!(recap.get("prose").is_some(), "a recap: {recap:?}");
        assert!(
            recap.get("seat_tallies").is_none(),
            "no seat's tally between rounds: {recap:?}"
        );
        assert!(
            !format!("{recap:?}").contains("seat.1"),
            "nothing of seat 1's: {recap:?}"
        );
    }

    // -----------------------------------------------------------------------
    // The recap's tally (S2's plan, E15; the owner's ruling, item 145 (7))
    // -----------------------------------------------------------------------

    /// A three-seat match of one-second segments and `rounds` rounds, in its
    /// opening Lull.
    fn three_seats(rounds: u32) -> Surface {
        three_seats_under(rounds, FogPolicy::fogged())
    }

    fn three_seats_under(rounds: u32, fog: FogPolicy) -> Surface {
        let seats = [SeatId::new(0), SeatId::new(1), SeatId::new(2)];
        let mut surface = Surface::new("m-0001", 0x0000_0000_ca5c_aded, rules(), fog, &seats)
            .expect("a match id");
        let mut config = short_config();
        config.seats = 3;
        config.match_settings.round_limit = rounds;
        surface
            .attach(crate::host::Host::open(&config, None).expect("a match"))
            .expect("attached");
        surface.open_lull().expect("the opening Lull");
        surface
    }

    /// Into the Push, where seats 0 and 1 both damage one of seat 2's drones
    /// on the first tick, each order its whole hit points, and the Push then
    /// plays out to its recap. Answers the drone's build cost.
    fn a_shared_kill(surface: &mut Surface) -> i64 {
        use pharmakos_sim::math::quantity::Damage;
        use pharmakos_sim::tables::{UnitId, UnitKind};
        use pharmakos_sim::world::{DamageOrder, DamageTarget};
        assert!(surface.begin_push().expect("the Push begins"));
        let (drone, hp, cost) = {
            let world = surface.host().expect("hosted").world();
            let units = world.units();
            let row = (0..units.ids().len())
                .find(|row| {
                    units.seats().get(*row) == Some(&2)
                        && units.kinds().get(*row) != Some(&UnitKind::Commander.id())
                })
                .expect("one of seat 2's drones");
            let kind = UnitKind::from_id(*units.kinds().get(row).expect("a kind"))
                .expect("a kind this build names");
            (
                UnitId::new(*units.ids().get(row).expect("an id")),
                units.hit_points().get(row).expect("its hit points").raw(),
                world.unit_cost(kind).raw(),
            )
        };
        // Equal orders, each enough on its own: the credit splits evenly, so
        // each seat's share of the build cost is a kill of its own.
        let host = surface.host_mut().expect("hosted");
        for (by, amount) in [(0_u8, hp), (1, hp)] {
            assert!(
                host.file_damage(DamageOrder {
                    target: DamageTarget::Unit(drone),
                    amount: Damage::new(i64::from(amount)).expect("a positive amount"),
                    by: SeatId::new(by),
                    source: None,
                })
                .is_ok(),
                "the damage queue took seat {by}'s order"
            );
        }
        while surface.step().expect("a tick").is_some() {}
        cost
    }

    /// One field of a recap's `tally`, as a whole number.
    fn tally_field(recap: &Json, field: &str) -> i64 {
        match recap.get("tally").and_then(|tally| tally.get(field)) {
            Some(Json::Number(text)) => text.parse().expect("a whole number"),
            other => panic!("tally.{field}: {other:?} in {recap:?}"),
        }
    }

    /// A line the sim gives one seat alone is told as it happens or held, and any
    /// other is the world's ([`crate::held::placing`]; M7's `sense1b3`).
    #[test]
    fn a_kind_waits_only_where_its_line_is_one_seats() {
        for kind in pharmakos_sim::events::EventKind::ALL {
            let event = pharmakos_sim::events::Event {
                tick: Tick::ZERO,
                seq: 0,
                kind,
                seat: Some(SeatId::new(0)),
                subject: None,
                at: None,
                value: 0,
                told_at: None,
                knower: None,
            };
            let private = match Surface::audience_of(&event) {
                Ok(audience) => matches!(audience, crate::fog::Audience::Private(_)),
                // The world's own, which this event gives no place.
                Err(_) => false,
            };
            assert_eq!(
                crate::held::placing(&event) == crate::held::Placing::World,
                !private,
                "`{}`",
                kind.name()
            );
        }
    }

    /// E15 and spec section 3's "shared kill": two seats each dealt part of
    /// the damage that killed a third seat's drone, so the kill is a shared
    /// one for both, and each recap names it -- in its tally, read from the
    /// sim's counters, and in its prose. The victim counts a loss.
    #[test]
    fn the_recap_names_a_shared_kill() {
        // The fog is lifted, so each seat knows of a kill neither saw
        // (`a_shared_kill_nobody_saw_is_in_no_recap`).
        let mut surface = three_seats_under(3, FogPolicy::casual());
        let tokens: Vec<Token> = (0..3).map(|seat| seat_token(&mut surface, seat)).collect();
        let cost = a_shared_kill(&mut surface);
        for (seat, token) in tokens.iter().enumerate().take(2) {
            let recap = result(&surface.call(Some(token), &request("get_recap", "{}"), &Blind));
            assert_eq!(tally_field(&recap, "kills"), 1, "seat {seat}: {recap:?}");
            assert_eq!(tally_field(&recap, "shared_kills"), 1, "seat {seat}");
            assert_eq!(tally_field(&recap, "losses"), 0, "seat {seat}");
            let Some(Json::String(prose)) = recap.get("prose") else {
                panic!("prose: {recap:?}");
            };
            assert!(prose.contains("a shared kill"), "seat {seat}: {prose}");
        }
        let victim = result(&surface.call(
            Some(tokens.get(2).expect("seat 2")),
            &request("get_recap", "{}"),
            &Blind,
        ));
        assert_eq!(tally_field(&victim, "losses"), 1, "{victim:?}");
        assert_eq!(tally_field(&victim, "kills"), 0);
        // The split values sum to the drone's whole build cost, each seat its
        // own share, as the sim's own counters hold them, and neither is zero.
        let mut sum = 0_i64;
        for seat in [0_u8, 1] {
            let counted = surface
                .host()
                .expect("hosted")
                .world()
                .tally(SeatId::new(seat))
                .expect("a tally");
            let recap = result(&surface.call(
                Some(tokens.get(usize::from(seat)).expect("a token")),
                &request("get_recap", "{}"),
                &Blind,
            ));
            let value = tally_field(&recap, "value_destroyed_dollars");
            assert_eq!(value, counted.destroyed.raw());
            assert!(value > 0, "seat {seat}'s share is worth something");
            sum = sum.saturating_add(value);
        }
        assert_eq!(sum, cost, "the shares sum to the drone's whole build cost");
        assert!(
            victim.get("seat_tallies").is_none(),
            "between rounds no seat reads another's: {victim:?}"
        );
    }

    /// A kill neither of the seats credited with it saw is in neither's recap, in
    /// the Lull after it or a round later (M7's `sense1b3`).
    #[test]
    fn a_shared_kill_nobody_saw_is_in_no_recap() {
        let mut surface = three_seats(3);
        let tokens: Vec<Token> = (0..2).map(|seat| seat_token(&mut surface, seat)).collect();
        let _ = a_shared_kill(&mut surface);
        let untold = |surface: &mut Surface| {
            for token in &tokens {
                let recap = result(&surface.call(Some(token), &request("get_recap", "{}"), &Blind));
                for field in ["kills", "shared_kills", "value_destroyed_dollars"] {
                    assert_eq!(tally_field(&recap, field), 0, "{field}: {recap:?}");
                }
                assert!(!format!("{:?}", surface.feed()).contains("kill_credited"));
            }
        };
        untold(&mut surface);
        assert!(surface.end_recap().expect("the recap ends"));
        surface.open_lull().expect("the next Lull");
        untold(&mut surface);
        assert!(surface.begin_push().expect("the next Push"));
        while surface.step().expect("a tick").is_some() {}
        untold(&mut surface);
    }

    /// E15: the tally is the sim's hashed per-seat counters and never a sum of
    /// the feed. A kill made in round 1 is still counted at round 2's recap,
    /// whose segment feed holds no event of it, and the figures are the sim's
    /// own. During a Push the recap, its tally included, is still the last
    /// round's.
    #[test]
    fn the_recap_tally_reads_the_counters_not_the_feed() {
        let mut surface = three_seats_under(3, FogPolicy::casual());
        let token = seat_token(&mut surface, 0);
        let _ = a_shared_kill(&mut surface);
        assert!(surface.end_recap().expect("the recap ends"));
        surface.open_lull().expect("round 2's Lull");
        let first = format!("{:?}", surface.feed());
        assert!(
            first.contains("kill_credited"),
            "the positive control: round 1's feed holds the kill"
        );
        assert!(surface.begin_push().expect("round 2's Push"));
        let pushing = result(&surface.call(Some(&token), &request("get_recap", "{}"), &Blind));
        assert_eq!(
            tally_field(&pushing, "kills"),
            1,
            "in a Push the recap is still round 1's, its tally with it"
        );
        while surface.step().expect("a tick").is_some() {}
        let feed = format!("{:?}", surface.feed());
        assert!(
            !feed.contains("kill_credited"),
            "round 2's feed holds nothing of round 1's kill"
        );
        let recap = result(&surface.call(Some(&token), &request("get_recap", "{}"), &Blind));
        let counted = surface
            .host()
            .expect("hosted")
            .world()
            .tally(SeatId::new(0))
            .expect("a tally");
        assert_eq!(tally_field(&recap, "kills"), i64::from(counted.kills));
        assert_eq!(
            tally_field(&recap, "kills"),
            1,
            "round 1's kill, still counted"
        );
        assert_eq!(
            tally_field(&recap, "shared_kills"),
            i64::from(counted.shared_kills)
        );
        assert_eq!(tally_field(&recap, "losses"), i64::from(counted.losses));
    }

    /// Between rounds no seat reads another's tally, whatever the fog policy:
    /// a casual match lifts the fog and not the ruling.
    #[test]
    fn a_casual_recap_between_rounds_carries_no_seat_tallies() {
        let mut surface = resumed_with(FogPolicy::casual(), |_, _| {});
        let token = seat_token(&mut surface, 0);
        assert!(surface.begin_push().expect("the Push begins"));
        while surface.step().expect("a tick").is_some() {}
        let recap = result(&surface.call(Some(&token), &request("get_recap", "{}"), &Blind));
        assert!(recap.get("tally").is_some(), "its own: {recap:?}");
        assert!(
            recap.get("seat_tallies").is_none(),
            "nobody else's: {recap:?}"
        );
    }

    /// The owner's ruling (decisions-log item 145 (7)): once the match is
    /// decided -- the final recap, and after it -- the recap carries every
    /// seat's tally, ascending by seat, each the sim's own counters, and the
    /// calling seat's own `tally` beside it; the lobby is told none.
    #[test]
    fn the_recap_at_match_end_carries_every_seats_tally() {
        let mut surface = three_seats(1);
        let token = seat_token(&mut surface, 0);
        let (admin, _) = surface
            .tokens()
            .mint(
                Subject::Admin,
                "m-0001",
                ScopeSet::of(&[Scope::Admin, Scope::Observe]),
                Tick::ZERO,
            )
            .expect("an admin token");
        let _ = a_shared_kill(&mut surface);
        // The final recap: the outcome is decided on the final tick, so every
        // seat's tally is told there already.
        let last = result(&surface.call(Some(&token), &request("get_recap", "{}"), &Blind));
        assert!(
            last.get("seat_tallies").is_some(),
            "the final recap: {last:?}"
        );
        // The lobby reads no seat's knowledge, at the end as before it.
        let lobby = result(&surface.call(Some(&admin), &request("get_recap", "{}"), &Blind));
        assert!(
            lobby.get("seat_tallies").is_none() && lobby.get("tally").is_none(),
            "the lobby is told no tally: {lobby:?}"
        );
        let _ = surface.end_recap().expect("the recap ends");
        assert_eq!(
            surface.host().expect("hosted").runner().phase(),
            pharmakos_sim::runner::MatchPhase::Ended
        );
        let recap = result(&surface.call(Some(&token), &request("get_recap", "{}"), &Blind));
        let Some(Json::Array(all)) = recap.get("seat_tallies") else {
            panic!("seat_tallies at match end: {recap:?}");
        };
        let seats: Vec<String> = all
            .iter()
            .map(|one| match one.get("seat") {
                Some(Json::String(seat)) => seat.clone(),
                other => panic!("seat: {other:?}"),
            })
            .collect();
        assert_eq!(seats, ["seat.0", "seat.1", "seat.2"]);
        let world = surface.host().expect("hosted").world();
        for (raw, one) in all.iter().enumerate() {
            let counted = world
                .tally(SeatId::new(u8::try_from(raw).expect("a seat")))
                .expect("a tally");
            assert_eq!(
                tally_field(one, "losses"),
                i64::from(counted.losses),
                "{one:?}"
            );
            assert_eq!(tally_field(one, "kills"), i64::from(counted.kills));
        }
        assert_eq!(
            all.first().and_then(|one| one.get("tally")),
            recap.get("tally"),
            "the seat's own tally is its row of the list"
        );
    }

    /// One playbook placing a Survey beacon with `scouts` scouts, which the
    /// projection prices at the scout's cost each.
    fn many_scouts(scouts: u64) -> String {
        format!(
            r#"{{
  "schema_version": {{"major": 1, "minor": 0}},
  "meta": {{"title": "Many scouts", "author_kind": "HUMAN"}},
  "kind": "PLAYBOOK",
  "declarative": {{
    "route": [
      {{"label": "first", "place_beacon": {{"at": {{"covering": {{"vent": {{"rank": "NEAREST", "coverage": "UNCOVERED"}}}}}},
        "initial": {{"mandate": {{"roe": "RETURN_FIRE", "survey": {{"scout_count": {scouts}}}}}}}}},
        "timeout_ms": 30000, "on_fail": {{"action": "SKIP"}}}}
    ],
    "handlers": [],
    "options": {{"allow_dormant_beacons": true}}
  }},
  
  "fallback": {{"hold": {{"at": {{"safest": {{}}}}}}}}
}}
"#
        )
    }

    /// The `seal_commitment` door, reached past the verifier (decisions-log
    /// item 136 (5): "a test of the `seal_commitment` door"). Since S2's
    /// `vfy1` no qualifying playbook reaches it -- `E0603` refuses a seal that
    /// does not price first, and `tests/economy.rs` holds that -- so the door
    /// is asked directly, with the two playbooks that would leave the
    /// projection's types and the forecast's `int32`: each is
    /// `Unpriced::Playbook`, never a price, and a playbook that prices is
    /// priced.
    #[test]
    fn the_seal_commitment_door_refuses_an_unpriced_seal() {
        let surface = hosted();
        // 3e9 scouts: the draw would leave the sim's kW type. 3e8: the spend
        // would fit `$` and be past the forecast's int32.
        for (scouts, says) in [
            (
                3_000_000_000_u64,
                "the projection does not fit in a `$` or `kW` figure",
            ),
            (300_000_000, "past the `int32`"),
        ] {
            let text = many_scouts(scouts);
            let canonical = pharmakos_plan_core::decode_jsonc(&text).expect("a canonical form");
            let priced = surface.seal_commitment_of(SeatId::new(0), canonical.decoded().message());
            match priced {
                Err(super::knowledge::Unpriced::Playbook(why)) => {
                    assert!(why.as_str().contains(says), "{scouts} scouts: {why}");
                }
                Err(super::knowledge::Unpriced::Gateway(error)) => {
                    panic!("{scouts} scouts: the door blamed itself: {error:?}")
                }
                Ok(spend) => panic!("{scouts} scouts priced at $ {spend}"),
            }
        }
        let one = many_scouts(1);
        let canonical = pharmakos_plan_core::decode_jsonc(&one).expect("a canonical form");
        let priced = surface.seal_commitment_of(SeatId::new(0), canonical.decoded().message());
        assert!(
            matches!(priced, Ok(spend) if spend > 0),
            "one scout prices, and costs something"
        );
    }

    /// The verifier's view carries every field of each feature that
    /// `get_map_summary` tells the same seat, and the commander's voxel
    /// (decisions-log item 131 (4) (d): W0704 and W0706 read `covered_by` and
    /// the anchor), not only the ids E0412 checks.
    #[test]
    fn the_verifier_scope_carries_what_the_map_summary_tells_the_seat() {
        let mut surface = hosted();
        let token = seat_token(&mut surface, 0);
        let vision = surface
            .host()
            .map(|host| crate::host::LiveVision::of(host.world()))
            .expect("hosted");
        let summary =
            result(&surface.call(Some(&token), &request("get_map_summary", "{}"), &vision));
        let Some(Json::Array(told)) = summary.get("features") else {
            panic!("features: {summary:?}");
        };
        let scope = surface.verifier_scope(SeatId::new(0)).expect("a scope");
        assert_eq!(scope.features().len(), told.len());
        assert!(!told.is_empty(), "the golden seed lays vents and seams");
        let number = |value: &Json, key: &str| -> i32 {
            match value.get(key) {
                Some(Json::Number(lexeme)) => lexeme.parse().expect("an integer"),
                other => panic!("`{key}`: {other:?}"),
            }
        };
        let mut covered = 0_usize;
        for (known, feature) in scope.features().iter().zip(told) {
            assert_eq!(
                Some(&Json::String(known.feature_id.clone())),
                feature.get("feature_id")
            );
            assert_eq!(known.x, number(feature, "x"));
            assert_eq!(known.y, number(feature, "y"));
            assert_eq!(
                known.feature_id,
                format!(
                    "{}_{}_{}",
                    known.feature_id.split('_').next().unwrap_or(""),
                    known.x,
                    known.y
                ),
                "the anchor the name spells"
            );
            assert_eq!(Some(&Json::Bool(known.live)), feature.get("live"));
            assert_eq!(
                Some(&Json::Bool(known.covered_by.is_some())),
                feature.get("covered"),
                "{}",
                known.feature_id
            );
            if let Some(beacon) = &known.covered_by {
                // Round 1: the seat's only beacon is its core.
                assert_eq!(beacon, "b_00");
                covered = covered.saturating_add(1);
            }
        }
        assert!(
            covered > 0,
            "the starting seam lies inside the core's sphere"
        );
        let commander = surface
            .host()
            .ok()
            .and_then(|host| crate::targeting::commander_point(host.world(), SeatId::new(0)))
            .map(crate::view::voxel_of);
        assert!(
            commander.is_some(),
            "the commander stands in the opening Lull"
        );
        assert_eq!(scope.commander(), commander);
    }

    /// Round 2's Lull of a match in which the column at `at` lies under six
    /// voxels of stone nobody saw fall, and seat 0 was told of it what `told`
    /// says and still waits to take in what `queued` says, each the tick it was
    /// seen on and its top.
    fn over_a_buried_column(
        at: [i32; 2],
        told: Option<(u32, i16)>,
        queued: Option<(u32, i16)>,
    ) -> Surface {
        use pharmakos_sim::snapshot::Snapshot;
        use pharmakos_sim::voxels::{Material, VoxelEdit};
        let [x, y] = at;
        let mut world = opening().1.clone();
        let top = world.voxels().top_solid_z(x, y).expect("ground");
        for z in (top + 1)..=(top + 6) {
            let edit = VoxelEdit::Set {
                at: [x, y, z],
                material: Material::STONE,
                by: None,
            };
            world.request_voxel_edit(edit).expect("room for six");
        }
        world
            .step(&mut pharmakos_sim::encoding::Enc::with_capacity(64))
            .expect("the tick runs");
        assert_eq!(world.voxels().top_solid_z(x, y), Some(top + 6), "buried");
        let buried = Snapshot::capture(&world).expect("it is captured");

        // The ground of that world, and nothing a tick told anyone of it.
        let mut snapshot = Snapshot::from_bytes(&remembered().0).expect("it decodes");
        assert!(snapshot.modified_chunk.is_empty(), "nothing else was dug");
        snapshot.modified_chunk = buried.modified_chunk;
        snapshot.modified_chunk_bytes = buried.modified_chunk_bytes;
        snapshot.chunk_digest = buried.chunk_digest;
        let grid = world.grounds().grid();
        let column = grid.column(x, y).expect("on the map");
        let row = |(seen, top): (u32, i16)| (0, (column, seen, top, top, 1, false));
        assert!(snapshot.ground.queued.is_empty() && snapshot.ground.told.is_empty());
        snapshot.ground.told = told.map(row).into_iter().collect();
        snapshot.ground.queued = queued.map(row).into_iter().collect();
        if queued.is_some() {
            let cluster = grid.cluster_of(column).expect("a cluster");
            snapshot.ground.order = vec![(0, cluster)];
        }
        round_two_from(&snapshot.to_bytes().expect("it encodes"))
    }

    /// The scope says each feature stands where its seat believes it does, one
    /// above the ground it was last told of, never where the world has it: a
    /// vent buried out of its sight stands as it was generated until the seat
    /// is told, and what waits its turn is read as told.
    #[test]
    fn a_buried_vents_height_is_the_seats_not_the_worlds() {
        let world = &opening().1;
        let vents = crate::targeting::feature_reads(world, Some(SeatId::new(0))).expect("seat 0");
        let vent = vents
            .iter()
            .find(|read| read.kind == pharmakos_sim::features::FeatureKind::Vent)
            .expect("the seed lays vents");
        let at = [vent.x, vent.y];
        let made = world.voxels().top_solid_z(vent.x, vent.y).expect("ground");
        let top = |over: i32| i16::try_from(made + over).expect("a height");
        for (told, queued, height, why) in [
            (None, None, Some(made + 1), "nobody told it"),
            (Some((3, top(6))), None, Some(made + 7), "it was told"),
            (
                Some((3, top(6))),
                Some((9, top(2))),
                Some(made + 3),
                "a later word waits",
            ),
            (Some((3, -1)), None, None, "it was told of no ground"),
        ] {
            let surface = over_a_buried_column(at, told, queued);
            let hosted = surface.host().expect("hosted").world();
            assert_eq!(
                hosted.voxels().top_solid_z(vent.x, vent.y),
                Some(made + 6),
                "the world has it buried"
            );
            let scope = surface.verifier_scope(SeatId::new(0)).expect("a scope");
            assert_eq!(scope.feature_height(&vent.name), height, "{why}");
            let others = scope
                .features()
                .iter()
                .filter(|known| known.feature_id != vent.name)
                .all(|known| scope.feature_height(&known.feature_id).is_some());
            assert!(others, "every feature has its height");
            // The other seat was told nothing.
            let theirs = surface.verifier_scope(SeatId::new(1)).expect("a scope");
            assert_eq!(theirs.feature_height(&vent.name), Some(made + 1), "{why}");
        }
    }

    /// A hosted match whose seat 0 holds an outpost, `b_01`, laid out in the
    /// lobby, in its opening Lull.
    fn hosted_with_an_outpost() -> Surface {
        use pharmakos_sim::runner::{Layout, LayoutBeacon, MatchSettings};
        use pharmakos_sim::world::WorldConfig;
        let seed = 0x0000_0000_ca5c_aded;
        let mut surface = Surface::new(
            "m-0001",
            seed,
            rules(),
            FogPolicy::fogged(),
            &[SeatId::new(0), SeatId::new(1)],
        )
        .expect("a match id");
        let mut host = crate::host::Host::open(
            &WorldConfig {
                match_seed: seed,
                seats: 2,
                rules: rules(),
                match_settings: MatchSettings {
                    segment_lengths_ms: vec![60_000],
                    round_limit: 3,
                    first_round: None,
                },
            },
            None,
        )
        .expect("a match");
        let core = host
            .world()
            .beacons()
            .positions()
            .first()
            .copied()
            .expect("seat 0's core");
        host.seed_layout(&Layout {
            beacons: vec![LayoutBeacon {
                seat: SeatId::new(0),
                column: [core[0].floor_voxels() + 4, core[1].floor_voxels()],
                mandate: pharmakos_sim::seams::MandateKind::Build,
                units: Vec::new(),
            }],
        })
        .expect("the layout places an outpost");
        surface.attach(host).expect("attached");
        surface
            .set_phase_remaining_ms(Ms::new(300_000))
            .expect("a custom match takes a countdown");
        surface.open_lull().expect("the opening Lull");
        surface
    }

    /// S2's plan, E1, the fix pass: a destroyed beacon's freed row is no
    /// beacon at all -- no phantom of nobody's is listed -- and the seat's
    /// `b_NN` for it stays a name the seat placed, gone, which the verifier's
    /// view still knows.
    #[test]
    fn a_freed_beacon_is_no_phantom_and_its_name_stays_gone() {
        use pharmakos_sim::world::{DamageOrder, DamageTarget};
        struct Everywhere;
        impl crate::fog::Vision for Everywhere {
            fn sees(
                &self,
                _seat: SeatId,
                _at: &pharmakos_proto::gp::v1::Voxel,
                _top: pharmakos_sim::sight::rows::Height,
            ) -> bool {
                true
            }

            fn ground_shown_from(&self, _seat: SeatId, _x: i32, _y: i32) -> Option<i32> {
                Some(i32::MIN)
            }
        }
        let mut surface = hosted_with_an_outpost();
        assert!(surface.begin_push().expect("the Push begins"));
        let outpost = {
            let beacons = surface.host().expect("hosted").world().beacons();
            let row = beacons
                .row_of_ordinal(SeatId::new(0), 1)
                .expect("the outpost is b_01");
            pharmakos_sim::tables::BeaconId::new(*beacons.ids().get(row).expect("its id"))
        };
        surface
            .host_mut()
            .expect("hosted")
            .file_damage(DamageOrder {
                target: DamageTarget::Beacon(outpost),
                amount: pharmakos_sim::math::quantity::Damage::new(1_000_000).expect("damage"),
                by: SeatId::NEUTRAL,
                source: None,
            })
            .expect("filed");
        for _ in 0..3 {
            surface.step().expect("a tick");
        }
        let row = outpost.row().expect("a row").index();
        assert_eq!(
            surface
                .host()
                .expect("hosted")
                .world()
                .beacons()
                .frees()
                .get(row),
            Some(&true),
            "the outpost's row is free"
        );
        let token = seat_token(&mut surface, 0);
        let response = surface.call(Some(&token), &request("list_beacons", "{}"), &Everywhere);
        assert_eq!(code(&response), "<no error>", "{response:?}");
        let listed = result(&response);
        let text = format!("{listed:?}");
        assert!(
            !text.contains("b_01"),
            "the gone beacon is not listed: {text}"
        );
        assert!(!text.contains("seat.255"), "no phantom of nobody's: {text}");
        assert!(text.contains("b_00"), "the core is: {text}");
        let scope = surface.verifier_scope(SeatId::new(0)).expect("a scope");
        assert!(
            scope
                .beacons()
                .iter()
                .any(|beacon| beacon.beacon_id == "b_01"),
            "the seat's gone `b_01` is still a name it placed"
        );
    }

    /// `resolve_refs`' own phase gate, reached without the dispatcher: the
    /// planning door in [`Surface::call`] closes every `plan`-scoped method in
    /// a Push before any handler runs, so a test through `call` would pass
    /// with this gate deleted (review A and B of `econ`). The request is not
    /// even a playbook: the gate answers before anything is parsed.
    #[test]
    fn resolve_refs_closes_its_own_door_in_a_push() {
        let mut surface = hosted();
        assert!(surface.begin_push().expect("the Push begins"));
        let error = surface
            .resolve_refs(
                Subject::Seat(SeatId::new(0)),
                &request("resolve_refs", "{}"),
            )
            .expect_err("a preview of the frozen world in a Push");
        assert_eq!(error.code(), Code::PhaseClosed);
        assert!(
            error.message().contains("reads the frozen world"),
            "the handler's own refusal: {}",
            error.message()
        );
    }

    /// S3's `fixq` (review fix pass 1, item 1): each of the editor's three new
    /// planning handlers holds its own phase gate, reached without the
    /// dispatcher, and answers before it parses anything: none of these
    /// requests is even well formed.
    #[test]
    fn the_editor_planning_handlers_close_their_own_doors_in_a_push() {
        let mut surface = hosted();
        assert!(surface.begin_push().expect("the Push begins"));
        let seat = Subject::Seat(SeatId::new(0));
        let refusals = [
            (
                "set_value_text",
                surface.set_value_text(seat, &request("set_value_text", "{}")),
            ),
            ("new_rule", surface.new_rule(&request("new_rule", "{}"))),
            (
                "compose_wall_box",
                surface.compose_wall_box(
                    seat,
                    &request("compose_wall_box", "{}"),
                    &crate::fog::Blind,
                ),
            ),
            (
                "compose_build_target",
                surface.compose_build_target(
                    seat,
                    &request("compose_build_target", "{}"),
                    &crate::fog::Blind,
                ),
            ),
            (
                "compose_recycle_structure",
                surface
                    .compose_recycle_structure(seat, &request("compose_recycle_structure", "{}")),
            ),
            (
                "compose_turn_sentry",
                surface.compose_turn_sentry(seat, &request("compose_turn_sentry", "{}")),
            ),
            (
                "compose_tamper",
                surface.compose_tamper(seat, &request("compose_tamper", "{}")),
            ),
        ];
        for (method, answer) in refusals {
            let error = answer.expect_err(method);
            assert_eq!(error.code(), Code::PhaseClosed, "{method}");
            assert!(
                error.message().contains(&format!("`{method}`")),
                "{method}'s own refusal: {}",
                error.message()
            );
        }
    }

    /// S3's `mapw`: outside a Lull `get_map_summary` withholds its travel
    /// times **and prices no walk** -- the sim's own walk tally on the
    /// scratch the features are priced in does not move -- in a Push, a recap
    /// and an ended match alike, while in the Lull before them the same
    /// seat's read prices walks (the positive control).
    #[test]
    fn outside_a_lull_the_map_summary_prices_no_walk() {
        use pharmakos_sim::runner::MatchSettings;
        use pharmakos_sim::world::WorldConfig;
        let seed = 0x0000_0000_ca5c_aded;
        let hosted = || {
            let mut surface = Surface::new(
                "m-0001",
                seed,
                rules(),
                FogPolicy::fogged(),
                &[SeatId::new(0), SeatId::new(1)],
            )
            .expect("a match id");
            // One round of a one-second Push, so the match reaches its recap and
            // its end in a few ticks.
            let host = crate::host::Host::open(
                &WorldConfig {
                    match_seed: seed,
                    seats: 2,
                    rules: rules(),
                    match_settings: MatchSettings {
                        segment_lengths_ms: vec![1_000],
                        round_limit: 1,
                        first_round: None,
                    },
                },
                None,
            )
            .expect("a match");
            surface.attach(host).expect("attached");
            surface
                .set_phase_remaining_ms(Ms::new(300_000))
                .expect("a custom match takes a countdown");
            surface.open_lull().expect("the opening Lull");
            surface
        };
        let mut surface = hosted();
        let seat = Some(SeatId::new(0));
        // The walks one call prices: the sim's own tally on the match's
        // planning scratch, after the call less before it (no scratch yet
        // counts as none priced).
        let walks_priced = |surface: &Surface, what: &str| {
            let tally = |surface: &Surface| {
                surface
                    .host()
                    .expect("hosted")
                    .planning_walks()
                    .unwrap_or_else(|error| panic!("{what}: {error:?}"))
                    .unwrap_or(0)
            };
            let before = tally(surface);
            let features = surface.map_features(seat).expect("the features");
            (features, tally(surface) - before)
        };
        let (_, in_lull) = walks_priced(&surface, "a Lull");
        assert!(
            in_lull > 0,
            "a Lull prices the commander's walks: {in_lull}"
        );

        let no_walk = |surface: &Surface, what: &str| {
            let (features, walks) = walks_priced(surface, what);
            assert_eq!(walks, 0, "{what} prices no walk");
            assert!(!features.is_empty(), "{what}");
            for feature in &features {
                assert!(feature.get("travel_ms").is_none(), "{what}: {feature:?}");
                assert!(feature.get("reachable").is_none(), "{what}: {feature:?}");
                assert!(feature.get("covered").is_some(), "{what}: {feature:?}");
            }
        };
        assert!(surface.begin_push().expect("the Push begins"));
        assert_eq!(surface.time().phase, Phase::Push);
        no_walk(&surface, "a Push");
        for _ in 0..1_000 {
            if surface.step().expect("a hosted match").is_none() {
                break;
            }
        }
        assert_eq!(surface.time().phase, Phase::Recap, "the Push has ended");
        no_walk(&surface, "a recap");
        assert!(surface.end_recap().expect("the recap ends"));
        assert_eq!(
            surface.time().phase,
            Phase::Ended,
            "a one-round match ends at its recap's close"
        );
        no_walk(&surface, "an ended match");

        // And a match whose first read comes outside a Lull makes no search
        // scratch to price a walk in: the match's one planning scratch is
        // made by the first read that searches, and this one does not.
        let mut fresh = hosted();
        assert!(fresh.begin_push().expect("the Push begins"));
        let features = fresh.map_features(seat).expect("the features");
        assert!(!features.is_empty());
        assert_eq!(
            fresh
                .host()
                .expect("hosted")
                .planning_walks()
                .expect("the scratch is not lent"),
            None,
            "a Push makes no search scratch"
        );
    }

    /// Decisions-log item 279: a private line's place is told to its seat only
    /// where the seat saw it or its fog is lifted; a world or public line has
    /// no place of its own here, and an event the sim placed nowhere has none.
    #[test]
    fn a_private_lines_place_is_told_only_where_its_seat_saw_it() {
        use crate::fog::{Audience, FogPolicy, KnownVoxels};
        use pharmakos_proto::gp::v1::Voxel;
        let seat = SeatId::new(0);
        let seen = Voxel { x: 4, y: 5, z: 6 };
        let hidden = Voxel { x: 40, y: 50, z: 6 };
        let position = |at: Voxel| {
            let axis = |v: i32| {
                pharmakos_sim::math::fixed::Fx::from_voxels(i16::try_from(v).expect("a small axis"))
            };
            Some(pharmakos_sim::knowledge::Position::from_array([
                axis(at.x),
                axis(at.y),
                axis(at.z),
            ]))
        };
        let mut sight = KnownVoxels::new();
        sight.see(seat, &seen);
        let fogged = FogPolicy::fogged();
        let private = Audience::Private(seat);
        assert_eq!(
            super::private_place(&private, position(seen), &fogged, &sight),
            Some(seen)
        );
        assert_eq!(
            super::private_place(&private, position(hidden), &fogged, &sight),
            None,
            "a place the seat did not see is withheld"
        );
        assert_eq!(super::private_place(&private, None, &fogged, &sight), None);
        assert_eq!(
            super::private_place(
                &Audience::Private(SeatId::new(1)),
                position(seen),
                &fogged,
                &sight
            ),
            None,
            "another seat's sight tells this seat nothing"
        );
        assert_eq!(
            super::private_place(&private, position(hidden), &FogPolicy::casual(), &sight),
            Some(hidden),
            "with no fog, every place"
        );
        for other in [
            Audience::Public,
            Audience::World {
                owner: Some(seat),
                at: seen,
                top: pharmakos_sim::sight::rows::Height::PLACE,
            },
        ] {
            assert_eq!(
                super::private_place(&other, position(seen), &fogged, &sight),
                None
            );
        }
    }

    /// M7's `sense2-told`: a find's line says where only as the word of the look
    /// the seat was told on its own tick. A look told on another tick, of
    /// another thing or at another place gives none, and nor does any other
    /// kind, whose place may be one the seat was never told.
    #[test]
    fn a_finds_place_is_told_only_as_the_word_of_its_own_look() {
        use pharmakos_sim::events::{Event as SimEvent, EventKind};
        use pharmakos_sim::knowledge::{AssetId, AssetKind, Position};
        let surface = resumed_with(FogPolicy::fogged(), |snapshot, world| {
            let (_, id, at) = seat_one_core(world);
            snapshot.sighting_seat.push(0);
            snapshot.sighting_asset.push(
                AssetId::of_beacon(pharmakos_sim::tables::BeaconId::new(id))
                    .expect("an asset id")
                    .raw(),
            );
            snapshot.sighting_owner.push(1);
            snapshot.sighting_kind.push(AssetKind::Beacon.id());
            snapshot
                .sighting_blueprint
                .push(pharmakos_sim::tables::NO_BLUEPRINT);
            snapshot
                .sighting_at
                .extend(at.map(pharmakos_sim::math::fixed::Fx::raw));
            snapshot.sighting_seen_at.push(0);
            snapshot.sighting_told.push(0);
        });
        let world = surface.host().expect("hosted").world();
        let (_, id, at) = seat_one_core(world);
        let find = SimEvent {
            tick: Tick::new(0),
            seq: 0,
            kind: EventKind::EnemyBeaconFound,
            seat: Some(SeatId::new(0)),
            subject: AssetId::of_beacon(pharmakos_sim::tables::BeaconId::new(id)).ok(),
            at: Some(Position::from_array(at)),
            value: 0,
            told_at: None,
            knower: None,
        };
        let place = |event: &SimEvent| super::told_place(world, event).expect("the table reads");
        assert_eq!(place(&find), Some(crate::view::voxel_of(at)));
        let refresh = SimEvent {
            kind: EventKind::SightingRefreshed,
            ..find
        };
        assert_eq!(place(&refresh), Some(crate::view::voxel_of(at)));
        let [x, y, z] = at;
        let beside = x
            .checked_add(pharmakos_sim::math::fixed::Fx::from_voxels(1))
            .expect("on the map");
        for (other, why) in [
            (
                SimEvent {
                    tick: Tick::new(1),
                    ..find
                },
                "told on another tick",
            ),
            (
                SimEvent {
                    subject: None,
                    ..find
                },
                "of nothing named",
            ),
            (
                SimEvent {
                    at: Some(Position::from_array([beside, y, z])),
                    ..find
                },
                "at another place",
            ),
            (
                SimEvent {
                    seat: Some(SeatId::new(1)),
                    ..find
                },
                "another seat's",
            ),
            (
                SimEvent {
                    kind: EventKind::KillingShot,
                    ..find
                },
                "of another kind",
            ),
        ] {
            assert_eq!(place(&other), None, "{why}");
        }
    }

    /// The view's recompute key is a digest of the sensors that tell the seat
    /// what they see (M7's `sense2-told`): a scout in the field and a Stake no
    /// cable joins to the core leave it as it was, so a seat learns nothing
    /// from its view's stamp of what they do; a cable that joins the Stake
    /// moves it, and a cut moves it back.
    #[test]
    fn the_sight_key_walks_only_the_sensors_that_tell() {
        let viewer = crate::fog::Viewer::Seat(SeatId::new(0));
        let key = |surface: &Surface| surface.sight_key(viewer).expect("hosted");
        let alone = key(&resumed_with(FogPolicy::fogged(), |_, _| {}));
        let scouted = resumed_with(FogPolicy::fogged(), |snapshot, world| {
            let mut world = world.clone();
            let (_, _, far) = seat_one_core(&world);
            let home = pharmakos_sim::tables::BeaconId::new(
                world
                    .beacons()
                    .ids()
                    .iter()
                    .zip(world.beacons().seats())
                    .find(|(_, seat)| **seat == 0)
                    .map(|(id, _)| *id)
                    .expect("seat 0's core"),
            );
            world
                .field_unit(
                    SeatId::new(0),
                    home,
                    pharmakos_sim::tables::UnitKind::Scout,
                    far,
                )
                .expect("room for a scout");
            *snapshot =
                pharmakos_sim::snapshot::Snapshot::capture(&world).expect("a world between ticks");
        });
        assert_eq!(key(&scouted), alone, "a scout in the field tells nothing");
        let (uncabled, _, _) = cable_from_seat_zeros_core(FogPolicy::fogged(), false);
        assert_eq!(key(&uncabled), alone, "a cut-off Stake tells nothing");
        let (joined, _, _) = cable_from_seat_zeros_core(FogPolicy::fogged(), true);
        assert_ne!(key(&joined), alone, "a join moves the key");
        assert_eq!(
            key(&cut_cable_from_seat_zeros_core()),
            alone,
            "and a cut moves it back"
        );
    }

    /// A world line about a thing of a seat's own is told as the thing itself
    /// is (M7's `sense2-push`): in a Push, one about a scout out of touch is
    /// told to who saw it; one about the commander, or in a Lull, is its seat's
    /// wherever it happened, and so is one of a match whose fog is lifted.
    #[test]
    fn a_world_line_about_a_unit_out_of_touch_is_told_by_sight() {
        use pharmakos_sim::events::{Event as SimEvent, EventKind};
        let mut scout = None;
        let mut surface = resumed_with(FogPolicy::fogged(), |snapshot, world| {
            let mut world = world.clone();
            let (_, _, far) = seat_one_core(&world);
            let home = pharmakos_sim::tables::BeaconId::new(
                world
                    .beacons()
                    .ids()
                    .iter()
                    .zip(world.beacons().seats())
                    .find(|(_, seat)| **seat == 0)
                    .map(|(id, _)| *id)
                    .expect("seat 0's core"),
            );
            scout = world.field_unit(
                SeatId::new(0),
                home,
                pharmakos_sim::tables::UnitKind::Scout,
                far,
            );
            *snapshot =
                pharmakos_sim::snapshot::Snapshot::capture(&world).expect("a world between ticks");
        });
        let scout = scout.expect("room for a scout");
        let out = |surface: &Surface, fog: &FogPolicy, unit: pharmakos_sim::tables::UnitId| {
            let host = surface.host().expect("hosted");
            let units = host.world().units();
            let row = units.row_of(unit).expect("it lives").index();
            let event = SimEvent {
                tick: host.world().tick(),
                seq: 0,
                kind: EventKind::UnitSealedIn,
                seat: Some(SeatId::new(0)),
                subject: pharmakos_sim::knowledge::AssetId::of_unit(unit).ok(),
                at: units
                    .positions()
                    .get(row)
                    .map(|at| pharmakos_sim::knowledge::Position::from_array(*at)),
                value: 0,
                told_at: None,
                knower: None,
            };
            let audience = Surface::audience_of(&event).expect("a world line");
            super::about_one_out_of_touch(host, fog, &surface.last_told, &event, &audience)
        };
        let fogged = FogPolicy::fogged();
        assert!(!out(&surface, &fogged, scout), "in a Lull");
        assert!(surface.begin_push().expect("hosted"));
        for _ in 0..2 {
            let _report = surface.step().expect("a tick");
        }
        assert!(out(&surface, &fogged, scout), "out of touch");
        assert!(
            !out(&surface, &FogPolicy::casual(), scout),
            "a match with no fog"
        );
        let commander = surface
            .host()
            .expect("hosted")
            .world()
            .commander_of(SeatId::new(0))
            .expect("a commander");
        assert!(!out(&surface, &fogged, commander), "it has no last report");
    }

    /// Item 155 (3) 6's flood: a seat's Survey refreshes of one drained
    /// batch are grouped a seat at a time, in the order each seat first
    /// refreshed, with how many and the oldest memory replaced; nothing else
    /// is counted.
    #[test]
    fn a_seats_refreshes_of_one_tick_are_grouped_into_one_line() {
        use pharmakos_sim::events::{Event as SimEvent, EventKind};
        let refresh = |seat: u8, value: i64| SimEvent {
            tick: Tick::new(5),
            seq: 0,
            kind: EventKind::SightingRefreshed,
            seat: Some(SeatId::new(seat)),
            subject: None,
            at: None,
            value,
            told_at: None,
            knower: Some(pharmakos_sim::tables::UnitId::new(7)),
        };
        let other = SimEvent {
            kind: EventKind::OreDelivered,
            ..refresh(0, 7_000)
        };
        let group = |seat: u8, count, oldest_ms, longest_carried_ms| super::Refreshes {
            seat: SeatId::new(seat),
            count,
            oldest_ms,
            longest_carried_ms,
            by_scouts: true,
        };
        let grouped = super::refreshes_by_seat(&[
            refresh(1, 300),
            refresh(0, 100),
            other,
            refresh(1, 900),
            refresh(0, 50),
        ]);
        assert_eq!(grouped, vec![group(1, 2, 900, 0), group(0, 2, 100, 0)]);
        assert!(super::refreshes_by_seat(&[]).is_empty());
        // The time a look was carried home is no part of the age it says.
        let carried = pharmakos_sim::events::SightingLine {
            replaced_ms: 61_500,
            carried_ms: 5_000,
        };
        assert_eq!(
            super::refreshes_by_seat(&[refresh(0, 300), refresh(0, carried.value())]),
            vec![group(0, 2, 61_500, 5_000)]
        );
        assert_eq!(
            crate::strings::sightings_refreshed(SeatId::new(1), 2, 900, true),
            "Survey scouts of seat 1 refreshed 2 sightings, the oldest 900 ms old."
        );
    }

    /// A feed read is captioned for the lobby's human seat through its own
    /// client's token alone: never a token the host minted (an advisor reads
    /// as the human's seat), never another seat, never a match with no
    /// person (the watch pass's W4).
    #[test]
    fn only_the_human_seats_own_client_is_captioned() {
        use crate::probation::Preset;
        let human = surface().with_preset(Preset::Custom, Some(SeatId::new(1)));
        let seat = |raw| Subject::Seat(SeatId::new(raw));
        assert_eq!(human.captioned(seat(1), false), Some(SeatId::new(1)));
        assert_eq!(human.captioned(seat(1), true), None, "an advisor's token");
        assert_eq!(human.captioned(seat(0), false), None, "another seat");
        let nobody = surface();
        assert_eq!(
            nobody.captioned(seat(0), false),
            None,
            "a match no person plays"
        );
    }

    /// The memos `seat` holds, in the order they were issued.
    fn held_memos(surface: &Surface, seat: u8) -> Vec<crate::probation::Memo> {
        surface
            .seat_state(Subject::Seat(SeatId::new(seat)), SeatId::new(seat))
            .expect("a seat of the match")
            .memos
            .iter()
            .map(|issued| issued.memo)
            .collect()
    }

    /// A memo is issued with the round of the segment its trigger fell in,
    /// which a recap tells beside it (the watch pass's W5b, decisions-log
    /// item 285).
    #[test]
    fn a_memo_is_issued_with_its_segments_round() {
        use crate::probation::{Issued, Memo, Preset};
        use pharmakos_sim::events::{Event as SimEvent, EventKind};
        let mut probation = surface().with_preset(Preset::Probation, Some(SeatId::new(0)));
        probation.begin_segment(3, 1);
        let died = SimEvent {
            tick: Tick::new(9),
            seq: 0,
            kind: EventKind::CommanderDied,
            seat: Some(SeatId::new(0)),
            subject: None,
            at: None,
            value: 0,
            told_at: None,
            knower: None,
        };
        probation
            .issue_memo(&died, Ms::new(1_000), &[])
            .expect("issued");
        assert_eq!(
            probation
                .seat_state(Subject::Seat(SeatId::new(0)), SeatId::new(0))
                .expect("seat 0")
                .memos,
            [Issued {
                memo: Memo::FirstDeath,
                round: Some(3),
            }]
        );
    }

    /// S3's plan, E5: a memo goes to the human seat of a Probation match, once,
    /// on its own feed with its payload; never to another seat, never twice,
    /// never in a `custom` match; and a beacon the seat recycled is no dark
    /// Stake, though the sim reports its death as `beacon_destroyed`.
    #[test]
    fn a_memo_is_the_human_seats_once_and_never_a_recycles() {
        use crate::probation::{Memo, Preset};
        use pharmakos_sim::events::{Event as SimEvent, EventKind};
        use pharmakos_sim::knowledge::AssetId;
        let of = |kind: EventKind, seat: u8, subject: Option<AssetId>| SimEvent {
            tick: Tick::new(9),
            seq: 0,
            kind,
            seat: Some(SeatId::new(seat)),
            subject,
            at: None,
            value: 0,
            told_at: None,
            knower: None,
        };
        let memos = |surface: &Surface| -> Vec<(Option<Memo>, crate::fog::Audience)> {
            surface
                .feed()
                .events()
                .iter()
                .filter(|event| event.kind.name() == crate::probation::LEDGER_MEMO_KIND)
                .map(|event| (event.memo, event.audience.clone()))
                .collect()
        };
        let recycled =
            AssetId::of_beacon(pharmakos_sim::tables::BeaconId::new(3)).expect("a beacon id");
        let lost =
            AssetId::of_beacon(pharmakos_sim::tables::BeaconId::new(5)).expect("a beacon id");

        let mut probation = surface().with_preset(Preset::Probation, Some(SeatId::new(0)));
        for event in [
            of(EventKind::CommanderDied, 1, None),
            of(EventKind::CommanderDied, 0, None),
            of(EventKind::CommanderDied, 0, None),
            of(EventKind::BeaconRecycled, 0, Some(recycled)),
            of(EventKind::BeaconDestroyed, 0, Some(recycled)),
            of(EventKind::BeaconBrownedOut, 0, None),
            of(EventKind::BeaconBrownedOut, 0, None),
        ] {
            probation
                .issue_memo(&event, Ms::new(1_000), &[])
                .expect("issued or not");
        }
        let seat_0 = crate::fog::Audience::Private(SeatId::new(0));
        assert_eq!(
            memos(&probation),
            vec![
                (Some(Memo::FirstDeath), seat_0.clone()),
                (Some(Memo::PowerShortfall), seat_0),
            ]
        );
        assert_eq!(
            held_memos(&probation, 0),
            vec![Memo::FirstDeath, Memo::PowerShortfall]
        );
        // A beacon lost to the world, not recycled, is a dark Stake.
        probation
            .issue_memo(
                &of(EventKind::BeaconDestroyed, 0, Some(lost)),
                Ms::new(2_000),
                &[],
            )
            .expect("issued");
        assert_eq!(
            memos(&probation).last(),
            Some(&(
                Some(Memo::DarkStake),
                crate::fog::Audience::Private(SeatId::new(0))
            ))
        );
        // A new segment: every memo the seat holds stays issued.
        probation.begin_segment(2, 0);
        for kind in [
            EventKind::BeaconDestroyed,
            EventKind::CommanderDied,
            EventKind::BeaconBrownedOut,
        ] {
            probation
                .issue_memo(&of(kind, 0, Some(lost)), Ms::new(2_000), &[])
                .expect("nothing to issue");
        }
        assert!(
            memos(&probation).is_empty(),
            "once a match, not once a segment"
        );

        // A seat the same batch eliminates gets no dark Stake: its drones
        // disband rather than re-home.
        let mut ended = surface().with_preset(Preset::Probation, Some(SeatId::new(0)));
        ended
            .issue_memo(
                &of(EventKind::BeaconDestroyed, 0, Some(lost)),
                Ms::new(1_000),
                &[SeatId::new(0)],
            )
            .expect("nothing to issue");
        assert!(
            memos(&ended).is_empty(),
            "no dark Stake for an eliminated seat"
        );

        let mut custom = surface().with_preset(Preset::Custom, Some(SeatId::new(0)));
        custom
            .issue_memo(&of(EventKind::CommanderDied, 0, None), Ms::new(1_000), &[])
            .expect("nothing to issue");
        assert!(memos(&custom).is_empty(), "a custom match issues no memo");
    }

    /// S4's slice 1: a segment's `fired_on_card` events are counted by Sentry
    /// (its seat and where it stands), card and whose unit the gun opened on,
    /// in ascending order; the person's Sentry first opening on the person's
    /// own unit issues the friendly-fire memo, once; and an event with no
    /// place is the sim and this crate disagreeing.
    #[test]
    fn a_segments_sentry_fire_is_counted_and_the_first_on_its_own_issues_the_memo() {
        use crate::probation::{Memo, Preset};
        use pharmakos_sim::events::EventKind;
        use pharmakos_sim::knowledge::Position;
        use pharmakos_sim::math::fixed::Fx;
        let at = |x: i16, y: i16| {
            Position::from_array([Fx::from_voxels(x), Fx::from_voxels(y), Fx::from_voxels(7)])
        };
        let fired = |seat: u8, place: Option<Position>, card: i64, target_seat: i64| {
            pharmakos_sim::events::Event {
                tick: Tick::new(9),
                seq: 0,
                kind: EventKind::FiredOnCard,
                seat: Some(SeatId::new(seat)),
                subject: None,
                at: place,
                value: card | (6 << 8) | (target_seat << 16) | (1 << 24),
                told_at: None,
                knower: None,
            }
        };
        let mut surface = surface().with_preset(Preset::Probation, Some(SeatId::new(0)));
        for event in [
            fired(0, Some(at(20, 5)), 1, 1),
            fired(0, Some(at(20, 5)), 1, 0),
            fired(0, Some(at(3, 9)), 2, 0),
            fired(1, Some(at(3, 9)), 1, 0),
            fired(0, Some(at(20, 5)), 1, 0),
        ] {
            surface
                .note_for_the_recap(&event, crate::surface::Told::AsItHappened)
                .expect("counted");
            surface
                .issue_memo(&event, Ms::new(1_000), &[])
                .expect("issued or not");
        }
        // Seat, place, card, then the openings on its own units and on others'.
        let counted: Vec<(u8, [i32; 3], u8, u32, u32)> = surface
            .segment_sentry_fire
            .iter()
            .map(|((seat, at, _machine, card, _reading), (own, other))| {
                (*seat, *at, *card, *own, *other)
            })
            .collect();
        assert_eq!(
            counted,
            vec![
                (0, [3, 9, 7], 2, 1, 0),
                (0, [20, 5, 7], 1, 2, 1),
                (1, [3, 9, 7], 1, 0, 1),
            ]
        );
        let issued: Vec<(Option<Memo>, String)> = surface
            .feed()
            .events()
            .iter()
            .filter(|event| event.kind.name() == crate::probation::LEDGER_MEMO_KIND)
            .map(|event| (event.memo, event.text.clone()))
            .collect();
        assert_eq!(
            issued,
            vec![(
                Some(Memo::FriendlyFire),
                crate::strings::memo_friendly_fire(false)
            )],
            "once, at the first opening on the person's own unit"
        );
        assert_eq!(
            surface
                .note_for_the_recap(&fired(0, None, 1, 0), crate::surface::Told::AsItHappened)
                .expect_err("a Sentry stands somewhere")
                .code(),
            Code::Internal
        );
        // A card past what a rote holds is refused here, as the save would
        // refuse a record that held it.
        for card in [0, 9, 255] {
            assert_eq!(
                surface
                    .note_for_the_recap(
                        &fired(0, Some(at(20, 5)), card, 0),
                        crate::surface::Told::AsItHappened
                    )
                    .expect_err("no such card")
                    .code(),
                Code::Internal,
                "card {card}"
            );
        }
    }

    /// A segment end the bus dropped loses its record, and what was counted
    /// for that record with it, the events that survived its closing drain
    /// included: the lost round's failed steps and Sentry fire are gone when
    /// the next segment opens, and are not carried into its recap.
    #[test]
    fn a_lost_segment_end_takes_what_was_counted_for_it() {
        use pharmakos_sim::events::EventKind;
        use pharmakos_sim::knowledge::Position;
        use pharmakos_sim::math::fixed::Fx;
        use pharmakos_sim::runner::MatchPhase;
        let of = |kind: EventKind, value: i64| pharmakos_sim::events::Event {
            tick: Tick::new(9),
            seq: 0,
            kind,
            seat: Some(SeatId::new(0)),
            subject: None,
            at: Some(Position::from_array([
                Fx::from_voxels(4),
                Fx::from_voxels(5),
                Fx::from_voxels(6),
            ])),
            value,
            told_at: None,
            knower: None,
        };
        let mut surface = surface();
        surface
            .note_for_the_recap(
                &of(EventKind::StepFailed, 1),
                crate::surface::Told::AsItHappened,
            )
            .expect("counted");
        surface
            .note_for_the_recap(
                &of(EventKind::FiredOnCard, 1 | (6 << 8) | (1 << 24)),
                crate::surface::Told::AsItHappened,
            )
            .expect("counted");
        assert_eq!(surface.segment_failures.len(), 1);
        assert_eq!(surface.segment_sentry_fire.len(), 1);
        // The recap opened, three events were dropped, and no `segment_ended`
        // arrived for round 1.
        surface
            .take_drops(3, MatchPhase::Recap, 1, false)
            .expect("the drops are counted");
        assert_eq!(surface.recap_loss().map(|lost| lost.dropped), Some(3));
        // The drain's surviving events are read after its drops are counted.
        surface
            .note_for_the_recap(
                &of(EventKind::StepFailed, 1),
                crate::surface::Told::AsItHappened,
            )
            .expect("counted");
        surface
            .note_for_the_recap(
                &of(EventKind::FiredOnCard, 2 | (6 << 8) | (1 << 24)),
                crate::surface::Told::AsItHappened,
            )
            .expect("counted");
        assert_eq!(surface.segment_failures.len(), 2);
        assert_eq!(surface.segment_sentry_fire.len(), 2);
        surface.begin_segment(2, 0);
        assert!(surface.segment_failures.is_empty(), "gone with the record");
        assert!(
            surface.segment_sentry_fire.is_empty(),
            "gone with the record"
        );
    }

    /// S3's plan, E5, the fourth memo (`gwr`): the human seat's first licence
    /// awarded issues `first_licence` once a match, on its own feed; another
    /// seat's award issues nothing, and a licence voided is no award.
    #[test]
    fn the_first_licence_issues_its_memo_once() {
        use crate::probation::{Memo, Preset};
        use pharmakos_sim::events::EventKind;
        let of = |kind, seat: u8| pharmakos_sim::events::Event {
            tick: Tick::new(9),
            seq: 0,
            kind,
            seat: Some(SeatId::new(seat)),
            subject: None,
            at: None,
            value: 1,
            told_at: None,
            knower: None,
        };
        let mut probation = surface().with_preset(Preset::Probation, Some(SeatId::new(0)));
        for event in [
            of(EventKind::LicenceAwarded, 1),
            of(EventKind::LicenceVoided, 0),
            of(EventKind::LicenceAwarded, 0),
            of(EventKind::LicenceAwarded, 0),
        ] {
            probation
                .issue_memo(&event, Ms::new(1_000), &[])
                .expect("issued or not");
        }
        let issued: Vec<(Option<Memo>, String)> = probation
            .feed()
            .events()
            .iter()
            .filter(|event| event.kind.name() == crate::probation::LEDGER_MEMO_KIND)
            .map(|event| (event.memo, event.text.clone()))
            .collect();
        assert_eq!(
            issued,
            vec![(
                Some(Memo::FirstLicence),
                String::from(
                    "Notice of licence. You ran Generators on two vents at settlement. You may \
                     now queue a Resonance Spire at any of your beacons."
                )
            )]
        );
    }

    /// The words of a refused advised safe playbook (S3's `vcap`): the rows a
    /// report lists, singular and plural, and each entry of the report's
    /// `left_out` field (S3's `leftout`), its count and `max` as sent: rows
    /// alone, an `I0007` among them, say nothing was left out; and an entry
    /// of a code with none listed (an `I0003` past the size budget) names no
    /// cap (fix pass 1).
    #[test]
    fn a_refusal_says_what_a_capped_report_lists() {
        use pharmakos_proto::gp::api::v1::{Diagnostic, LeftOut, VerifyReport};
        let row = |code: &str| Diagnostic {
            code: code.to_owned(),
            ..Diagnostic::default()
        };
        let gap = |code: &str| LeftOut {
            code: code.to_owned(),
            count: 2,
            max: 7,
            severity: 1,
        };
        let report = |codes: &[&str], gaps: &[&str]| VerifyReport {
            diagnostics: codes.iter().map(|code| row(code)).collect(),
            left_out: gaps.iter().map(|code| gap(code)).collect(),
            ..VerifyReport::default()
        };
        let q = |code: &str| {
            pharmakos_proto::json::grammar::quoted(code)
                .as_str()
                .to_owned()
        };
        assert_eq!(
            super::listed_words(&report(&["E0109"], &[])).as_str(),
            "1 diagnostic"
        );
        assert_eq!(
            super::listed_words(&report(&["E0109", "E0110"], &[])).as_str(),
            "2 diagnostics"
        );
        let mut one: Vec<&str> = vec!["E0303"; 7];
        one.push("I0007");
        assert_eq!(
            super::listed_words(&report(&one, &[])).as_str(),
            "8 diagnostics",
            "rows alone say nothing was left out"
        );
        assert_eq!(
            super::listed_words(&report(&one, &["E0303"])).as_str(),
            format!(
                "8 diagnostics listed, and 2 more {} past the 7 of one code a report lists",
                q("E0303")
            )
        );
        one.push("I0007");
        assert_eq!(
            super::listed_words(&report(&one, &["E0303", "W0702"])).as_str(),
            format!(
                "9 diagnostics listed, and 2 more {} past the 7 of one code a report lists; 2 {} \
                 left out with none of it listed",
                q("E0303"),
                q("W0702")
            )
        );
        // Past the size budget: `E0110` listed, every `I0003` left out.
        let past = report(&["E0110", "I0007"], &["I0003"]);
        let words = super::listed_words(&past);
        assert_eq!(
            words.as_str(),
            format!(
                "2 diagnostics listed, and 2 {} left out with none of it listed",
                q("I0003")
            )
        );
        assert!(
            !words.as_str().contains("of one code"),
            "{}",
            words.as_str()
        );
    }

    /// M5's `study4`: each of the sim's study events, its value's bits as
    /// the sim writes them, is read into the recap's rows exactly, a Stake
    /// named by its ordinal and a challenge's Stake found by its place; a
    /// bench closed twice and a Stake's challenges are each one row; and a
    /// challenge passed is counted for the view at its Stake.
    #[test]
    fn the_study_events_are_read_into_the_recaps_rows_by_their_bits() {
        use super::StudyNote;
        use pharmakos_sim::events::{Event, EventKind};
        use pharmakos_sim::knowledge::{AssetId, Position};
        use pharmakos_sim::study::Line;
        use pharmakos_sim::tables::BeaconId;
        let mut surface = hosted();
        let world = surface.host().expect("hosted").world();
        let row = world
            .beacons()
            .row_of_ordinal(SeatId::new(0), 0)
            .expect("seat 0's core");
        let core = *world.beacons().ids().get(row).expect("the core's id");
        let place = Position::from_array(
            *world
                .beacons()
                .positions()
                .get(row)
                .expect("the core's place"),
        );
        let stake = AssetId::of_beacon(BeaconId::new(core)).expect("a beacon's asset");
        let event = |kind: EventKind, subject: AssetId, at: Option<Position>, value: i64| Event {
            tick: Tick::new(5),
            subject: Some(subject),
            at,
            value,
            ..sim_event(kind, Some(0))
        };
        let machine = AssetId::new(0x00F0_0001);
        for told in [
            event(
                EventKind::ProofEntered,
                stake,
                None,
                i64::from(Line::Kin.id()) | (1 << 8) | (1_234 << 16),
            ),
            event(EventKind::BookClean, stake, Some(place), 300),
            event(EventKind::StakeCountersigned, stake, Some(place), 120),
            event(
                EventKind::BenchLost,
                stake,
                Some(place),
                i64::from(Line::Judgement.id()) | (45 << 8),
            ),
            event(
                EventKind::ChallengePassed,
                machine,
                Some(place),
                7 | (1 << 32),
            ),
            event(
                EventKind::BenchLost,
                stake,
                Some(place),
                i64::from(Line::Judgement.id()) | (5 << 8),
            ),
            event(EventKind::ChallengePassed, machine, Some(place), 8),
        ] {
            surface
                .note_study(&told, crate::surface::Told::AsItHappened)
                .expect("a study event the sim writes");
        }
        let seat = SeatId::new(0);
        assert_eq!(
            surface.segment_study,
            vec![
                StudyNote::Entered {
                    seat,
                    line: Line::Kin,
                    proof: 1_234,
                    steps: 1,
                },
                StudyNote::CleanBook {
                    seat,
                    stake: Some(0),
                    proof: 300,
                },
                StudyNote::Countersigned {
                    seat,
                    stake: Some(0),
                    proof: 120,
                },
                StudyNote::BenchLost {
                    seat,
                    stake: Some(0),
                    line: Line::Judgement,
                    times: 2,
                    loose: 50,
                },
                StudyNote::Challenges {
                    seat,
                    stake: Some(0),
                    passed: 2,
                    kept: 1,
                },
            ]
        );
        assert_eq!(surface.views.challenges_passed(core), 2);
    }

    /// The opening Lull of a casual match of one `segment_ms` Push a round
    /// in which seat 0's commander stands two voxels from a Sentry of seat 1's
    /// six east of its core, the Sentry and the core standing down by the
    /// rotes installed for them: the match, the Sentry's voxel and the core's.
    fn beside_an_enemy_sentry(segment_ms: i32) -> (Surface, [i32; 3], [i32; 3]) {
        use pharmakos_sim::rote::{Act, Card, Machine, Reading};
        use pharmakos_sim::runner::Runner;
        use pharmakos_sim::snapshot::Snapshot;
        use pharmakos_sim::tables::{BeaconId, StructureKind};
        let mut config = short_config();
        config.match_settings.segment_lengths_ms = vec![segment_ms];
        let mut runner = Runner::new(pharmakos_sim::world::World::new(&config).expect("a world"))
            .expect("a runner");
        let world = runner.world_mut();
        let (_, core, at) = seat_one_core(world);
        let core = BeaconId::new(core);
        let here = crate::view::voxel_of(at);
        let [gun, beside] = [6, 8].map(|east| world.standing_point([here.x + east, here.y, 0]));
        world
            .raise_structure(SeatId::new(1), core, StructureKind::Sentry, gun)
            .expect("a Sentry");
        for machine in [Machine::Structure(StructureKind::Sentry), Machine::Core] {
            let quiet = Card {
                when: Reading::MotionInArc,
                act: Act::HoldFire,
            };
            world
                .install_rote(core, machine, &[quiet])
                .expect("the rote installs");
        }
        let commander = world.commander_of(SeatId::new(0)).expect("a commander");
        assert!(world.place_unit_directly(commander, beside));
        let saved = Snapshot::capture(runner.world())
            .expect("between ticks")
            .to_bytes()
            .expect("it encodes");
        let mut host = crate::host::Host::open(&config, None).expect("a match");
        host.resume(&saved).expect("it resumes");
        let mut surface = Surface::new(
            "m-0001",
            config.match_seed,
            config.rules.clone(),
            FogPolicy::casual(),
            &[SeatId::new(0), SeatId::new(1)],
        )
        .expect("a match id");
        surface.attach(host).expect("attached");
        surface
            .set_phase_remaining_ms(Ms::new(300_000))
            .expect("a custom match takes a countdown");
        surface.open_lull().expect("the opening Lull");
        let gun = crate::view::voxel_of(gun);
        (surface, [gun.x, gun.y, gun.z], [here.x, here.y, here.z])
    }

    /// What `compose_tamper` answers `token` for `act` at `at`.
    fn composed(surface: &mut Surface, token: &Token, at: [i32; 3], act: &str) -> Json {
        let [x, y, z] = at;
        surface.call(
            Some(token),
            &request(
                "compose_tamper",
                &format!(r#"{{"at":{{"x":{x},"y":{y},"z":{z}}},"act":"{act}"}}"#),
            ),
            &Blind,
        )
    }

    /// Seal, for `token`, the one visit a `compose_tamper` answer writes, its
    /// act put back in the playbook file's own spelling.
    fn seal_the_visit(surface: &mut Surface, token: &Token, answer: &Json) {
        let written = |key: &str| {
            let value = answer.get(key).expect("the answer's member");
            pharmakos_proto::json::write(value).trim_end().to_owned()
        };
        let row = written("row")
            .replace("strip_machine", "STRIP_MACHINE")
            .replace("strip_stake", "STRIP_STAKE");
        let playbook = format!(
            concat!(
                r#"{{"schema_version":{{"major":1}},"meta":{{"title":"Strip","author_kind":"HUMAN"}},"#,
                r#""kind":"PLAYBOOK","declarative":{{"route":[{{"label":"strip","interface":"#,
                r#"{{"beacon":{{"beacon_id":{}}},"rows":[{{"tamper":{}}}]}}}}]}},"#,
                r#""fallback":{{"hold":{{"at":{{"beacon_anchor":{{"safest":{{}}}}}}}}}}}}"#
            ),
            written("beacon_id"),
            row
        );
        let text = pharmakos_proto::json::write(&Json::String(playbook))
            .trim_end()
            .to_owned();
        let sealed = surface.call(
            Some(token),
            &request("submit_plan", &format!(r#"{{"playbook_jsonc":{text}}}"#)),
            &Blind,
        );
        assert_eq!(
            result(&sealed).get("accepted"),
            Some(&Json::Bool(true)),
            "{sealed:?}"
        );
    }

    /// The recap's prose as `token` is told it.
    fn recap_prose(surface: &mut Surface, token: &Token) -> String {
        let told = result(&surface.call(Some(token), &request("get_recap", "{}"), &Blind));
        match told.get("prose") {
            Some(Json::String(prose)) => prose.clone(),
            other => panic!("a recap has prose: {other:?}"),
        }
    }

    /// The entities of every kind that carry the member `key`, as `seat` is
    /// shown them.
    fn with_member(surface: &mut Surface, seat: u8, key: &str) -> Vec<Json> {
        ["unit", "beacon", "structure"]
            .into_iter()
            .flat_map(|kind| seen_of(surface, seat, kind))
            .filter(|entity| entity.get(key).is_some())
            .collect()
    }

    /// M6's `tamp4a`, end to end: the visit `compose_tamper` writes from a
    /// click on an enemy's Sentry is sealed and played; the view tells the
    /// toucher's own seat what its commander is doing and how long is left,
    /// and the Stake's own seat that its gun is stripped and its Stake in
    /// doubt, and neither seat the other's; and each recap tells its own side.
    #[test]
    fn a_strip_is_composed_played_shown_and_told_to_each_side() {
        let (mut surface, gun, core) = beside_an_enemy_sentry(20_000);
        let [ours, theirs] = [0, 1].map(|seat| seat_token(&mut surface, seat));
        let answer = result(&composed(&mut surface, &ours, gun, "strip_machine"));
        seal_the_visit(&mut surface, &ours, &answer);
        assert!(surface.begin_push().expect("the Push begins"));
        let mut shown: Vec<(bool, Json)> = Vec::new();
        while surface.step().expect("a tick").is_some() {
            let hand = surface
                .host()
                .expect("hosted")
                .world()
                .hand_at_work(SeatId::new(0));
            let Some(hand) = hand else {
                continue;
            };
            if shown.iter().any(|(working, _)| *working == hand.working) {
                continue;
            }
            assert!(
                with_member(&mut surface, 1, "hand_work").is_empty(),
                "the Stake's seat is never told the clock"
            );
            let units = with_member(&mut surface, 0, "hand_work");
            let [unit] = units.as_slice() else {
                panic!("one commander works: {units:?}");
            };
            shown.push((
                hand.working,
                unit.get("hand_work").expect("its work").clone(),
            ));
        }
        let [x, y, z] = gun;
        let work = |title: &str, working: bool, left_ms: i32| {
            pharmakos_proto::json::read(&format!(
                r#"{{"beacon_id":"e_01","at":{{"x":{x},"y":{y},"z":{z}}},"act":"strip_machine","working":{working},"left_ms":{left_ms},"title":"{title}"}}"#
            ))
            .expect("JSON")
        };
        assert_eq!(
            shown,
            [
                (false, work("About to strip a Sentry", false, 1_500)),
                (true, work("Stripping a Sentry", true, 8_000)),
            ]
        );
        for key in ["in_doubt", "stripped"] {
            assert!(
                with_member(&mut surface, 0, key).is_empty(),
                "`{key}` is the Stake's own seat's alone"
            );
            let told = with_member(&mut surface, 1, key);
            let [entity] = told.as_slice() else {
                panic!("one `{key}`: {told:?}");
            };
            assert_eq!(entity.get(key), Some(&Json::Bool(true)));
            let [x, y, z] = if key == "in_doubt" { core } else { gun };
            let at = pharmakos_proto::json::read(&format!(r#"{{"x":{x},"y":{y},"z":{z}}}"#))
                .expect("JSON");
            assert_eq!(entity.get("at"), Some(&at), "{key}");
        }
        assert!(with_member(&mut surface, 1, "hand_work").is_empty());
        let (us, them) = (
            recap_prose(&mut surface, &ours),
            recap_prose(&mut surface, &theirs),
        );
        assert!(
            us.contains(&format!(
                "your commander stripped the Sentry at ({x}, {y}, {z}), of their Stake e_01."
            )),
            "{us}"
        );
        assert!(
            !us.contains("mark against") && !us.contains("in doubt"),
            "{us}"
        );
        assert!(
            them.contains("A mark against b_00 at ")
                && them.contains(&format!(
                    "the commander of seat 0 was seen at work at your Sentry at ({x}, {y}, {z})."
                ))
                && them.contains("Still in doubt: b_00."),
            "{them}"
        );
        assert!(!them.contains("your commander stripped"), "{them}");
    }

    /// Work the Push's end breaks is told after the segment has ended, in its
    /// closing tick, and joins that segment's record (M6's `tamp4a`); the mark
    /// it left is the Stake's own seat's, in doubt still. The next Lull's save,
    /// through its file, passes every check a resume makes, and the resumed
    /// match tells each side the same.
    #[test]
    fn work_the_pushs_end_breaks_is_in_the_recap_of_that_push() {
        use super::TamperTold;
        use pharmakos_sim::tamper::{Broken, BrokenBy};
        let (mut surface, _, core) = beside_an_enemy_sentry(12_000);
        let [ours, theirs] = [0, 1].map(|seat| seat_token(&mut surface, seat));
        let answer = result(&composed(&mut surface, &ours, core, "strip_stake"));
        seal_the_visit(&mut surface, &ours, &answer);
        assert!(surface.begin_push().expect("the Push begins"));
        while surface.step().expect("a tick").is_some() {}
        let facts = surface.recap.as_ref().expect("a record");
        let tampering = facts.tampering.as_ref().expect("its tampering");
        assert_eq!(tampering.doubt, [(SeatId::new(1), 0)]);
        let broken = tampering
            .notes
            .iter()
            .find_map(|note| match note.told {
                TamperTold::Broken(Broken { left, by }) => {
                    Some((note.after, note.stake, left > 0, by))
                }
                _ => None,
            })
            .expect("the work broke");
        assert_eq!(
            broken,
            (facts.ticks, Some(1), true, Some(BrokenBy::Stopped))
        );
        let us = recap_prose(&mut surface, &ours);
        assert!(
            us.contains("Your commander's work at their Stake e_01 was broken at 12 s, with ")
                && us.contains(" of it left: its orders there ended."),
            "{us}"
        );
        let them = recap_prose(&mut surface, &theirs);
        assert!(
            them.contains("was seen at work at its key-core.")
                && them.contains("Still in doubt: b_00."),
            "{them}"
        );

        assert!(surface.end_recap().expect("the recap ends"));
        surface.open_lull().expect("round 2's Lull");
        let told = [&ours, &theirs].map(|token| recap_prose(&mut surface, token));
        assert!(told[0].contains("was broken at 12 s") && told[1].contains("in doubt: b_00"));
        let mut resumed = resumed_through_its_file(&surface, 12_000);
        let again = [0, 1].map(|seat| {
            let token = seat_token(&mut resumed, seat);
            recap_prose(&mut resumed, &token)
        });
        assert_eq!(again, told);
    }

    /// `surface`, in a Lull of a match of one `segment_ms` Push a round, saved
    /// as its file carries it and resumed by a fresh host.
    fn resumed_through_its_file(surface: &Surface, segment_ms: i32) -> Surface {
        let mut config = short_config();
        config.match_settings.segment_lengths_ms = vec![segment_ms];
        let text = crate::save::Save {
            stamp: crate::save::Stamp::current(config.rules.rules_hash()),
            config: crate::serve::Config {
                match_id: String::from("m-0001"),
                seed: config.match_seed,
                seats: config.seats,
                human_seat: None,
                segment_lengths_ms: vec![segment_ms],
                round_limit: config.match_settings.round_limit,
                preset: crate::probation::Preset::Custom,
                first_round: None,
                doctrines: Vec::new(),
            },
            doctrines: Vec::new(),
            state: surface.lull_save().expect("a Lull saves"),
        }
        .render();
        let saved = crate::save::Save::parse(&text).expect("its own file");
        let continuation = crate::save::Continuation {
            generation: 1,
            last_tick: 0,
        };
        let seats = [SeatId::new(0), SeatId::new(1)];
        Surface::new(
            "m-0001",
            config.match_seed,
            config.rules.clone(),
            FogPolicy::casual(),
            &seats,
        )
        .expect("a match id")
        .resume(
            crate::host::Host::open(&config, None).expect("a match"),
            &saved.state,
            continuation,
        )
        .expect("the save resumes")
    }

    /// `compose_tamper` answers from what the seat has seen (M6's `tamp4a`):
    /// a gun or its Stake by their columns at any height; a whole Stake from
    /// a gun's column too; one machine never on a Stake's own column; one
    /// answer for an empty column, the seat's own machines and an enemy's gun
    /// it has not seen; and a remembered gun as one in sight.
    #[test]
    fn compose_tamper_answers_only_what_the_seat_has_seen() {
        let (mut surface, gun, core) = beside_an_enemy_sentry(20_000);
        let [ours, theirs] = [0, 1].map(|seat| seat_token(&mut surface, seat));
        let [x, y, z] = gun;
        let visit = |act: &str, machine: &str, title: &str| {
            pharmakos_proto::json::read(&format!(
                r#"{{"beacon_id":"e_01","row":{{"act":"{act}"{machine}}},"title":"{title}"}}"#
            ))
            .expect("JSON")
        };
        let bare = |answer: &Json| match result(answer) {
            Json::Object(entries) => Json::Object(
                entries
                    .into_iter()
                    .filter(|(key, _)| key != "_status")
                    .collect(),
            ),
            other => panic!("an answer: {answer:?}, {other:?}"),
        };
        assert_eq!(
            bare(&composed(
                &mut surface,
                &ours,
                [x, y, z + 9],
                "strip_machine"
            )),
            visit(
                "strip_machine",
                &format!(r#","machine":{{"x":{x},"y":{y},"z":{z}}}"#),
                &format!("Strip the Sentry at ({x}, {y})")
            )
        );
        for at in [gun, core] {
            assert_eq!(
                bare(&composed(&mut surface, &ours, at, "strip_stake")),
                visit("strip_stake", "", "Strip the Stake e_01")
            );
        }
        for (at, act) in [(core, "strip_machine"), (gun, "spare"), (gun, "")] {
            let answer = composed(&mut surface, &ours, at, act);
            assert_eq!(code(&answer), "INVALID_ARGUMENT", "{answer:?}");
        }
        let empty = composed(&mut surface, &ours, [x + 1, y, z], "strip_machine");
        assert_eq!(code(&empty), "NOT_FOUND");
        let own = composed(&mut surface, &theirs, gun, "strip_machine");
        assert_eq!(own.get("error"), empty.get("error"), "its own gun");

        // Under the fog: one it has not seen answers as an empty column, and
        // one it remembers as one in sight.
        let (mut fogged, sentry, _) = seat_one_armed(FogPolicy::fogged(), false);
        let token = seat_token(&mut fogged, 0);
        for act in ["strip_machine", "strip_stake"] {
            let unseen = composed(&mut fogged, &token, sentry, act);
            assert_eq!(unseen.get("error"), empty.get("error"), "{act}");
        }
        let (mut remembers, [_, sentry]) = remembering_guns();
        let token = seat_token(&mut remembers, 0);
        let answer = bare(&composed(
            &mut remembers,
            &token,
            [sentry.x, sentry.y, sentry.z],
            "strip_machine",
        ));
        let [x, y, z] = [sentry.x, sentry.y, sentry.z];
        assert_eq!(
            answer,
            visit(
                "strip_machine",
                &format!(r#","machine":{{"x":{x},"y":{y},"z":{z}}}"#),
                &format!("Strip the Sentry at ({x}, {y})")
            )
        );
    }

    /// Round 2's Lull of a fogged match, one second in, whose seat 0 remembers
    /// of seat 1's exactly `seen`, all far from anything of its own: each a
    /// Stake or a Sentry, its id, its column east of seat 1's core and the
    /// tick it was seen at. The match, and the core's voxel.
    fn remembering_only(seen: &[(bool, u32, i16, u32)]) -> (Surface, [i32; 3]) {
        use pharmakos_sim::knowledge::{AssetId, AssetKind};
        use pharmakos_sim::math::fixed::Fx;
        use pharmakos_sim::snapshot::Snapshot;
        use pharmakos_sim::tables::{BeaconId, NO_BLUEPRINT, StructureId, StructureKind};
        let (bytes, core_at, _) = remembered();
        let mut snapshot = Snapshot::from_bytes(bytes).expect("the once-built snapshot decodes");
        let mut rows: Vec<(u32, AssetKind, u8, [Fx; 3], u32)> = seen
            .iter()
            .map(|(is_stake, id, east, seen_at)| {
                let mut at = *core_at;
                at[0] = at[0].saturating_add(Fx::from_voxels(*east));
                let (asset, kind, blueprint) = if *is_stake {
                    let asset = AssetId::of_beacon(BeaconId::new(*id));
                    (asset, AssetKind::Beacon, NO_BLUEPRINT)
                } else {
                    let asset = AssetId::of_structure(StructureId::new(*id));
                    (asset, AssetKind::Structure, StructureKind::Sentry.id())
                };
                (
                    asset.expect("an asset").raw(),
                    kind,
                    blueprint,
                    at,
                    *seen_at,
                )
            })
            .collect();
        rows.sort_unstable_by_key(|row| row.0);
        snapshot.sighting_seat = vec![0; rows.len()];
        snapshot.sighting_owner = vec![1; rows.len()];
        snapshot.sighting_asset = rows.iter().map(|row| row.0).collect();
        snapshot.sighting_kind = rows.iter().map(|row| row.1.id()).collect();
        snapshot.sighting_blueprint = rows.iter().map(|row| row.2).collect();
        snapshot.sighting_at = rows.iter().flat_map(|row| row.3.map(Fx::raw)).collect();
        snapshot.sighting_seen_at = rows.iter().map(|row| row.4).collect();
        snapshot.sighting_told = rows.iter().map(|row| row.4).collect();
        let seats = [SeatId::new(0), SeatId::new(1)];
        let fogged = FogPolicy::fogged();
        let mut surface = Surface::new("m-0001", 0x0000_0000_ca5c_aded, rules(), fogged, &seats)
            .expect("a match id");
        surface
            .attach(crate::host::Host::open(&short_config(), None).expect("a match"))
            .expect("attached");
        surface
            .host_mut()
            .expect("hosted")
            .resume(&snapshot.to_bytes().expect("it encodes"))
            .expect("the edited snapshot resumes");
        surface
            .set_phase_remaining_ms(Ms::new(300_000))
            .expect("a custom match takes a countdown");
        surface.open_lull().expect("round 2's Lull");
        let at = crate::view::voxel_of(*core_at);
        (surface, [at.x, at.y, at.z])
    }

    /// `compose_tamper` from memory names what the seat last saw on a column
    /// (a review's finding): a Stake raised where an older one fell, a gun
    /// raised where a Stake fell, and never the fallen one; a gun's nearest
    /// Stake is chosen among those alone; and where no Stake of the gun's
    /// seat is known, it says so.
    #[test]
    fn compose_tamper_names_what_was_last_seen_on_a_column() {
        let of = |surface: &mut Surface, [x, y, z]: [i32; 3], east: i32, act: &str| {
            let token = seat_token(surface, 0);
            let at = [x + east, y, z];
            let answer = composed(surface, &token, at, act);
            match result(&answer).get("beacon_id") {
                Some(Json::String(name)) => name.clone(),
                _ => code(&answer),
            }
        };
        let handle = |surface: &Surface, id: u32| {
            surface
                .views
                .foreign_beacon_handle(crate::fog::Viewer::Seat(SeatId::new(0)), id)
                .expect("a remembered Stake has a handle")
        };
        // The older Stake has the lower id, so it is first in the table.
        let (mut surface, core) =
            remembering_only(&[(true, 900, 0, 3), (true, 901, 0, 9), (false, 900, 4, 9)]);
        let standing = handle(&surface, 901);
        assert_ne!(standing, handle(&surface, 900));
        for (east, act) in [(0, "strip_stake"), (4, "strip_stake"), (4, "strip_machine")] {
            assert_eq!(of(&mut surface, core, east, act), standing, "{east} {act}");
        }
        // A gun where a Stake fell, and that seat's other Stake further off.
        let (mut surface, core) =
            remembering_only(&[(true, 900, 0, 3), (false, 900, 0, 9), (true, 901, 8, 3)]);
        let standing = handle(&surface, 901);
        for act in ["strip_machine", "strip_stake"] {
            assert_eq!(of(&mut surface, core, 0, act), standing, "{act}");
        }
        // A gun, and no Stake of its seat's.
        let (mut surface, core) = remembering_only(&[(false, 900, 0, 9)]);
        let token = seat_token(&mut surface, 0);
        let refused = composed(&mut surface, &token, core, "strip_machine");
        assert_eq!(code(&refused), "NOT_FOUND");
        let said = format!("{refused:?}");
        assert!(
            said.contains(crate::strings::NO_STAKE_OF_THE_GUNS),
            "{said}"
        );
    }

    /// A study event naming a line this build does not name is the sim's
    /// bug, said as one, never read as another line.
    #[test]
    fn a_study_event_on_an_unnamed_line_is_refused() {
        use pharmakos_sim::events::{Event, EventKind};
        let mut surface = hosted();
        let unnamed = Event {
            tick: Tick::new(5),
            seq: 0,
            kind: EventKind::ProofEntered,
            seat: Some(SeatId::new(0)),
            subject: None,
            at: None,
            value: 0x7F,
            told_at: None,
            knower: None,
        };
        assert_eq!(
            surface
                .note_study(&unnamed, crate::surface::Told::AsItHappened)
                .expect_err("no such line")
                .code(),
            Code::Internal
        );
    }
}
