// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Easy: the one difficulty the walking skeleton ships (spec section 14's
//! Easy column), as a built-in seat and as an advisor.
//!
//! [`Easy::play`] plays a seat nobody at this machine plays: it reads, scores,
//! composes, verifies and repairs, submits, and **ends by calling
//! `set_ready`** -- otherwise the lobby's Ready could never end a two-seat
//! Lull (T19 PR 1's finding 6, decisions-log item 112 (3)). When its own plan
//! fails its four repairs, or there is nothing worth doing, it submits its
//! own safe playbook.
//!
//! [`Easy::advise`] advises a seat a person plays: that seat's own safe
//! playbook, and one suggestion per template for the editor's wizard. It
//! writes nothing: the gateway's allow-list refuses an advisor every write
//! anyway, and the operator never tries one.
//!
//! # Easy's row, and what has no rules row
//!
//! Easy's evaluation units and thresholds are not tuning rows in
//! `rules/rules.v1.json` (the table has no operator block), so each is a
//! named constant below carrying a PLACEHOLDER that names its owner and stage
//! (AGENTS.md section 12). Everything the operator *scores* with -- costs,
//! kW ratings, yields, interface times, the sphere radius -- comes from the
//! rules text ([`crate::tuning`]).
//!
//! # What the last Push says, and what it cannot
//!
//! A built-in seat reads one thing from the last Push's feed: which of its
//! own route steps failed, which it reads against last round's own seal as
//! the gateway carried it into the Lull ([`CARRIED_DRAFT_ID`]) to leave out a
//! stone that failed. (It no longer reads whether its commander died: a seat
//! whose Keybearer dies plans no further round, decisions-log items 235 and
//! 236.) What the feed cannot show is one typed state,
//! `PushUnread`, never "nothing happened":
//!
//! * a Lull after the first whose feed shows no Push, as a Lull resumed from
//!   a save made before the save carried the last Push opens with one
//!   ([`PushUnread::Resumed`]);
//! * lines past the [`PAGES_MAX`] pages a round reads
//!   ([`PushUnread::PastPages`]).
//!
//! Under it Easy leaves out the stones it knows failed, and weighs every other stone as if it had not
//! failed; its "why" says which, and so does `gamectl host`'s standard error
//! ([`Played::failed_stones`]). A Lull resumed from a save of this build reads
//! the last Push as the live one did and seals what it would (lane `opsave`):
//! the save carries the Push's feed. Only a save made before it carried them
//! may seal another stone.
//!
//! # Who is still out
//!
//! A scout away from its seat's Stakes tells nothing until it is home, so a
//! Lull may open on a picture some scouts have yet to add to. The memo
//! ([`Played::why`]) says how many are out and how long ago the first of them
//! left, as the briefing's `units_out` tells it (`docs/design/sensing.md`,
//! section 3.2). It says nothing of what they may have seen, of where they
//! went or of any that fell, none of which the briefing tells, and nothing at
//! all while none is out. No play reads it.
//!
//! # The call budget, derived
//!
//! The budget is in **evaluation units** (spec section 14; decision C6), and
//! [`EASY_CALL_BUDGET`] is derived from them term by term rather than sized to
//! fit. Every call a round can make is in exactly one term:
//!
//! | term | calls |
//! |---|---|
//! | the fixed reads ([`FIXED_READS`]) | `get_status`, `get_briefing`, `get_economy_forecast`, `get_map_summary`, and at most [`PAGES_MAX`] pages each of `list_beacons`, `get_view` and `list_templates` |
//! | the last Push's feed ([`FEED_READS`]) | at most [`PAGES_MAX`] pages of `get_segment_feed`, read for the seat's own failed steps; a built-in seat's only |
//! | the tap probe ([`TAP_PROBE_CALLS`]) | one `resolve_refs` over every tap Easy could make, when there is one (the register's S1-15), and at most [`TAP_PROBE_VERIFIES`] QUICK `verify_plan`s, each over the pairs not yet answered, read through the report's typed `left_out` field (S3's `vcap` and `leftout`) |
//! | the guard probe ([`GUARD_PROBE_CALLS`]) | one `estimate_route` to the nearest own Defend beacon, so a post beside the core is never placed twice |
//! | the raid probe ([`RAID_PROBE_CALLS`]) | one `estimate_route` to the nearest own Attack beacon, so a raid post is never placed twice |
//! | the Survey probe ([`SURVEY_PROBE_CALLS`]) | one `estimate_route` to the nearest own Survey beacon, in a round whose enemy sightings are stale or missing, so a Survey post is never placed twice; a built-in seat's only |
//! | one estimate per candidate | [`EASY_CANDIDATES`] `estimate_route`, a placement's to a `covering` waypoint naming its feature, the guard post's and the raids' among them (a raid's by way of its post's site to its target) |
//! | the stepping stones ([`STONE_CALLS`]) | one `estimate_route` to a `toward` waypoint per placement whose `covering` was refused `NOT_FOUND`, at most [`STONE_TARGETS_MAX`]; a built-in seat's only |
//! | one instantiate per template | [`EASY_TEMPLATES`] `instantiate_template`, each with its own values, to read what it declares |
//! | the core's list ([`CORE_LIST_CALLS`]) | one `get_beacon` of the core, read at most once a round and shared ([`crate::reads`]) by the Sentry, for the Sentry targets a destroyed Sentry left on its list, the guns, for the autocannons and mortars it raises, the network, for its mandate and its cables, and the cables from the core to the Stakes beside it ([`crate::network::joins`]), for the same; a built-in seat's only |
//! | the Sentry ([`SENTRY_CALLS`]) | when one is to be raised ([`crate::sentry`]), one `compose_build_target` (to recycle one hemmed in, none); one `get_vocabulary`, the library's rotes, read at most once a round and shared with the guns ([`KIN_CALLS`]), for the kin-mark rote's install row when the view says the core may be vouched or is; then either, when the qualifying plan carries an arc warning on its row or its report does not read, one `patch_plan` taking the warning's Fix, one `verify_plan` of the turned plan and one `patch_plan` taking the step out, or, when the plan with its step does not qualify, one `patch_plan` and one `verify_plan` of the plan composed again without it (its repairs are the verifies' own); a built-in seat's only |
//! | the House ([`HOUSE_CALLS`]) | when a true `raise_house` card's House may be written ([`crate::house`]), one `compose_build_target`: at most one House a round, so one call; its offer is the last steps' own or the second seal, which the commit's unspent submits pay for; a built-in seat's only |
//! | the last steps ([`NETWORK_CALLS`]) | when the guns have a rote to install ([`crate::guns`]) or the core's record holds a vouch and a partner Stake is found ([`crate::network`]), or the pledge has a step ([`crate::surety`]), one `patch_plan` appending the guns' step, the network's, the core's cables to the Stakes beside it and the pledge's ([`crate::surety`]) to the qualifying plan, and one `submit_plan` of the plan with them, which the seal verifies at FULL depth; turned down, the plan without them is then the commit's own submission; sealed, and its report carries the Ledger's arc warning on a gun the guns' step left on a rote that may fire on the seat's own units, one `patch_plan` and one `submit_plan` of the plan with that gun's kind stood down ([`crate::site`]), which spend the commit's two `submit_plan`s' place, since a sealed plan leaves the commit only its `set_ready`; a built-in seat's only |
//! | the composition | [`COMPOSE_CALLS`]: one `patch_plan` filling the chosen template and inserting its goals |
//! | the verifies | 1 `verify_plan`, then [`EASY_REPAIRS`] repairs of one `patch_plan` and one `verify_plan` each |
//! | the safe playbook | [`SAFE_CALLS`]: at most [`SAFE_ESTIMATES`] `estimate_route`, one `instantiate_template` with the route, one `verify_plan` |
//! | the commit | [`COMMIT_CALLS`]: at most two `submit_plan` (its own plan, then the safe one if the first was refused) and one `set_ready` |
//! | the last seal ([`LAST_SEAL_CALLS`]) | one `get_draft` of the seat's last seal, the draft the gateway carries it into the Lull under ([`CARRIED_DRAFT_ID`]), when the last Push's feed counts a failed step of its own; the seat writes no draft; a built-in seat's only |
//!
//! The Resonance Spire costs no call: the licence is the briefing's, the
//! core's radius `list_beacons`', and a Spire going up the view's, all fixed
//! reads, and its step rides the composing `patch_plan`. Nor do the scans
//! (M5's `study3`): the benches are the briefing's, a Stake's grade the
//! view's, and their steps ride the last steps' `patch_plan`; nor does a
//! rote the seat may not install yet, whose lock is read from the library's
//! rotes ([`KIN_CALLS`]).
//!
//! An advisor makes the fixed reads, the three probes, the estimates, the
//! instantiates and the safe playbook's calls for its advice, with no stone
//! and no read of the feed, which told it only whether the commander died
//! until the defeat rule ([`EASY_ADVISOR_CALL_BUDGET`]); and, for a seat with
//! a Steward of its own, its draft (M4's `draft1`): a built-in seat's round
//! over the same reads at [`Door::Draft`], less the feed, the last seal, the
//! safe playbook and `set_ready` ([`DRAFT_CALLS`];
//! [`EASY_STEWARD_ADVISOR_CALL_BUDGET`]).
//! `easy_never_exceeds_its_derived_call_budget` asserts both on a worst-case
//! scripted round, and the hosted tests in `crates/gamectl` assert them on
//! every round they play.

use pharmakos_proto::json::Json;

use crate::candidates::{self, Candidate};
use crate::compose::{self, Composed};
use crate::doctrine::{Claim, Kind as GoalKind, Steward};
use crate::draft::{Draft, Undrafted, Written};
use crate::playbook::{self, Declared};
use crate::safe::{self, SafePlan};
pub use crate::situation::PushUnread;
use crate::situation::{FailedSteps, Kind, Situation, Steps};
use crate::tuning::{RulesError, Tuning};
use crate::wire::{
    Call, Misread, Refused, Wire, array_of, bool_of, compact, int_of, malformed, object, string,
    text_of,
};
use pharmakos_proto::doctrine::Reading;

// ---------------------------------------------------------------------------
// Easy's row (spec section 14), and the thresholds with no rules row
// ---------------------------------------------------------------------------

/// Easy's breadth: how many candidates are evaluated, one estimate each.
///
/// Spec section 14's Easy column gives 30; it has no rules row because the
/// operator's rows are not in the table.
///
/// PLACEHOLDER: Easy's candidate count, spec section 14's 30 — owner, S5, with Normal and Hard
pub const EASY_CANDIDATES: u32 = 30;

/// Easy's k: how many of the candidates, best first by utility per second,
/// go into composition.
///
/// Spec section 14's "top-3", read as best-of-k with no draw (decision C15).
///
/// PLACEHOLDER: Easy's k, spec section 14's top-3 — owner, S5, with Normal and Hard
pub const EASY_TOP_K: usize = 3;

/// How much of the segment Easy's route fills, per cent.
///
/// PLACEHOLDER: Easy's route fill, spec section 14's 70 % — owner, S5, with Normal and Hard
pub const EASY_ROUTE_FILL_PERCENT: i64 = 70;

/// How many times Easy repairs a plan that does not qualify, after its first
/// verify ("verify and repair up to 4 times").
///
/// PLACEHOLDER: the repair count, spec section 14's 4 at every difficulty — owner, S5, with Normal and Hard
pub const EASY_REPAIRS: u32 = 4;

/// How far an at-risk beacon may be for the safe playbook to raise it, game
/// milliseconds of travel from the commander: spec section 14's "within 60 s
/// travel", kept by S1's plan, decision 14 (ruled by item 128; the register's
/// S1-17).
///
/// PLACEHOLDER: the safe playbook's reach, ruled 60 s at S1, with no rules row for the operator's values — owner, S5, with the operator's rows
pub const SAFE_REACH_MS: i64 = 60_000;

/// How many beacons the safe playbook raises at most: spec section 14's "up
/// to 2", kept by decision 14 (the register's S1-18).
///
/// PLACEHOLDER: the safe playbook's raise count, ruled 2 at S1, with no rules row for the operator's values — owner, S5, with the operator's rows
pub const SAFE_MAX_RAISED: usize = 2;

/// How many beacons at risk the safe playbook estimates, first in the shed
/// order first: twice what it may raise, so that the two it raises are
/// found among the next four to shed. A bound the spec does not state,
/// needed so the safe playbook's calls are a term of the budget; kept by
/// decision 14 (the register's S1-19).
///
/// PLACEHOLDER: the safe playbook's estimate bound, ruled 4 at S1, with no rules row for the operator's values — owner, S5, with the operator's rows
pub const SAFE_ESTIMATES: u32 = 4;

/// The `dig_max_depth` Easy and the safe playbook write to the core's Mine
/// settings, so its starting drone works the starting seam below its top
/// layer (decisions-log item 133 (3) (a); [`crate::compose::deepen_core`]):
/// Expand & Mine's own value for a new Mine beacon, so the two agree.
///
/// PLACEHOLDER: the core's dig depth Easy and the safe playbook write, 4 as Expand & Mine's own, kept at 4 by `tune3` (revision 8) — owner, at S3's demo (item 139 (1) rulings 4 and 6 kept it at 4 for S1, after `tune`'s balance check report; `tune3` made no balance re-run that reads it)
///
/// Tuned with the numbers (register S1-52) and kept at 4: a seam is laid four
/// voxels deep (depths 0 to 3 below its original top, the sim's
/// `SEAM_VOXELS_PER_COLUMN`) and the sim digs depths 0 to `dig_max_depth`, so
/// 4 already reaches all of it, and `tune`'s 80-match balance check gave a
/// byte-identical report at 16. The starting seam runs dry by round 5 because
/// it is finite (`economy.seam_voxels`, 150 voxels): in that check's six-round
/// matches a seat's ore income totals close to the seam's whole yield by
/// round 4 or 5 and is 0 after, at either depth.
pub const CORE_DIG_MAX_DEPTH: u32 = 4;

/// How many pages of `list_beacons`, `get_view` and `list_templates` a round
/// reads at most. Each is one page today: since S3's `outcap` a view page
/// carries chunks and entities up to 512 KiB as the wire spells them, and the
/// whole map's keyframe at the gate's load (320 entities) is one page
/// (`crates/gamectl/tests/view_pages.rs`). A view not complete within
/// these pages is no view (`situation::read_view`).
///
/// PLACEHOLDER: a bound on paging, with the gateway's page sizes — owner, hardening, with the rate limits
pub const PAGES_MAX: u32 = 4;

/// The templates Easy knows how to fill, in the order it instantiates them.
/// Which three shipped first is decision 10 (decisions-log item 81); Defend
/// the Core is S2's `oprd`, and Raid an Enemy Beacon S2's `opra`.
pub const EASY_KNOWN_TEMPLATES: [&str; 5] = [
    EXPAND_AND_MINE,
    HOLD_AND_BUILD,
    DEFEND_THE_CORE,
    RAID_AN_ENEMY_BEACON,
    SAFE_PLAYBOOK,
];

/// How many templates Easy instantiates: one per template it knows, counted
/// from [`EASY_KNOWN_TEMPLATES`] so a template added there moves the budget.
pub const EASY_TEMPLATES: u32 = count(&EASY_KNOWN_TEMPLATES);

/// How many entries a list has, as a `u32`, in a `const` context (where
/// `u32::try_from` cannot be called and an `as` cast is banned).
const fn count(list: &[&str]) -> u32 {
    let mut n: u32 = 0;
    let mut i: usize = 0;
    while i < list.len() {
        n = n.saturating_add(1);
        i = i.saturating_add(1);
    }
    n
}

/// The Expand & Mine template's id in the library.
pub const EXPAND_AND_MINE: &str = "expand_and_mine";
/// The Hold & Build template's id in the library.
pub const HOLD_AND_BUILD: &str = "hold_and_build";
/// The Defend the Core template's id in the library (S2's `oprd`).
pub const DEFEND_THE_CORE: &str = "defend_the_core";
/// The Raid an Enemy Beacon template's id in the library (S2's `opra`).
pub const RAID_AN_ENEMY_BEACON: &str = "raid_an_enemy_beacon";
/// The Safe Playbook template's id in the library.
pub const SAFE_PLAYBOOK: &str = "safe_playbook";

/// How many raiders a raid's launch waits for: the Raid template's own
/// `launch.force_size`, which Easy leaves as it is, so a raid's price counts
/// that many raiders. `the_raid_force_is_the_templates_own` holds the two
/// together.
pub const RAID_FORCE_SIZE: u32 = 2;

/// How many raid targets a round weighs at most, nearest the core first: an
/// enemy beacon the seat has a fresh sighting of, or an enemy commander in
/// sight, each one estimate out of Easy's candidates.
///
/// PLACEHOLDER: how many raid targets Easy weighs, 3 of its 30 candidates — owner, S5, with Normal and Hard
pub const RAID_TARGETS_MAX: u32 = 3;

/// How many scouts Easy's Survey post fields (spec section 14's Survey post;
/// S3's plan, decision 3): the nightly Hunter arm's two
/// (`scenarios/nightly/hunter.playbook.jsonc`). Spec section 6 names no
/// count for the operator.
///
/// PLACEHOLDER: the Survey post's scout count, 2 as the Hunter arm's — owner, S5
pub const SURVEY_SCOUT_COUNT: u32 = 2;

/// The rounds a Survey post's worth takes to arrive (fix pass 2, item 2): its
/// own, in whose Push its scouts sight the enemy, then the raid's, which is
/// weighed only once a sighting is held in a Lull. Not a weight: the count of
/// rounds the post's worth is discounted by ([`crate::candidates`], "Vision,
/// and the Survey post").
pub const SURVEY_RAID_ROUNDS: i64 = 2;

/// How many refused placements a round weighs again as a stepping stone
/// toward its feature (the register's S5-04;
/// [`crate::candidates`]' `evaluate`), one `estimate_route` each.
///
/// **Derived, not picked** (AGENTS.md section 12: a limit only where it is
/// technically necessary). The necessity is the in-process seat's call rate,
/// 256 calls per tick (the gateway's `limit::IN_PROCESS_LIMITS`; 128 until
/// decisions-log item 272 (3)), which a round must fit on the one Lull tick
/// it has. A placement is retried once
/// at most, and Easy evaluates [`EASY_CANDIDATES`] candidates, so no round
/// can have more refused placements than that: the largest retry count there
/// can be is [`EASY_CANDIDATES`], and its worst case fits. With it the
/// built-in seat's budget is [`EASY_CALL_BUDGET`], 128 calls, 128 under the
/// limit (at most half of it is the stated margin), held when
/// `crates/gamectl/tests/operator.rs` compiles (110 and 18 before S3's
/// `vcap` asked the tap probe in parts of three, 119 and 9 before S4's
/// Sentry, 124 and 4 before its kin-mark rote, 125 and 3 before its network,
/// against the 128 the limit was then; 128 before M3's `gun3` read the
/// core's list once a round for the Sentry, the guns and the network, and
/// 127 before M5's `study3` composed a Proving House);
/// `crates/gamectl/tests/operator.rs`' `easy_fits_the_in_process_limits`
/// holds the two together when it compiles,
/// `easy_never_exceeds_its_derived_call_budget` builds the worst case of the
/// terms before the Sentry's (every candidate a refused placement, every
/// stone answered) and counts it, and `crates/operator/tests/scripted.rs`'
/// `a_qualifying_round_spends_every_sentry_call` spends the Sentry's term.
pub const STONE_TARGETS_MAX: u32 = EASY_CANDIDATES;

// ---------------------------------------------------------------------------
// The Balanced weighting
// ---------------------------------------------------------------------------

/// The utility weights: defence + economy + expansion + capability + attack -
/// risk, each term multiplied by its weight.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Weights {
    /// Defence.
    pub defence: i64,
    /// Economy.
    pub economy: i64,
    /// Expansion.
    pub expansion: i64,
    /// Capability.
    pub capability: i64,
    /// Attack.
    pub attack: i64,
    /// Risk, subtracted.
    pub risk: i64,
}

/// The Balanced weighting, the only one v1 ships (spec section 14).
///
/// All ones, because the terms are already in one unit (points, where a
/// whole $ is a point).
///
/// PLACEHOLDER: the Balanced weights, all ones — owner, S5
pub const BALANCED: Weights = Weights {
    defence: 1,
    economy: 1,
    expansion: 1,
    capability: 1,
    attack: 1,
    risk: 1,
};

/// What a kW of supply is worth in points, so a Generator's output and a
/// grid left short can be scored against a seam's $.
///
/// PLACEHOLDER: the points a kW is worth, a conversion the spec does not state — owner, S5, with the Balanced weights
pub const DOLLARS_PER_KW: i64 = 10;

/// What one more beacon, and so one more sphere, is worth in points.
///
/// PLACEHOLDER: the points one more sphere is worth — owner, S5, with the Balanced weights
pub const EXPANSION_POINTS_PER_BEACON: i64 = 100;

/// What one thing of another seat in sight near a goal costs in points.
///
/// PLACEHOLDER: the points one thing of another seat near a goal costs — owner, S5, with the Balanced weights
pub const RISK_POINTS_PER_ENEMY: i64 = 100;

/// What one hit point a second of threat inside the core's sphere is worth
/// to a guard post, in points: decision 12's threat (a weapon's damage per
/// second from its row) turned into the defence term.
///
/// PLACEHOLDER: the points a hit point a second of threat is worth — owner, S5, with the Balanced weights
pub const DEFENCE_POINTS_PER_HP_PER_SECOND: i64 = 10;

/// What a raid on one target is worth in points, before the threat that
/// defends it: the same for an enemy beacon and an enemy commander (spec
/// section 14: Easy "scores enemy-commander raids like any other target"),
/// and more than a raid's price, so an undefended target is worth raiding.
///
/// PLACEHOLDER: the points a raid on one target is worth — owner, S5, with the Balanced weights
pub const RAID_POINTS: i64 = 300;

// ---------------------------------------------------------------------------
// The budget
// ---------------------------------------------------------------------------

/// The fixed reads: four single calls and three paged reads (`list_beacons`,
/// `get_view` and `list_templates`).
pub const FIXED_READS: u32 = 4 + 3 * PAGES_MAX;

/// The last Push's feed, paged: a built-in seat reads it for its own failed
/// steps, and an advisor does not read it.
pub const FEED_READS: u32 = PAGES_MAX;

/// The most pairs each of the tap probe's QUICK `verify_plan`s after the
/// first must answer for the probe to finish within [`TAP_PROBE_VERIFIES`]:
/// the fewest diagnostics of one code a report may list for every one of the
/// at most [`EASY_CANDIDATES`] pairs to be answered in the budget.
///
/// The probe needs no knowledge of the verifier's cap (S3's `leftout`): it
/// asks about every pair not yet answered and reads the report's typed
/// `left_out` field. Each verify that leaves an `E0503` out lists at least the
/// cap's number of them, all answered, so the probe finishes in
/// `ceil(pairs / cap)` verifies. The budget is in evaluation units, fixed
/// before the round (spec section 14; decision C6), so it is a number here,
/// the same ten verifies Easy's budget has always held: enough whenever a
/// report lists at least this many of a code. A verifier that lists fewer
/// leaves the probe [`crate::candidates::TapsUnread::Spent`], said and never
/// a silent guess, and `crates/gamectl/tests/report_cap.rs` holds this floor
/// to the verifier's own cap, failing the day the cap drops below it.
pub const TAP_PROBE_LISTED_FLOOR: u32 = 3;

/// The tap probe's verifies, at most: enough for [`EASY_CANDIDATES`] pairs at
/// [`TAP_PROBE_LISTED_FLOOR`] answered a verify.
pub const TAP_PROBE_VERIFIES: u32 = EASY_CANDIDATES.div_ceil(TAP_PROBE_LISTED_FLOOR);

/// The tap probe: one `resolve_refs` over every pair, and at most
/// [`TAP_PROBE_VERIFIES`] QUICK `verify_plan`s.
pub const TAP_PROBE_CALLS: u32 = 1 + TAP_PROBE_VERIFIES;

/// The guard probe: one `estimate_route` to the nearest own Defend beacon,
/// which says whether a post already stands beside the core.
pub const GUARD_PROBE_CALLS: u32 = 1;

/// The raid probe: one `estimate_route` to the nearest own Attack beacon,
/// which says whether a raid post already stands beside the core.
pub const RAID_PROBE_CALLS: u32 = 1;

/// The Survey probe: one `estimate_route` to the nearest own Survey beacon,
/// which says whether a Survey post already stands beside the core, made only
/// in a round whose enemy sightings are stale or missing. A built-in seat's
/// only: the advisor offers no Survey post.
pub const SURVEY_PROBE_CALLS: u32 = 1;

/// The stepping stones: one `estimate_route` per refused placement weighed
/// again ([`STONE_TARGETS_MAX`]). A built-in seat's only: the advisor
/// weighs no stone, since none is offered to the wizard.
pub const STONE_CALLS: u32 = STONE_TARGETS_MAX;

/// The Sentry beside the core ([`crate::sentry`]): one
/// `compose_build_target` when one is raised, and then [`ARC_CALLS`] when
/// the Ledger warns on its arc, or the two calls of the plan composed again
/// without it ([`RECOMPOSE_CALLS`]), never both: the plan without it carries
/// no Sentry to check; and [`KIN_CALLS`] for the library's rotes. The core's
/// list it reads is [`CORE_LIST_CALLS`]. A built-in seat's only: the advisor
/// raises none.
pub const SENTRY_CALLS: u32 = 1
    + KIN_CALLS
    + if ARC_CALLS > RECOMPOSE_CALLS {
        ARC_CALLS
    } else {
        RECOMPOSE_CALLS
    };

/// The library's rotes (S4's slice 2, decisions-log item 261; M3's `gun3`,
/// item 306): one `get_vocabulary` a round, read by the first of the Sentry
/// and the guns that installs a rote and kept for the other
/// ([`crate::reads`]), with each rote's lock: a rote that names an alg the
/// seat does not hold yet is passed over (M5's `study3`).
pub const KIN_CALLS: u32 = 1;

/// The round's Proving House (M5's `study3`; [`crate::house`]): one
/// `compose_build_target`, since the round composes one House at most. Its
/// step is offered alone at the last steps' `patch_plan` and offer when the
/// round has no other last step, and otherwise at a second seal once they
/// have sealed, which costs the budget nothing, as the Ledger's last word's
/// does ([`NETWORK_CALLS`]): the round makes one second seal at most. A
/// built-in seat's only: the advisor raises none.
pub const HOUSE_CALLS: u32 = 1;

/// The core's list (M3's `gun3`, decisions-log item 306): one `get_beacon` of
/// the core a round, read by the first of the Sentry, the guns and the
/// network that wants it and kept for the rest ([`crate::reads`]). A
/// built-in seat's only.
pub const CORE_LIST_CALLS: u32 = 1;

/// The plan composed again without the Sentry's step, when the plan with it
/// does not qualify: one `patch_plan` and one FULL `verify_plan`; its repairs
/// share the round's [`EASY_REPAIRS`].
pub const RECOMPOSE_CALLS: u32 = 2;

/// The Ledger's arc warning on the Sentry's row, answered: one `patch_plan`
/// taking the warning's Fix, one FULL `verify_plan` of the turned plan, and
/// one `patch_plan` taking the Sentry's step out when it is still warned.
pub const ARC_CALLS: u32 = 3;

/// The round's last steps, the guns' ([`crate::guns`]; decisions-log item
/// 306) and the network's ([`crate::network`]; item 271): one `patch_plan`
/// appending them together and one `submit_plan` of the plan with them,
/// which the seal verifies at FULL depth. When the seal turns it down, the
/// plan without them is the commit's own submission ([`COMMIT_CALLS`]). The
/// core's list they read is [`CORE_LIST_CALLS`]. A built-in seat's only.
///
/// When the seal takes it and its report carries the Ledger's arc warning on
/// a gun the guns' step left on a rote that may fire on the seat's own units,
/// the plan is sealed again with that gun's kind stood down: one more
/// `patch_plan` and `submit_plan` (M3's `site`, decisions-log item 308; "The
/// Ledger has the last word" in [`crate::site`]). Otherwise, when the round
/// has a House ([`HOUSE_CALLS`]), the plan is sealed again with it: the same
/// two calls, a second seal the round makes one of at most, the last word
/// first. They cost the budget nothing: a plan sealed here leaves the commit
/// only its `set_ready`, so the two `submit_plan`s [`COMMIT_CALLS`] holds go
/// unspent whenever these two are made, and the round's worst case stays
/// [`EASY_CALL_BUDGET`].
pub const NETWORK_CALLS: u32 = 2;

/// The composition: one `patch_plan`.
pub const COMPOSE_CALLS: u32 = 1;

/// The verifies: one, and one `patch_plan` and one `verify_plan` per repair.
pub const VERIFY_CALLS: u32 = 1 + EASY_REPAIRS * 2;

/// The safe playbook: its estimates, one instantiate, one verify.
pub const SAFE_CALLS: u32 = SAFE_ESTIMATES + 1 + 1;

/// The commit: two submits at most, and `set_ready`.
pub const COMMIT_CALLS: u32 = 2 + 1;

/// The last seal: one `get_draft` of the gateway's carried draft (fix pass 3,
/// item 6, and fix pass 4, item 1). The feed numbers a failed step and does
/// not say what it was, so a built-in seat reads last round's own seal back
/// from the draft the gateway carries into every Lull for every seat
/// ([`CARRIED_DRAFT_ID`]: the gateway's draft continuity, spec section 13,
/// which copies the seat's own seal, never one the gateway filed, stamped
/// with the new round).
/// The seat writes nothing for it: it writes nothing but its own seal, and
/// the notebook is never read. The advisor reads no draft.
pub const LAST_SEAL_CALLS: u32 = 1;

/// The id of the draft the gateway carries last round's own seal into a Lull
/// under: the gateway's own id for it, restated here because the operator
/// names nothing of the gateway's (AGENTS.md section 3, rule 3), and held to
/// the gateway's by `crates/gamectl/tests/operator.rs`.
pub const CARRIED_DRAFT_ID: &str = "carried";

/// The most calls a built-in seat's round makes, derived term by term (see
/// the module docs).
pub const EASY_CALL_BUDGET: u32 = FIXED_READS
    + FEED_READS
    + TAP_PROBE_CALLS
    + GUARD_PROBE_CALLS
    + RAID_PROBE_CALLS
    + SURVEY_PROBE_CALLS
    + EASY_CANDIDATES
    + STONE_CALLS
    + EASY_TEMPLATES
    + CORE_LIST_CALLS
    + SENTRY_CALLS
    + HOUSE_CALLS
    + NETWORK_CALLS
    + COMPOSE_CALLS
    + VERIFY_CALLS
    + SAFE_CALLS
    + COMMIT_CALLS
    + LAST_SEAL_CALLS;

/// The most calls an advisor's round makes ([`Easy::advise`]).
pub const EASY_ADVISOR_CALL_BUDGET: u32 = FIXED_READS
    + TAP_PROBE_CALLS
    + GUARD_PROBE_CALLS
    + RAID_PROBE_CALLS
    + EASY_CANDIDATES
    + EASY_TEMPLATES
    + SAFE_CALLS;

/// The most calls an advisor's round makes for a seat with a Steward of its
/// own ([`Easy::advise_drafting`]): its advice's, and the draft of the
/// Steward's round ([`DRAFT_CALLS`]).
pub const EASY_STEWARD_ADVISOR_CALL_BUDGET: u32 = EASY_ADVISOR_CALL_BUDGET + DRAFT_CALLS;

/// The most calls the Steward's draft adds to an advisor's round (M4's
/// `draft1`): a built-in seat's round planned at [`Door::Draft`] over the
/// situation the advice already read, so with none of the fixed reads, no
/// feed and no last seal (it reads neither the feed nor the seat's carried
/// seal), no safe playbook (a draft never falls back to one) and no
/// `set_ready`, its commit's two offers each one FULL `verify_plan`
/// ([`DRAFT_OFFER_CALLS`]).
pub const DRAFT_CALLS: u32 = TAP_PROBE_CALLS
    + GUARD_PROBE_CALLS
    + RAID_PROBE_CALLS
    + SURVEY_PROBE_CALLS
    + EASY_CANDIDATES
    + STONE_CALLS
    + EASY_TEMPLATES
    + CORE_LIST_CALLS
    + SENTRY_CALLS
    + HOUSE_CALLS
    + NETWORK_CALLS
    + COMPOSE_CALLS
    + VERIFY_CALLS
    + DRAFT_OFFER_CALLS;

/// A draft's commit: the two offers a built-in seat's commit submits, each a
/// FULL `verify_plan` at [`Door::Draft`], and no `set_ready`.
pub const DRAFT_OFFER_CALLS: u32 = 2;

// ---------------------------------------------------------------------------
// What comes back
// ---------------------------------------------------------------------------

/// What a built-in seat's round ended with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Submitted {
    /// Its own composed plan was accepted.
    Own,
    /// Its safe playbook was accepted.
    Safe,
    /// Nothing was accepted: the gateway files its fallback at `begin_push`.
    Nothing,
}

/// One built-in seat's round, as the operator saw it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Played {
    /// The round it planned, 0 when it could not read one.
    pub round: u32,
    /// What it submitted.
    pub submitted: Submitted,
    /// The playbook it submitted, if one was accepted.
    pub playbook_jsonc: Option<String>,
    /// How many repairs its own plan took.
    pub repairs: u32,
    /// True when `set_ready` answered without a refusal.
    pub ready: bool,
    /// How many calls the round made.
    pub calls: u32,
    /// Why, in one line.
    pub why: String,
    /// The refusal that kept the round from being read, when one did: the
    /// round then plans nothing and the gateway files the safe playbook.
    pub refused: Option<Refused>,
    /// Every `estimate_route` the gateway refused for a reason other than
    /// `NOT_FOUND` (which is its answer that nothing answers a waypoint): the
    /// goal it weighed was dropped, and here is why.
    pub estimates_refused: Vec<Refused>,
    /// How many of the candidates it weighed the round's budget would have
    /// funded on their own (fix pass 3, item 1): a round that sealed its safe
    /// playbook with this above zero had a goal it should have composed.
    pub fundable: usize,
    /// Which of last round's stones failed, as far as the round could tell
    /// (fix pass 3, item 6; fix pass 4): the ones it knows are not weighed
    /// again this round.
    pub failed_stones: FailedStones,
    /// Why the tap probe could not say which taps are legal, when it could
    /// not (S3's `vcap`): no tap was composed this round.
    pub taps_unread: Option<crate::TapsUnread>,
    /// What became of the round's Sentry beside the core (S4's slice 1;
    /// [`crate::sentry`]).
    pub sentry: crate::SentryRound,
    /// The refusal of the vocabulary read for the kin-mark rote, or
    /// `MALFORMED` for an answer that did not read, when the round asked
    /// it: the Sentry's step then went without the kin-mark rows (S4's slice
    /// 2; decisions-log item 261).
    pub kin_unread: Option<Refused>,
    /// The rote the doctrine's Sentry names for the core's grade, when the
    /// library does not list it: the Sentry's step then went without it,
    /// and without the vouch that rides with it (S4's plan, section 8.4).
    pub rote_missing: Option<String>,
    /// What became of the round's network (S4's slice 3;
    /// [`crate::network`]).
    pub network: crate::NetworkRound,
    /// What became of the round's cables from the core to the Stakes beside
    /// it (M7's `sense1b`; [`crate::network::joins`]).
    pub joins: crate::JoinRound,
    /// What became of the round's underwrite (M4's `sur3`;
    /// [`crate::surety`]).
    pub surety: crate::SuretyRound,
    /// What became of the round's guns at the core (M3's `gun3`;
    /// [`crate::guns`]).
    pub guns: crate::GunsRound,
    /// Each gun the doctrine would arm that the round's step left out, with
    /// its reason, whatever became of the step.
    pub unarmed: Vec<crate::Unarmed>,
    /// What became of the round's Proving House (M5's `study3`;
    /// [`crate::house`]).
    pub house: crate::HouseRound,
    /// What became of the round's scans (M5's `study3`).
    pub scan: crate::ScanRound,
    /// What became of the round's scans of Stakes in doubt (M6's `tamp3`).
    pub doubt: crate::DoubtRound,
    /// What became of the round's strip (M6's `tamp3`).
    pub strip: crate::StripRound,
    /// A card of the doctrine reads the last Push's own fire, and the
    /// briefing did not tell it (the record dropped lines, or was read from
    /// a save of format version 9 or earlier): the card read false.
    pub own_fire_untold: bool,
}

/// Which of last round's stones failed, read from the last Push's feed and
/// the seal the gateway carried into this Lull ([`CARRIED_DRAFT_ID`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FailedStones {
    /// No route step of the seat's own failed in the last Push, or there was
    /// no Push before this Lull, or the round was not read.
    None,
    /// Steps failed, and these are the far features of those that were
    /// stones (none, when no failed step was a stone).
    Known(Vec<String>),
    /// Not all known: the far features of the failed stones that are known,
    /// and why the rest are not. Easy leaves the known ones out and weighs
    /// every other stone as if it had not failed, and its "why" says so: in
    /// a resumed Lull, whose feed shows no Push, that is every stone.
    Unread {
        /// The failed stones' far features that are known.
        known: Vec<String>,
        /// Why the rest are not.
        why: StonesUnread,
    },
}

impl FailedStones {
    /// The far features this round does not weigh a stone toward.
    #[must_use]
    pub fn known(&self) -> &[String] {
        match self {
            FailedStones::None => &[],
            FailedStones::Known(known) | FailedStones::Unread { known, .. } => known,
        }
    }
}

/// Why the failed stones of last round are not all known.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StonesUnread {
    /// The last Push's failed steps are not all known to this Lull
    /// ([`PushUnread`]).
    Push(PushUnread),
    /// Steps failed, and the gateway carried no seal of the seat's own into
    /// this Lull (it filed the safe playbook for the seat, or the seat sealed
    /// nothing), so the steps cannot be named.
    NoCarriedSeal,
    /// The carried draft is stamped with another round than this Lull's.
    CarriedOfRound(i64),
    /// `get_draft` refused the carried draft, or its answer does not read.
    CarriedUnread(Refused),
}

/// One suggested value for one declared template parameter.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SuggestedValue {
    /// The declared pointer.
    pub pointer: String,
    /// The JSON to put there, as compact text.
    pub value: String,
}

/// The operator's suggestion for one template.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Suggestion {
    /// The library's id for the template.
    pub template_id: String,
    /// The values it would fill, in declaration order. Empty when it has none
    /// to offer, and `why` says so.
    pub parameters: Vec<SuggestedValue>,
    /// Why, in one sentence.
    pub why: String,
    /// The card of the advising Steward's doctrine the suggestion came from,
    /// by its name (`2.4, "cover seams"`;
    /// [`pharmakos_proto::doctrine::card_name`]): the first card whose
    /// reading holds that offers the suggested goal's kind. Empty for a
    /// suggestion no card gave: the safe playbook, a template with nothing
    /// to offer, or a goal no true card of the doctrine offers.
    pub why_card: String,
}

/// The guided first pick: which template, and why to start with it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StartHere {
    /// The library's id for the template.
    pub template_id: String,
    /// Why to start with it, in one sentence for a newcomer.
    pub why: String,
}

impl Played {
    /// A round that has done nothing yet.
    fn empty() -> Played {
        Played {
            round: 0,
            submitted: Submitted::Nothing,
            playbook_jsonc: None,
            repairs: 0,
            ready: false,
            calls: 0,
            why: String::new(),
            refused: None,
            estimates_refused: Vec::new(),
            fundable: 0,
            failed_stones: FailedStones::None,
            taps_unread: None,
            sentry: crate::SentryRound::NotWanted,
            kin_unread: None,
            rote_missing: None,
            network: crate::NetworkRound::NotWanted,
            joins: crate::JoinRound::NotWanted,
            surety: crate::SuretyRound::NotWanted,
            guns: crate::GunsRound::NotWanted,
            unarmed: Vec::new(),
            house: crate::HouseRound::NotWanted,
            scan: crate::ScanRound::NotWanted,
            doubt: crate::DoubtRound::NotWanted,
            strip: crate::StripRound::NotWanted,
            own_fire_untold: false,
        }
    }
}

/// What the operator advises one seat for one round.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Advice {
    /// The seat's own safe playbook, JSONC. Empty when the library has no
    /// Safe Playbook template, in which case the gateway's fallback stands.
    pub safe_playbook_jsonc: String,
    /// One suggestion per template the operator knows and the library lists.
    pub suggestions: Vec<Suggestion>,
    /// The template a newcomer starts with, and the sentence that says why:
    /// the guided first pick (spec section 13; S3's plan, decision 5). Hold &
    /// Build, whenever it is among `suggestions`, with
    /// [`crate::compose::START_HERE_WHY`] -- a sentence for a newcomer, never
    /// a suggestion's `why`, which opens with the seed line. The gateway marks
    /// it in a Probation match's first Lull (E25).
    pub start_here: Option<StartHere>,
    /// How many calls the advice made.
    pub calls: u32,
    /// The refusal that kept the round from being read, when one did: the
    /// advice is then empty and the gateway's fallback stands.
    pub refused: Option<Refused>,
    /// Every `estimate_route` refused for a reason other than `NOT_FOUND`, as
    /// [`Played::estimates_refused`].
    pub estimates_refused: Vec<Refused>,
    /// Why the tap probe could not say which taps are legal, as
    /// [`Played::taps_unread`].
    pub taps_unread: Option<crate::TapsUnread>,
    /// What the seat's own Steward made of its round (M4's `draft1`; S4's
    /// plan, section 8.6): the playbook its doctrine would seal, played
    /// through a built-in seat's planner at [`Door::Draft`], with the card
    /// behind each part; or why it could not be drafted. Nothing when the
    /// seat has no Steward of its own ([`Easy::advise`]), when the round
    /// composed nothing of its own (the Steward would seal the safe
    /// playbook), when no card wrote a step of it, or when the round was not
    /// read.
    pub drafting: crate::Drafting,
}

/// Where a round's plan goes when it is made: sealed, by a built-in seat, or
/// drafted, by an advisor for the seat a person plays (M4's `draft1`).
///
/// One planner serves both, so a draft is what the seat's doctrine would seal
/// were the Steward playing it. At the draft's door every offer the seal
/// would take is a `verify_plan` at FULL depth instead, taken when it
/// qualifies, and nothing is submitted, saved or made ready: an advisor
/// never holds `plan.submit` (AGENTS.md section 3 rule 3), and the
/// gateway's allow-list refuses it the seat's drafts and its readiness. So
/// a draft does not remember last round's failed stones, which are read from
/// the seat's own carried seal, a draft an advisor never reads (item 112
/// (5)): it weighs every stone ([`FailedStones::None`]). And a plan the seal
/// would refuse at a door after the verifier (the compile, say) is not known
/// to the draft: the person's own submit is where that is said.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Door {
    /// A built-in seat's: `submit_plan`, then `set_ready`.
    Seal,
    /// An advisor's: `verify_plan` at FULL depth, and nothing written.
    Draft,
}

impl Door {
    /// The method an offer at this door is.
    const fn method(self) -> &'static str {
        match self {
            Door::Seal => "submit_plan",
            Door::Draft => "verify_plan",
        }
    }
}

// ---------------------------------------------------------------------------
// Easy
// ---------------------------------------------------------------------------

/// The Easy operator for one seat: the mind Easy (its weights and its
/// breadth, [`Tuning`] and the `EASY_*` constants) playing a doctrine
/// ([`Steward`]; S4's plan, section 8.4). Easy's own doctrine is
/// `library/doctrines/easy.jsonc`; the AI play harness's arms are doctrines
/// too (`scenarios/doctrines/`), each Easy's with one card taken out.
///
/// One instance per seat and nothing shared: it holds the rules text's rows
/// and its doctrine and nothing else, so an instance carries no state from
/// one seat or one round to the next.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Easy {
    tuning: Tuning,
    steward: Steward,
}

impl Easy {
    /// An Easy operator scoring with the rows of this rules text and playing
    /// Easy's own doctrine ([`Steward::easy`]).
    ///
    /// # Errors
    ///
    /// [`RulesError`] when the text is not a rules table or lacks a row the
    /// operator scores with.
    pub fn new(rules_json: &str) -> Result<Easy, RulesError> {
        Ok(Easy {
            tuning: Tuning::read(rules_json)?,
            steward: Steward::easy(),
        })
    }

    /// The same mind playing `steward`: another doctrine, a ladder rung's or
    /// a play harness arm's.
    #[must_use]
    pub fn playing(mut self, steward: Steward) -> Easy {
        self.steward = steward;
        self
    }

    /// The doctrine this instance plays.
    #[must_use]
    pub const fn steward(&self) -> &Steward {
        &self.steward
    }

    /// What a route step costs on site, game milliseconds, as Easy prices
    /// every step it composes ([`crate::price`]): an `interface` step's
    /// handshake and rows, a `place_beacon`'s deploy and initial rows, and
    /// nothing for any other step. `None` for JSON that is no `gp.v1.Step`.
    #[must_use]
    pub fn on_site_ms(&self, step: &Json) -> Option<i64> {
        crate::price::step_ms(step, &self.tuning)
    }

    /// The travel estimate's allowance for the wait before a walk starts, game
    /// milliseconds, as Easy derives it from the rules text: what every
    /// placement's timeout adds to its priced walk ([`crate::compose`]'s
    /// "Each step's timeout").
    #[must_use]
    pub const fn walk_allowance_ms(&self) -> i64 {
        self.tuning.walk_allowance_ms
    }

    /// Play one seat's round: plan, submit, and say ready.
    pub fn play(&mut self, seat: u8, call: &mut Call<'_>) -> Played {
        let mut wire = Wire::new(call);
        let mut round = Played::empty();
        match Situation::read(&mut wire, seat, Steps::Read) {
            Ok(situation) => {
                round.round = situation.round;
                round.own_fire_untold =
                    self.steward.reads_own_fire() && situation.own_fire.is_none();
                // The steps the cards wrote name a draft's parts; a sealed
                // round names none ([`Easy::plan`] at `Seal`).
                let _unnamed = self.plan(&mut wire, &situation, &mut round, Door::Seal);
            }
            Err(refused) => round.refused = Some(refused),
        }
        // Always, whatever happened above: a built-in seat that never says it
        // is ready holds the Lull open until the timer ends.
        round.ready = wire
            .call("set_ready", object(vec![("ready", Json::Bool(true))]))
            .is_ok();
        round.calls = wire.calls();
        round
    }

    /// The goals of the kinds some true card takes, each probe made only for
    /// such a kind, so a doctrine never asks the gateway what it will not
    /// play.
    fn goals(
        &self,
        wire: &mut Wire<'_, '_>,
        situation: &Situation,
        kinds: crate::doctrine::Kinds,
        round: &mut Played,
    ) -> Vec<candidates::Goal> {
        let (taps, taps_unread) = if kinds.holds(GoalKind::Tap) {
            candidates::legal_taps(wire, situation, &self.tuning)
        } else {
            (Vec::new(), None)
        };
        round.taps_unread = taps_unread;
        let post = if kinds.holds(GoalKind::Guard) {
            candidates::defend_post(wire, situation)
        } else {
            candidates::Post::Unknown
        };
        let raid = if kinds.holds(GoalKind::Raid) {
            candidates::raid_post(wire, situation)
        } else {
            candidates::Post::Unknown
        };
        // A raid on the place last seen reads whether a Survey post stands.
        let survey = if kinds.holds(GoalKind::Survey) || kinds.holds(GoalKind::Raid) {
            candidates::survey_post(wire, situation, &self.tuning)
        } else {
            candidates::Post::Unknown
        };
        candidates::enumerate(situation, &self.tuning, &taps, post, raid, survey, kinds)
    }

    /// The Sentry the round's card names, composed, or none: no card, or
    /// a composition that failed, which `round` then says.
    fn sentry(
        &self,
        wire: &mut Wire<'_, '_>,
        situation: &Situation,
        sites: &[[i32; 2]],
        cards: &crate::doctrine::Round,
        round: &mut Played,
        reads: &mut crate::reads::Reads,
    ) -> Option<crate::sentry::Sentry> {
        let rotes = cards.sentry.as_deref()?;
        match crate::sentry::sentry(
            wire,
            situation,
            &self.tuning,
            sites,
            cards.vouch,
            rotes,
            &mut crate::sentry::KinNotes {
                unread: &mut round.kin_unread,
                missing: &mut round.rote_missing,
                reads,
            },
        ) {
            Ok(sentry) => Some(sentry),
            Err(why) => {
                round.sentry = why;
                None
            }
        }
    }

    /// Plan, and offer the plan at `door`: a built-in seat's seal, or an
    /// advisor's draft. Returns the steps the doctrine's cards wrote, by
    /// label, with each card's name and why: the parts of a draft
    /// ([`crate::draft::drafted`]); empty when the round's own plan was not
    /// taken.
    fn plan(
        &self,
        wire: &mut Wire<'_, '_>,
        situation: &Situation,
        round: &mut Played,
        door: Door,
    ) -> Result<Vec<Written>, Undrafted> {
        // The doctrine's cards, each read against what the seat is told now:
        // the claims on the round's purse in card order, and the rest.
        let cards = self
            .steward
            .round(|reading| reads(situation, &self.tuning, reading));
        let kinds = cards.kinds;
        let goals = self.goals(wire, situation, kinds, round);
        // Declared before the estimates, since every candidate is priced from
        // the step it is composed as ([`crate::price`]).
        let declared = playbook::declare(wire, &situation.templates, &EASY_KNOWN_TEMPLATES);
        round.failed_stones = failed_stones(wire, situation);
        let weighed = candidates::evaluate(
            wire,
            situation,
            &self.tuning,
            &declared,
            goals,
            // A stone is weighed only for a doctrine some true card of which
            // takes one: a far feature is otherwise no goal.
            kinds
                .holds(GoalKind::Stone)
                .then(|| round.failed_stones.known()),
        );
        round.estimates_refused.clone_from(&weighed.refused);
        let evaluated = candidates::of_kinds(weighed.candidates, kinds);
        round.fundable = compose::fundable(situation, &self.tuning, &evaluated, &declared);
        // No share to fill (a segment length past the arithmetic) is no goal:
        // the composition then fails and the safe playbook is submitted.
        let spire = if cards.claims.contains(&Claim::Spire) {
            compose::spire(situation, &self.tuning)
        } else {
            None
        };
        // Composed before funding, since its price is the gateway's answer;
        // funded last, from what the rest leave ([`crate::sentry`]). Its
        // ways include the site of every goal weighed, funded or not.
        let sites = sites_of(&evaluated);
        // The library's rotes and the core's list, each read at most once
        // for the Sentry, the guns and the network.
        let mut reads = crate::reads::Reads::default();
        let sentry = self.sentry(wire, situation, &sites, &cards, round, &mut reads);
        let house = crate::house::house(wire, situation, &self.tuning, &cards.houses, &sites);
        let compose_with = |sentry: Option<&crate::sentry::Sentry>| {
            compose::compose(
                situation,
                &self.tuning,
                &evaluated,
                &cards.claims,
                (spire.as_ref(), sentry, house.as_ref().ok()),
                &declared,
            )
        };
        let mut composed = compose_with(sentry.as_ref());
        let funded = composed
            .as_ref()
            .is_some_and(|composed| composed.sentry_step.is_some());
        let mut checked = composed
            .as_ref()
            .and_then(|composed| verified(wire, &declared, composed, &mut round.repairs));
        // A plan that does not qualify with the Sentry's step is composed
        // again without it: the Sentry never costs the round its goals.
        let mut withdrawn = false;
        if checked.is_none() && funded {
            composed = compose_with(None);
            checked = composed
                .as_ref()
                .and_then(|composed| verified(wire, &declared, composed, &mut round.repairs));
            withdrawn = checked.is_some();
        }
        if let (Some(composed), Some((text, report))) = (composed, checked) {
            let (mut text, sentry_round) = match (composed.sentry_step.as_deref(), sentry.as_ref())
            {
                (Some(step), Some(sentry)) => arc_checked(wire, text, &report, sentry, step),
                _ => (text, round.sentry.clone()),
            };
            let with = (&mut text, &mut reads);
            let house = crate::house::funded(house, composed.house);
            let sealed = seal_with_the_rest(
                wire,
                (situation, &self.tuning),
                (&cards, &sites, house),
                with,
                round,
                door,
            );
            round.sentry = match (sentry.is_some(), withdrawn, funded, sealed) {
                (true, true, _, true) => crate::SentryRound::Withdrawn,
                (true, _, false, _) => crate::SentryRound::Unfunded,
                (true, _, _, false) => crate::SentryRound::NotSealed,
                _ => sentry_round,
            };
            if !sealed {
                if door == Door::Seal {
                    seal_safe(wire, situation, &declared, round);
                }
                return Ok(Vec::new());
            }
            round.submitted = Submitted::Own;
            round.why = sealed_why(situation, &composed.why, round);
            round.playbook_jsonc = Some(text);
            return match door {
                Door::Draft => written(&composed, &cards, round, sentry.as_ref()),
                Door::Seal => Ok(Vec::new()),
            };
        }
        round.house = crate::house::unsealed(house);
        last_steps_unsealed(&cards, sentry.map(|_| funded), round);
        if door == Door::Seal {
            seal_safe(wire, situation, &declared, round);
        }
        Ok(Vec::new())
    }

    /// The round the seat's own Steward would play, drafted (M4's
    /// `draft1`): [`Easy::plan`] at [`Door::Draft`] over the situation the
    /// advice read. None when the round's own plan was not taken, or no card
    /// wrote a step of it.
    ///
    /// # Errors
    ///
    /// The [`Undrafted`] fault when the round's own plan was taken and could
    /// not be drafted.
    fn draft(
        &self,
        wire: &mut Wire<'_, '_>,
        situation: &Situation,
    ) -> Result<Option<Draft>, Undrafted> {
        let mut round = Played::empty();
        round.round = situation.round;
        // The advice's own refusals are the advice's to say (`Advice::refused`
        // and the rest); the draft says only its own.
        wire.forget_fault();
        let written = self.plan(wire, situation, &mut round, Door::Draft)?;
        // A call the draft made that was refused for a reason no round plans
        // for, or answered and did not read, means the draft is not the round
        // the Steward plays in a sound match, whether or not its plan was
        // taken (a refused offer of the guns' steps leaves them out): said,
        // never filed as the round.
        if let Some(refused) = wire.take_fault() {
            return Err(Undrafted::Refused(refused));
        }
        let (Submitted::Own, Some(text)) = (round.submitted, round.playbook_jsonc) else {
            // A round that never took its own plan drafts nothing.
            return Ok(None);
        };
        // A plan no card wrote a step of (the template's own steps and the
        // engine's alone) is no round of the Steward's to draft.
        if written.is_empty() {
            return Ok(None);
        }
        let (playbook_jsonc, parts) = crate::draft::drafted(&text, &written)?;
        Ok(Some(Draft {
            playbook_jsonc,
            parts,
            doctrine_id: self.steward.id().to_owned(),
        }))
    }

    /// Advise one seat for the round its Lull has just opened.
    pub fn advise(&mut self, seat: u8, call: &mut Call<'_>) -> Advice {
        self.advise_with(seat, call, false)
    }

    /// Advise one seat with a Steward of its own for the round its Lull has
    /// just opened, and draft the round that Steward would play
    /// ([`Advice::drafting`]; M4's `draft1`). The Steward is this operator's
    /// doctrine, as [`Easy::playing`] set it.
    pub fn advise_drafting(&mut self, seat: u8, call: &mut Call<'_>) -> Advice {
        self.advise_with(seat, call, true)
    }

    /// The advice, and the draft when `drafting`.
    fn advise_with(&mut self, seat: u8, call: &mut Call<'_>, drafting: bool) -> Advice {
        let mut wire = Wire::new(call);
        let mut advice = Advice::default();
        let read = Situation::read(&mut wire, seat, Steps::Skip);
        if let Err(refused) = &read {
            advice.refused = Some(refused.clone());
        }
        if let Ok(situation) = read {
            let (taps, taps_unread) = candidates::legal_taps(&mut wire, &situation, &self.tuning);
            advice.taps_unread = taps_unread;
            let post = candidates::defend_post(&mut wire, &situation);
            let raid = candidates::raid_post(&mut wire, &situation);
            // The advisor offers no Survey post, so it never probes for one.
            let goals = candidates::enumerate(
                &situation,
                &self.tuning,
                &taps,
                post,
                raid,
                candidates::Post::Unknown,
                crate::doctrine::Kinds::all(),
            );
            let declared =
                playbook::declare(&mut wire, &situation.templates, &EASY_KNOWN_TEMPLATES);
            let weighed =
                candidates::evaluate(&mut wire, &situation, &self.tuning, &declared, goals, None);
            advice.estimates_refused = weighed.refused;
            let evaluated = weighed.candidates;
            let safe = safe::safe_playbook(&mut wire, &situation, &declared);
            let card = |kind: GoalKind| {
                self.steward
                    .card_for(kind, |reading| reads(&situation, &self.tuning, reading))
            };
            advice.suggestions = suggestions(
                &situation,
                &self.tuning,
                &evaluated,
                &declared,
                safe.as_ref(),
                &card,
            );
            advice.start_here = advice
                .suggestions
                .iter()
                .find(|suggestion| suggestion.template_id == HOLD_AND_BUILD)
                .map(|suggestion| StartHere {
                    template_id: suggestion.template_id.clone(),
                    why: crate::compose::START_HERE_WHY.to_owned(),
                });
            if let Some(plan) = safe {
                advice.safe_playbook_jsonc = plan.jsonc;
            }
            if drafting {
                advice.drafting = match self.draft(&mut wire, &situation) {
                    Ok(Some(draft)) => crate::Drafting::Drafted(draft),
                    Ok(None) => crate::Drafting::Nothing,
                    Err(undrafted) => crate::Drafting::Undrafted(undrafted),
                };
            }
        }
        advice.calls = wire.calls();
        advice
    }
}

/// Whether a doctrine card's reading holds for the seat now, from what it is
/// told ([`crate::doctrine::Reading`]).
fn reads(situation: &Situation, tuning: &Tuning, reading: Reading) -> bool {
    match reading {
        Reading::Always => true,
        // No core shown is no threat at the core; every sum is whole.
        Reading::ThreatAtCore => {
            candidates::core_threat_whole(situation, tuning).is_some_and(|threat| threat > 0)
        }
        Reading::SightingsStale => candidates::sightings_stale(situation, tuning),
        Reading::Holds(licence) => situation.holds(licence),
        Reading::HouseStands(line) => situation.house_seen(line),
        Reading::StakeInDoubt => situation.own_beacons().any(|beacon| beacon.works.in_doubt),
        // Untold (a record with lines dropped) reads false, and the round
        // says so ([`Played::own_fire_untold`]).
        Reading::OwnFire(compare) => situation
            .own_fire
            .is_some_and(|hits| compare.holds(i128::from(hits))),
        Reading::Treasury(compare) => compare.holds(i128::from(situation.economy.treasury)),
        // Two `i64`s apart, in `i128`: the difference always fits.
        Reading::KwHeadroom(compare) => compare
            .holds(i128::from(situation.economy.supply_kw) - i128::from(situation.economy.draw_kw)),
        Reading::Round(compare) => compare.holds(i128::from(situation.round)),
    }
}

/// Nothing worth doing, or a plan that would not qualify or was refused:
/// the seat's own safe playbook, submitted on its own token.
fn seal_safe(
    wire: &mut Wire<'_, '_>,
    situation: &Situation,
    declared: &[Declared],
    round: &mut Played,
) {
    if let Some(safe) = safe::safe_playbook(wire, situation, declared)
        && submit(wire, Door::Seal, &safe.jsonc)
    {
        round.submitted = Submitted::Safe;
        let why = with_scouts(safe::why_safe(situation, Some(&safe)), situation);
        round.why = with_stones(compose::with_seed(situation, &why), &round.failed_stones);
        round.playbook_jsonc = Some(safe.jsonc);
    }
}

/// Fill, verify FULL, and repair up to [`EASY_REPAIRS`] times.
///
/// Returns the qualifying text and its report, or `None` when it never
/// qualified, and counts the repairs it spent into `repairs` either way. A repair is the verifier's
/// own machine-applicable fix for its first error when there is one; else,
/// while no fix has been applied, taking out the last goal the greedy
/// insertion added; else there is nothing left to try. An answer that does not
/// read is a plan that did not qualify, and is kept as the round's fault
/// ([`Wire::keep_fault`]), so a draft says it rather than draft nothing.
fn verified(
    wire: &mut Wire<'_, '_>,
    declared: &[Declared],
    composed: &Composed,
    repairs: &mut u32,
) -> Option<(String, Json)> {
    let base = declared
        .iter()
        .find(|held| held.template_id == composed.template_id)?;
    let mut text = patched(wire, &base.jsonc, &composed.patch)?;
    let mut removals = composed.removals.clone();
    loop {
        let answer = wire
            .call(
                "verify_plan",
                object(vec![
                    ("playbook_jsonc", string(&text)),
                    ("depth", string("full")),
                ]),
            )
            .ok()?;
        let Some(report) = answer.get("report") else {
            wire.keep_fault(&malformed("verify_plan", "the answer carries no report"));
            return None;
        };
        let qualifies = match bool_of(report, "qualifies") {
            Ok(qualifies) => qualifies,
            Err(misread) => {
                wire.keep_fault(&misread.refused("verify_plan"));
                return None;
            }
        };
        if qualifies {
            return Some((text, report.clone()));
        }
        if *repairs >= EASY_REPAIRS {
            return None;
        }
        *repairs = repairs.checked_add(1)?;
        let fix = match machine_fix(report) {
            Ok(fix) => fix,
            Err(misread) => {
                wire.keep_fault(&misread.refused("verify_plan"));
                return None;
            }
        };
        let next = if let Some(json_patch) = fix {
            // The removals name route steps by the index they had in the
            // composed text; a fix may have moved them, so from here on they
            // are not used (a stale index could take out the wrong step).
            removals.clear();
            patched_text(wire, &text, &json_patch)
        } else {
            let last = removals.pop()?;
            patched(wire, &text, &last)
        };
        text = next?;
    }
}

/// The first error's first machine-applicable patch, as text; `None` when no
/// error offers one.
///
/// # Errors
///
/// [`Misread`] for a report that does not read.
fn machine_fix(report: &Json) -> Result<Option<String>, Misread> {
    for diagnostic in array_of(report, "diagnostics")? {
        let severity = Wire::enum_name("gp.api.v1.Diagnostic.Severity", diagnostic.get("severity"));
        if severity.as_deref() != Some("ERROR") {
            continue;
        }
        for suggestion in array_of(diagnostic, "suggestions")? {
            let applicability = Wire::enum_name(
                "gp.api.v1.PatchSuggestion.Applicability",
                suggestion.get("applicability"),
            );
            let patch = text_of(suggestion, "json_patch")?;
            if applicability.as_deref() == Some("MACHINE_APPLICABLE") && !patch.is_empty() {
                return Ok(Some(patch.to_owned()));
            }
        }
    }
    Ok(None)
}

/// The Ledger's arc warnings ([`ARC_WARNINGS`]) on the Sentry's step (the
/// raise or the turn, at `step` in the composed route), answered
/// ([`crate::sentry`], "The Ledger has the last word"): none, and the plan is
/// sealed as it is; else the first warning's Fix, when it reads and Easy's
/// own rule finds its facing clear ([`crate::sentry::Sentry`]'s `clear`),
/// verified FULL again; and when the turned plan is still warned on the step
/// or does not qualify, or no Fix is taken, the step taken out of the plan
/// that qualified (a recycle writes no arc, so no warning names its step).
/// Only a warning whose own pointer lies in that step is the Sentry's: from
/// M3 the Ledger warns on every gun (decisions-log item 305), and a warning
/// on another gun's row, or on a gun that stands, which is at the file's
/// root and names no step, is not the Sentry's to answer (M3's `site`).
///
/// Returns the text to seal and what became of the Sentry. A report that does
/// not read, a Fix's check refused, or one that does not read, takes the step
/// out too, since whether its arc covers the seat's own ground is then not
/// known; a removal refused leaves the plan that qualified as it is, and says
/// so.
fn arc_checked(
    wire: &mut Wire<'_, '_>,
    text: String,
    report: &Json,
    sentry: &crate::sentry::Sentry,
    step: &str,
) -> (String, crate::SentryRound) {
    let sealed = |facing: u32, by_fix: bool| match &sentry.action {
        crate::sentry::Action::Raise if by_fix => crate::SentryRound::Turned { facing },
        crate::sentry::Action::Raise => crate::SentryRound::Raised { facing },
        crate::sentry::Action::Turn { from } => crate::SentryRound::Faced {
            from: *from,
            facing,
        },
        crate::sentry::Action::Recycle => crate::SentryRound::Recycled { facing },
        crate::sentry::Action::Kin { .. } => crate::SentryRound::Kinned { facing },
    };
    let (kept, at) = match arc_warning(report, step) {
        Ok(None) => return (text, sealed(sentry.facing, false)),
        Ok(Some(warning)) => {
            let dropped = || crate::SentryRound::Dropped {
                code: warning.code.clone(),
            };
            let kept = match &warning.fix {
                Fix::Offered(json_patch, facing) if clear_to(sentry, *facing) => {
                    match turned_by_fix(wire, &text, &warning.step, (json_patch, *facing)) {
                        Ok(Some((turned, facing))) => return (turned, sealed(facing, true)),
                        Ok(None) => dropped(),
                        Err(refused) => {
                            wire.keep_fault(&refused);
                            crate::SentryRound::Unchecked { refused }
                        }
                    }
                }
                // Easy's own rule refuses the Fix's facing, or none was offered.
                Fix::Offered(..) | Fix::None => dropped(),
                Fix::Unreadable(misread) => {
                    let refused = misread.refused("verify_plan");
                    wire.keep_fault(&refused);
                    crate::SentryRound::Unchecked { refused }
                }
            };
            (kept, warning.step)
        }
        Err(misread) => {
            let refused = misread.refused("verify_plan");
            wire.keep_fault(&refused);
            (crate::SentryRound::Unchecked { refused }, step.to_owned())
        }
    };
    let code = match &kept {
        crate::SentryRound::Dropped { code } => Some(code.clone()),
        _ => None,
    };
    let removal = compact(&Json::Array(vec![crate::playbook::op("remove", &at, None)]));
    match patch_text(wire, &text, &removal) {
        Ok(removed) => (removed, kept),
        Err(refused) => (text, crate::SentryRound::Kept { code, refused }),
    }
}

/// Whether Easy's own rule finds `facing` clear from the Sentry's column.
const fn clear_to(sentry: &crate::sentry::Sentry, facing: u32) -> bool {
    match facing {
        0 => sentry.clear[0],
        1 => sentry.clear[1],
        2 => sentry.clear[2],
        3 => sentry.clear[3],
        _ => false,
    }
}

/// The Fix `(json_patch, facing)` of a warning on `step`, taken and
/// verified: the turned plan and its facing when it qualifies with no arc
/// warning on the step, `None` when it is still warned or does not qualify.
///
/// # Errors
///
/// The refusal of the Fix's `patch_plan` or of the second `verify_plan`, or
/// `MALFORMED` for a report that does not read.
fn turned_by_fix(
    wire: &mut Wire<'_, '_>,
    text: &str,
    step: &str,
    (json_patch, facing): (&str, u32),
) -> Result<Option<(String, u32)>, Refused> {
    let turned = patch_text(wire, text, json_patch)?;
    let answer = wire.call(
        "verify_plan",
        object(vec![
            ("playbook_jsonc", string(&turned)),
            ("depth", string("full")),
        ]),
    )?;
    let again = answer
        .get("report")
        .ok_or_else(|| malformed("verify_plan", "the answer carries no report"))?;
    let qualifies =
        bool_of(again, "qualifies").map_err(|misread| misread.refused("verify_plan"))?;
    let warned = arc_warning(again, step)
        .map_err(|misread| misread.refused("verify_plan"))?
        .is_some();
    Ok((qualifies && !warned).then_some((turned, facing)))
}

/// The Fix an arc warning offers.
enum Fix {
    /// Its JSON Patch and the facing it writes.
    Offered(String, u32),
    /// None offered: every facing holds the seat's own ground.
    None,
    /// One offered that is not one operation writing a facing of 0 to 3.
    Unreadable(Misread),
}

/// An arc warning on a step of the plan's route.
struct ArcWarning {
    /// One of [`ARC_WARNINGS`].
    code: String,
    /// The step it names, `/declarative/route/<n>`.
    step: String,
    /// The Fix it offers.
    fix: Fix,
}

/// The Ledger's arc warnings (`crates/verifier/src/arc.rs`): one of the
/// seat's own beacons (`W0710`), a haul (`W0711`), the Keybearer's route
/// (`W0712`), a Build site or the way to it (`W0713`), or a cable run
/// (`W0715`) in a gun's danger area. `W0714` is a claimed column, not an arc
/// warning.
pub(crate) const ARC_WARNINGS: [&str; 5] = ["W0710", "W0711", "W0712", "W0713", "W0715"];

/// The first arc warning whose pointer lies in the route step `step`
/// (`/declarative/route/<n>`): the warnings on the gun that step raises or
/// turns, and on no other.
///
/// # Errors
///
/// [`Misread`] for a report, a warning or a Fix that does not read.
fn arc_warning(report: &Json, step: &str) -> Result<Option<ArcWarning>, Misread> {
    for diagnostic in array_of(report, "diagnostics")? {
        let code = text_of(diagnostic, "code")?;
        if !ARC_WARNINGS.contains(&code) {
            continue;
        }
        let Some(step) = route_step(text_of(diagnostic, "path")?).filter(|on| on == step) else {
            continue;
        };
        let fix = match array_of(diagnostic, "suggestions")?.first() {
            Some(suggestion) => {
                let json_patch = text_of(suggestion, "json_patch")?;
                match facing_written(json_patch) {
                    Ok(facing) => Fix::Offered(json_patch.to_owned(), facing),
                    Err(misread) => Fix::Unreadable(misread),
                }
            }
            None => Fix::None,
        };
        return Ok(Some(ArcWarning {
            code: code.to_owned(),
            step,
            fix,
        }));
    }
    Ok(None)
}

/// The route step a pointer lies in, `/declarative/route/<n>`; `None` for a
/// pointer outside the route (the file's root, a rule's response).
fn route_step(path: &str) -> Option<String> {
    let index = path
        .strip_prefix("/declarative/route/")?
        .split('/')
        .next()?;
    (!index.is_empty() && index.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| format!("/declarative/route/{index}"))
}

/// The facing an arc Fix writes: its one operation's value, 0 to 3.
///
/// # Errors
///
/// [`Misread`] for a Fix that is not exactly one operation writing a facing.
fn facing_written(json_patch: &str) -> Result<u32, Misread> {
    let unread = || Misread::new("json_patch", "one operation writing a facing of 0 to 3");
    let Json::Array(ops) = pharmakos_proto::json::read(json_patch).map_err(|_| unread())? else {
        return Err(unread());
    };
    let [op] = ops.as_slice() else {
        return Err(unread());
    };
    let value = op
        .get("value")
        .and_then(crate::wire::int)
        .ok_or_else(unread)?;
    match u32::try_from(value).map_err(|_| unread())? {
        facing @ 0..=3 => Ok(facing),
        _ => Err(unread()),
    }
}

/// Apply a JSON Patch text through `patch_plan`.
///
/// # Errors
///
/// The refusal, or `MALFORMED` for an answer that carries no text.
fn patch_text(wire: &mut Wire<'_, '_>, text: &str, json_patch: &str) -> Result<String, Refused> {
    let answer = wire.call(
        "patch_plan",
        object(vec![
            ("playbook_jsonc", string(text)),
            ("json_patch", string(json_patch)),
        ]),
    )?;
    let out =
        text_of(&answer, "playbook_jsonc").map_err(|misread| misread.refused("patch_plan"))?;
    if out.is_empty() {
        return Err(malformed("patch_plan", "the answer carries an empty text"));
    }
    Ok(out.to_owned())
}

/// No plan of the round's own qualified: the Sentry, where the round weighed
/// one (`Some`, and whether it was funded), and each scan and strip a card
/// asked for go unsealed with it.
fn last_steps_unsealed(
    cards: &crate::doctrine::Round,
    sentry_funded: Option<bool>,
    round: &mut Played,
) {
    match sentry_funded {
        Some(true) => round.sentry = crate::SentryRound::NotSealed,
        Some(false) => round.sentry = crate::SentryRound::Unfunded,
        None => {}
    }
    if cards.scan.is_some() {
        round.scan = crate::ScanRound::NotSealed;
    }
    if cards.doubt_card.is_some() {
        round.doubt = crate::DoubtRound::NotSealed;
    }
    if cards.strip_card.is_some() {
        round.strip = crate::StripRound::NotSealed;
    }
}

/// The countersigns a card asked for, or why there is none.
fn scans_of(
    cards: &crate::doctrine::Round,
    situation: &Situation,
) -> Result<crate::house::Scans, crate::ScanRound> {
    match cards.scan {
        Some(site) => crate::house::scans(situation, site),
        None => Err(crate::ScanRound::NotWanted),
    }
}

/// Seal `text` with the round's last steps added to its route: the guns'
/// ([`crate::guns`]), the House's ([`crate::house`]), the network's
/// ([`crate::network`]), the pledge ([`crate::surety`]) and the scans, in
/// one patch and one offer to the seal, which verifies at FULL depth as
/// `verify_plan` does. Turned down, the plan goes without all of them, so
/// they never cost the round its own plan; they fall together, since a
/// second offer without the pledge would take the round past its derived
/// budget ([`EASY_CALL_BUDGET`]). `text` becomes what was sealed; the answer
/// is whether anything was sealed, and `round` is told what became of each.
fn seal_with_the_rest(
    wire: &mut Wire<'_, '_>,
    (situation, tuning): (&Situation, &Tuning),
    (cards, sites, house): (
        &crate::doctrine::Round,
        &[[i32; 2]],
        Result<crate::house::House, crate::HouseRound>,
    ),
    (text, reads): (&mut String, &mut crate::reads::Reads),
    round: &mut Played,
    door: Door,
) -> bool {
    let guns = match cards.guns.as_deref() {
        Some(listed) => crate::guns::guns(
            wire,
            situation,
            (cards.vouch, listed, sites),
            (reads, &mut round.unarmed),
        ),
        None => Err(crate::GunsRound::NotWanted),
    };
    let steps = Rest::of(wire, situation, cards, reads);
    let tampering = Tampering::of(cards, situation, tuning, text);
    let (rest, mut doubt) = tampering.around(steps.ops(&guns));
    // The House is offered at a second seal, once the rest has sealed, so a
    // House the Ledger turns down never costs the round the rest: the guns'
    // stand-down above all (M5's `study3`, the review's finding). With no
    // rest it is offered alone, at the first.
    let house_alone = rest.is_empty();
    let ops = if house_alone {
        house
            .iter()
            .flat_map(|house| house_ops(house, false))
            .collect()
    } else {
        rest
    };
    // Nothing to offer when none has a step: the plan goes alone.
    let (mut sealed_with, turned) = if ops.is_empty() {
        (None, None)
    } else {
        match offered_with(wire, door, text, ops) {
            Ok(with) => (Some(with), None),
            Err(turned) => (None, Some(turned)),
        }
    };
    // The Ledger has the last word ([`crate::site`]): a gun the step left
    // on a rote that may fire, which the seal's arc warnings name, is stood
    // down at a second seal of the plan the last steps were added to. The
    // first seal stands when the second is turned.
    let mut guns = guns;
    let mut last_word = crate::LastWord::Clear;
    // Whether the round's second seal was made for the Ledger's last word.
    let mut resealed = false;
    let warned = match (&sealed_with, &guns) {
        (Some((_, report)), Ok(armed)) => {
            let firing = armed.firing_at();
            match report {
                _ if firing.is_empty() => Ok(Vec::new()),
                Ok(report) => warned_guns(report, &firing, door),
                Err(refused) => Err(refused.clone()),
            }
        }
        _ => Ok(Vec::new()),
    };
    match (warned, &guns) {
        (Err(refused), _) => last_word = crate::LastWord::Unread(Box::new(refused)),
        (Ok(warned), Ok(armed)) if !warned.is_empty() => match armed.stood_down_too(&warned) {
            (None, no_stand_down) => last_word = crate::LastWord::NoStandDown(no_stand_down),
            (Some(again), no_stand_down) => {
                let again = Ok(again);
                resealed = true;
                let (ops, doubt_again) = tampering.around(steps.ops(&again));
                last_word = match offered_with(wire, door, text, ops) {
                    Ok(with) => {
                        sealed_with = Some(with);
                        guns = again;
                        doubt = doubt_again;
                        crate::LastWord::Resealed { no_stand_down }
                    }
                    Err(Turned::Withdrawn) => crate::LastWord::Withdrawn,
                    Err(Turned::NotSealed) => crate::LastWord::NotSealed,
                    Err(Turned::Refused(refused)) => crate::LastWord::Refused(Box::new(refused)),
                };
            }
        },
        _ => {}
    }
    // Where the House at the core goes behind the guns' step (`house_ops`).
    let guns_first = matches!(&guns, Ok(guns) if guns.first);
    round.guns = match (guns, &turned) {
        (Err(why), _) => why,
        (Ok(_), Some(turned)) => turned.guns(),
        (Ok(guns), None) => crate::GunsRound::Written {
            rotes: guns.rotes,
            vouched: guns.vouched,
            stood_down: guns.stood_down,
            last_word,
        },
    };
    told_rest(round, steps, turned.as_ref());
    tampering.told(round, doubt, turned.as_ref());
    round.house = house_sealed(
        wire,
        door,
        house,
        (house_alone, resealed, guns_first),
        (&mut sealed_with, turned.as_ref()),
    );
    match sealed_with {
        Some((with, _)) => {
            *text = with;
            true
        }
        None => submit(wire, door, text),
    }
}

/// The round's last steps but the guns' and the House's: each composed, or
/// why it has none.
struct Rest {
    /// The cables from the core to the Stakes beside it (M7's `sense1b`).
    joins: Result<crate::network::Joins, crate::JoinRound>,
    /// The network card's roll and cable.
    network: Result<crate::network::Network, crate::NetworkRound>,
    /// The surety card's pledge.
    surety: Result<crate::surety::Surety, crate::SuretyRound>,
    /// The scans of Stakes in doubt.
    scans: Result<crate::house::Scans, crate::ScanRound>,
}

impl Rest {
    /// The round's network, joins, pledge and scans, composed.
    fn of(
        wire: &mut Wire<'_, '_>,
        situation: &Situation,
        cards: &crate::doctrine::Round,
        reads: &mut crate::reads::Reads,
    ) -> Rest {
        let network = if cards.network {
            crate::network::network(wire, situation, cards.vouch, reads)
        } else {
            Err(crate::NetworkRound::NotWanted)
        };
        Rest {
            // The network's partner takes its cable from the network's own
            // row.
            joins: crate::network::joins(wire, situation, reads, network.as_ref()),
            surety: pledge_of(cards, situation, &network),
            network,
            scans: scans_of(cards, situation),
        }
    }

    /// The patch's operations for these steps with `guns`' ([`last_ops`]).
    fn ops<G>(&self, guns: &Result<crate::guns::Guns, G>) -> Vec<Json> {
        last_ops(
            guns,
            (&self.joins, &self.network),
            &self.surety,
            &self.scans,
        )
    }
}

/// What became of the round's network, pledge and scans, once the last steps
/// were offered: written, or turned with the rest, or why they had no step.
fn told_rest(
    round: &mut Played,
    Rest {
        joins,
        network,
        surety,
        scans,
    }: Rest,
    turned: Option<&Turned>,
) {
    round.joins = match (joins, turned) {
        (Err(why), _) => why,
        (Ok(joins), Some(turned)) => turned.joins(joins.stakes),
        (Ok(joins), None) => crate::JoinRound::Written {
            stakes: joins.stakes,
        },
    };
    round.network = match (network, turned) {
        (Err(why), _) => why,
        (Ok(network), Some(turned)) => turned.network(network.partner),
        (Ok(network), None) => crate::NetworkRound::Written {
            partner: network.partner,
        },
    };
    round.surety = match (surety, turned) {
        (Err(why), _) => why,
        (Ok(surety), Some(turned)) => turned.surety(surety.wards),
        (Ok(surety), None) => crate::SuretyRound::Written {
            wards: surety.wards,
        },
    };
    round.scan = match (scans, turned) {
        (Err(why), _) => why,
        (Ok(scans), Some(turned)) => turned.scan(scans.stakes),
        (Ok(scans), None) => crate::ScanRound::Written {
            stakes: scans.stakes,
        },
    };
}

/// What the round's scans of Stakes in doubt and its strip are read from (M6's
/// `tamp3`; [`crate::tamper`]): the plan that qualified, and the strip over it.
struct Tampering<'a> {
    /// The seat's Lull.
    situation: &'a Situation,
    /// The rules' rows.
    tuning: &'a Tuning,
    /// The plan that qualified.
    text: String,
    /// Whether a card asks for the Stakes in doubt.
    clears: bool,
    /// The strip, or why there is none.
    strip: Result<crate::tamper::Strip, crate::StripRound>,
}

impl<'a> Tampering<'a> {
    /// What the round's cards ask for, over the plan `text` that qualified.
    fn of(
        cards: &crate::doctrine::Round,
        situation: &'a Situation,
        tuning: &'a Tuning,
        text: &str,
    ) -> Tampering<'a> {
        Tampering {
            situation,
            tuning,
            text: text.to_owned(),
            clears: cards.doubt_card.is_some(),
            strip: match cards.strip_card {
                Some(_) => crate::tamper::strip(situation, tuning, text),
                None => Err(crate::StripRound::NotWanted),
            },
        }
    }

    /// The strip, the round's other last steps, `ops`, and the scans of the
    /// Stakes in doubt that the route of all of them passes, or why there is
    /// none.
    fn around(
        &self,
        ops: Vec<Json>,
    ) -> (Vec<Json>, Result<crate::tamper::Clears, crate::DoubtRound>) {
        let mut all: Vec<Json> = self
            .strip
            .iter()
            .flat_map(crate::tamper::Strip::ops)
            .collect();
        all.extend(ops);
        let doubt = if self.clears {
            crate::tamper::clears(self.situation, self.tuning, &self.text, &all)
        } else {
            Err(crate::DoubtRound::NotWanted)
        };
        all.extend(doubt.iter().flat_map(crate::tamper::Clears::ops));
        (all, doubt)
    }

    /// What became of each, once the last steps were offered.
    fn told(
        self,
        round: &mut Played,
        doubt: Result<crate::tamper::Clears, crate::DoubtRound>,
        turned: Option<&Turned>,
    ) {
        round.doubt = match (doubt, turned) {
            (Err(why), _) => why,
            (Ok(clears), Some(turned)) => turned.doubt(clears.stakes()),
            (Ok(clears), None) => crate::DoubtRound::Written {
                stakes: clears.stakes(),
                left: clears.left,
            },
        };
        round.strip = match (self.strip, turned) {
            (Err(why), _) => why,
            (Ok(strip), Some(turned)) => turned.strip(strip.stake),
            (Ok(strip), None) => crate::StripRound::Written { stake: strip.stake },
        };
    }
}

/// A plan the seal took, and its report.
type Sealed = (String, Result<Json, Refused>);

/// What became of the round's House, once the other last steps were offered
/// ([`crate::house`], "Funded in its card's place"): offered alone with them
/// when it had no company (`alone`), and otherwise at a second seal, made
/// only when they sealed and the Ledger's last word took no second seal
/// (`resealed`), its step behind the guns' when those stand first
/// (`guns_first`). A House taken there is the round's seal (`sealed_with`).
fn house_sealed(
    wire: &mut Wire<'_, '_>,
    door: Door,
    house: Result<crate::house::House, crate::HouseRound>,
    (alone, resealed, guns_first): (bool, bool, bool),
    (sealed_with, turned): (&mut Option<Sealed>, Option<&Turned>),
) -> crate::HouseRound {
    let house = match house {
        Err(why) => return why,
        Ok(house) => house,
    };
    let (stake, line) = (house.stake.clone(), house.line);
    if alone {
        return match turned {
            Some(turned) => turned.house(stake, line),
            None => crate::HouseRound::Written { stake, line },
        };
    }
    let sealed = match (sealed_with.as_ref(), resealed) {
        (None, _) => return crate::HouseRound::NotOffered { stake, line },
        (Some(_), true) => return crate::HouseRound::LastWordFirst { stake, line },
        (Some((sealed, _)), false) => sealed.clone(),
    };
    let ops = house_ops(&house, guns_first);
    match offered_with(wire, door, &sealed, ops) {
        Ok(with) => {
            *sealed_with = Some(with);
            crate::HouseRound::Written { stake, line }
        }
        Err(turned) => turned.house(stake, line),
    }
}

/// The round's pledge, when its card asks for one ([`crate::surety`]). The
/// network's partner is vouched by hand in the same Push when its step writes
/// a vouch there, so it is no ward to count.
fn pledge_of(
    cards: &crate::doctrine::Round,
    situation: &Situation,
    network: &NetworkStep,
) -> SuretyStep {
    if !cards.underwrite {
        return Err(crate::SuretyRound::NotWanted);
    }
    // A network not written vouches for nobody this round.
    let vouched = match network {
        Ok(network) if network.vouches_partner() => Some(network.partner.as_str()),
        Ok(_) | Err(_) => None,
    };
    crate::surety::surety(situation, vouched)
}

/// The network's steps, or why there are none.
type NetworkStep = Result<crate::network::Network, crate::NetworkRound>;

/// The pledge's step, or why there is none.
type SuretyStep = Result<crate::surety::Surety, crate::SuretyRound>;

/// Why the plan with the round's last steps went unsealed.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Turned {
    /// It did not qualify.
    Withdrawn,
    /// It qualified, and the seal refused it at a door after the verifier.
    NotSealed,
    /// The gateway refused a call, or answered one malformed.
    Refused(Refused),
}

impl Turned {
    /// What became of the guns.
    fn guns(&self) -> crate::GunsRound {
        match self {
            Turned::Withdrawn => crate::GunsRound::Withdrawn,
            Turned::NotSealed => crate::GunsRound::NotSealed,
            Turned::Refused(refused) => crate::GunsRound::Refused(refused.clone()),
        }
    }

    /// What became of the cables to these Stakes.
    fn joins(&self, stakes: Vec<String>) -> crate::JoinRound {
        match self {
            Turned::Withdrawn => crate::JoinRound::Withdrawn { stakes },
            Turned::NotSealed => crate::JoinRound::NotSealed,
            Turned::Refused(refused) => crate::JoinRound::Refused(refused.clone()),
        }
    }

    /// What became of the network with this partner.
    fn network(&self, partner: String) -> crate::NetworkRound {
        match self {
            Turned::Withdrawn => crate::NetworkRound::Withdrawn { partner },
            Turned::NotSealed => crate::NetworkRound::NotSealed,
            Turned::Refused(refused) => crate::NetworkRound::Refused(refused.clone()),
        }
    }

    /// What became of the underwrite that would cover these wards.
    fn surety(&self, wards: Vec<String>) -> crate::SuretyRound {
        match self {
            Turned::Withdrawn => crate::SuretyRound::Withdrawn { wards },
            Turned::NotSealed => crate::SuretyRound::NotSealed,
            Turned::Refused(refused) => crate::SuretyRound::Refused(refused.clone()),
        }
    }

    /// What became of the House at this Stake on this line.
    fn house(&self, stake: String, line: pharmakos_proto::doctrine::Line) -> crate::HouseRound {
        match self {
            Turned::Withdrawn => crate::HouseRound::Withdrawn { stake, line },
            Turned::NotSealed => crate::HouseRound::NotSealed,
            Turned::Refused(refused) => crate::HouseRound::Refused(refused.clone()),
        }
    }

    /// What became of the scans of these Stakes in doubt.
    fn doubt(&self, stakes: Vec<String>) -> crate::DoubtRound {
        match self {
            Turned::Withdrawn => crate::DoubtRound::Withdrawn { stakes },
            Turned::NotSealed => crate::DoubtRound::NotSealed,
            Turned::Refused(refused) => crate::DoubtRound::Refused(refused.clone()),
        }
    }

    /// What became of the strip at this enemy Stake.
    fn strip(&self, stake: String) -> crate::StripRound {
        match self {
            Turned::Withdrawn => crate::StripRound::Withdrawn { stake },
            Turned::NotSealed => crate::StripRound::NotSealed,
            Turned::Refused(refused) => crate::StripRound::Refused(refused.clone()),
        }
    }

    /// What became of the scans at these Stakes.
    fn scan(&self, stakes: Vec<String>) -> crate::ScanRound {
        match self {
            Turned::Withdrawn => crate::ScanRound::Withdrawn { stakes },
            Turned::NotSealed => crate::ScanRound::NotSealed,
            Turned::Refused(refused) => crate::ScanRound::Refused(refused.clone()),
        }
    }
}

/// The qualifying `text` with `steps` appended to its route, offered to the
/// seal: that text when the seal took it; otherwise why not, so the caller
/// offers `text` without them. The seal verifies at FULL depth, as
/// `verify_plan` does, so a plan the steps stop qualifying answers its report
/// with `qualifies` false ([`Turned::Withdrawn`]), and one it refuses at a
/// door after the verifier answers `INVALID_ARGUMENT` ([`Turned::NotSealed`]).
/// At [`Door::Draft`] the offer is a FULL verify, taken when it qualifies.
fn offered_with(
    wire: &mut Wire<'_, '_>,
    door: Door,
    text: &str,
    ops: Vec<Json>,
) -> Result<(String, Result<Json, Refused>), Turned> {
    let with = patch_text(wire, text, &compact(&Json::Array(ops))).map_err(Turned::Refused)?;
    let offered = match offer(wire, door, &with) {
        Ok(offered) => offered,
        Err(refused) if refused.code == "INVALID_ARGUMENT" => return Err(Turned::NotSealed),
        Err(refused) => return Err(Turned::Refused(refused)),
    };
    let misread = |misread: Misread| Turned::Refused(misread.refused(door.method()));
    if offered.taken {
        // Taken: the report is read for the Ledger's last word, and one
        // that is missing is said, never read as warning on nothing.
        let report = offered
            .report
            .ok_or_else(|| malformed(door.method(), "the answer carries no report"));
        return Ok((with, report));
    }
    let report = offered
        .report
        .ok_or_else(|| Turned::Refused(malformed(door.method(), "the answer carries no report")))?;
    if bool_of(&report, "qualifies").map_err(misread)? {
        Err(Turned::NotSealed)
    } else {
        Err(Turned::Withdrawn)
    }
}

/// What an offer at a door answered: whether it was taken, and its report.
struct Offered {
    /// Sealed, at the seal's door; qualifying, at the draft's.
    taken: bool,
    /// The verifier's report, when the answer carries one.
    report: Option<Json>,
}

/// Offer `text` at `door`: `submit_plan`, or `verify_plan` at FULL depth.
///
/// # Errors
///
/// The call's refusal, and `MALFORMED` for an answer whose verdict does not
/// read (a draft's answer with no report is one).
fn offer(wire: &mut Wire<'_, '_>, door: Door, text: &str) -> Result<Offered, Refused> {
    let offered = offer_read(wire, door, text);
    // An answer that came and did not read is the round's fault as much as
    // a refusal is: kept beside the wire's own (M4's `draft1`).
    if let Err(refused) = &offered
        && refused.code == "MALFORMED"
    {
        wire.keep_fault(refused);
    }
    offered
}

/// [`offer`], before a misread is kept as the round's fault.
fn offer_read(wire: &mut Wire<'_, '_>, door: Door, text: &str) -> Result<Offered, Refused> {
    let misread = |misread: Misread| misread.refused(door.method());
    match door {
        Door::Seal => {
            let answer = wire.call(
                "submit_plan",
                object(vec![("playbook_jsonc", string(text))]),
            )?;
            Ok(Offered {
                taken: bool_of(&answer, "accepted").map_err(misread)?,
                report: answer.get("report").cloned(),
            })
        }
        Door::Draft => {
            let answer = wire.call(
                "verify_plan",
                object(vec![
                    ("playbook_jsonc", string(text)),
                    ("depth", string("full")),
                ]),
            )?;
            let report = answer
                .get("report")
                .cloned()
                .ok_or_else(|| malformed("verify_plan", "the answer carries no report"))?;
            Ok(Offered {
                taken: bool_of(&report, "qualifies").map_err(misread)?,
                report: Some(report),
            })
        }
    }
}

/// The operations adding the round's last steps but the House to the
/// qualifying plan: the guns' step at the route's start when it stands a
/// kind down, so the gun holds its fire from the commander's first visit,
/// and otherwise at its end; then the cables from the core to the Stakes
/// beside it, then the network's steps, then the underwrite's, then the
/// scans'. A side that has no step (its `Err`, which
/// says why, is the caller's to keep) adds none.
fn last_ops<G, J, N, S, C>(
    guns: &Result<crate::guns::Guns, G>,
    (joins, network): (
        &Result<crate::network::Joins, J>,
        &Result<crate::network::Network, N>,
    ),
    surety: &Result<crate::surety::Surety, S>,
    scans: &Result<crate::house::Scans, C>,
) -> Vec<Json> {
    let mut ops = Vec::new();
    if let Ok(guns) = guns {
        let at = if guns.first {
            "/declarative/route/0"
        } else {
            "/declarative/route/-"
        };
        ops.push(crate::playbook::op("add", at, Some(guns.step.clone())));
    }
    let steps = joins
        .iter()
        .map(|joins| &joins.step)
        .chain(network.iter().flat_map(|network| network.steps.iter()))
        .chain(surety.iter().map(|surety| &surety.step))
        .chain(scans.iter().flat_map(|scans| scans.steps.iter()));
    for step in steps {
        ops.push(crate::playbook::op(
            "add",
            "/declarative/route/-",
            Some(step.clone()),
        ));
    }
    ops
}

/// The operation adding the round's House (M5's `study3`): at the core, at
/// the route's start, where the commander's walk opens, behind the guns'
/// step when that stands first (`guns_first`), so the gun holds its fire
/// from the commander's first visit; at another Stake, at the route's end.
fn house_ops(house: &crate::house::House, guns_first: bool) -> Vec<Json> {
    let at = match (house.at_core, guns_first) {
        (true, false) => "/declarative/route/0",
        (true, true) => "/declarative/route/1",
        (false, _) => "/declarative/route/-",
    };
    vec![crate::playbook::op("add", at, Some(house.step.clone()))]
}

/// The Ledger's arc warnings in a sealed plan's report that name a gun
/// standing at one of `firing`, each voxel with its warning: read by the
/// warning's map reference, the gun's voxel. When the report's typed
/// `left_out` field counts an arc warning it did not list, which of the guns
/// it names is not known, so every one of `firing` is taken as warned under
/// that code, not named: a gun Easy cannot clear is stood down.
///
/// # Errors
///
/// `MALFORMED` for a report, a diagnostic or a map reference that does not
/// read.
fn warned_guns(
    report: &Json,
    firing: &[[i32; 3]],
    door: Door,
) -> Result<Vec<([i32; 3], crate::Warning)>, Refused> {
    let misread = |misread: Misread| misread.refused(door.method());
    let arc = |code: &str| ARC_WARNINGS.iter().copied().find(|arc| *arc == code);
    let mut warned = Vec::new();
    for diagnostic in array_of(report, "diagnostics").map_err(misread)? {
        let Some(code) = arc(text_of(diagnostic, "code").map_err(misread)?) else {
            continue;
        };
        for at in array_of(diagnostic, "map_refs").map_err(misread)? {
            let at = crate::wire::voxel(at).map_err(misread)?;
            if firing.contains(&at) {
                warned.push((at, crate::Warning { code, named: true }));
            }
        }
    }
    for left in array_of(report, "left_out").map_err(misread)? {
        if let Some(code) = arc(text_of(left, "code").map_err(misread)?) {
            let warning = crate::Warning { code, named: false };
            warned.extend(firing.iter().map(|at| (*at, warning)));
        }
    }
    Ok(warned)
}

/// Apply a patch of operations through `patch_plan`.
fn patched(wire: &mut Wire<'_, '_>, text: &str, ops: &[Json]) -> Option<String> {
    patched_text(wire, text, &compact(&Json::Array(ops.to_vec())))
}

/// Apply a JSON Patch text through `patch_plan`; `None` when it is refused or
/// its answer carries no text.
fn patched_text(wire: &mut Wire<'_, '_>, text: &str, json_patch: &str) -> Option<String> {
    let answer = wire
        .call(
            "patch_plan",
            object(vec![
                ("playbook_jsonc", string(text)),
                ("json_patch", string(json_patch)),
            ]),
        )
        .ok()?;
    let out = text_of(&answer, "playbook_jsonc").ok()?;
    (!out.is_empty()).then(|| out.to_owned())
}

/// The far features of last round's stones that failed (fix pass 3, item 6;
/// fix pass 4, items 1 to 3): the seat's own route steps the last Push's
/// feed says failed ([`Situation::failed_steps`]), read against last round's
/// own seal as the gateway carried it into this Lull ([`stones_at`]). No call
/// when no step is known to have failed. Failed steps not all known (a
/// resumed Lull, or failures past the pages read) are
/// [`FailedStones::Unread`] with the stones that are known, never "nothing
/// failed".
fn failed_stones(wire: &mut Wire<'_, '_>, situation: &Situation) -> FailedStones {
    let unread = |known: Vec<String>, why: StonesUnread| FailedStones::Unread { known, why };
    match &situation.failed_steps {
        FailedSteps::NotRead => FailedStones::None,
        FailedSteps::Known(seen) if seen.is_empty() => FailedStones::None,
        FailedSteps::Known(seen) => match stones_at(wire, situation, seen) {
            Ok(known) => FailedStones::Known(known),
            Err(why) => unread(Vec::new(), why),
        },
        FailedSteps::Unread { seen, why } if seen.is_empty() => {
            unread(Vec::new(), StonesUnread::Push(*why))
        }
        FailedSteps::Unread { seen, why } => match stones_at(wire, situation, seen) {
            Ok(known) => unread(known, StonesUnread::Push(*why)),
            Err(carried) => unread(Vec::new(), carried),
        },
    }
}

/// The far features of the stones among `steps`, read from last round's own
/// seal as the gateway carried it into this Lull ([`CARRIED_DRAFT_ID`]), each
/// one a `toward` placement naming its feature.
///
/// # Errors
///
/// The [`StonesUnread`] cause when the carried draft is absent (`NOT_FOUND`),
/// stamped with another round, refused, or does not read, or a step is past
/// its route.
fn stones_at(
    wire: &mut Wire<'_, '_>,
    situation: &Situation,
    steps: &[usize],
) -> Result<Vec<String>, StonesUnread> {
    let answer = match wire.call(
        "get_draft",
        object(vec![("draft_id", string(CARRIED_DRAFT_ID))]),
    ) {
        Ok(answer) => answer,
        Err(refusal) if refusal.code == "NOT_FOUND" => return Err(StonesUnread::NoCarriedSeal),
        Err(refusal) => return Err(StonesUnread::CarriedUnread(refusal)),
    };
    // The gateway stamps the carried draft with the round it is carried into.
    match int_of(&answer, "round") {
        Ok(round) if round == i64::from(situation.round) => {}
        Ok(round) => return Err(StonesUnread::CarriedOfRound(round)),
        Err(misread) => return Err(StonesUnread::CarriedUnread(misread.refused("get_draft"))),
    }
    let read = text_of(&answer, "playbook_jsonc")
        .map_err(|misread| misread.refused("get_draft"))
        .and_then(|jsonc| {
            pharmakos_proto::json::read(&crate::wire::strip_comments(jsonc))
                .map_err(|_| malformed("get_draft", "the carried seal does not read"))
        });
    let body = read.map_err(StonesUnread::CarriedUnread)?;
    let Some(Json::Array(route)) = body
        .get("declarative")
        .and_then(|declarative| declarative.get("route"))
    else {
        return Err(StonesUnread::CarriedUnread(malformed(
            "get_draft",
            "the carried seal has no route",
        )));
    };
    let mut known: Vec<String> = Vec::new();
    for index in steps {
        let Some(step) = route.get(*index) else {
            return Err(StonesUnread::CarriedUnread(malformed(
                "get_draft",
                "a failed step past the carried seal's route",
            )));
        };
        if let Some(Json::String(feature)) = step
            .get("place_beacon")
            .and_then(|place| place.get("at"))
            .and_then(|at| at.get("toward"))
            .and_then(|toward| toward.get("feature"))
            .and_then(|feature| feature.get("feature_id"))
        {
            known.push(feature.clone());
        }
    }
    Ok(known)
}

/// A round's "why" with a sentence after it when last round's failed stones
/// were not all known: which stones it left out, and why the rest could not
/// be told.
///
/// PLACEHOLDER: the wording is the operator's, in English, until the one string table exists — owner, S6
fn with_stones(why: String, stones: &FailedStones) -> String {
    let FailedStones::Unread { known, why: unread } = stones else {
        return why;
    };
    let cause = match unread {
        StonesUnread::Push(PushUnread::Resumed) => String::from(
            "the last Push is not in this Lull's feed (a Lull resumed from a save made before \
             saves carried it)",
        ),
        StonesUnread::Push(PushUnread::PastPages) => {
            format!("the feed's failed steps were not all read within {PAGES_MAX} pages")
        }
        StonesUnread::NoCarriedSeal => String::from(
            "steps failed and the gateway carried no seal of this seat's own into this Lull to \
             name them",
        ),
        StonesUnread::CarriedOfRound(round) => {
            format!("steps failed and the carried seal is stamped with round {round}, not this one")
        }
        StonesUnread::CarriedUnread(refused) => format!(
            "steps failed and the carried seal could not be read ({} {}: {})",
            refused.method, refused.code, refused.message
        ),
    };
    let left_out = if known.is_empty() {
        String::new()
    } else {
        format!(" Easy left out the stones toward {}.", known.join(", "))
    };
    format!(
        "{why} (Which of last round's stones failed is not all known, because {cause}, so \
         every stone not known to have failed was weighed.{left_out})"
    )
}

/// A round's "why" with a sentence after it while scouts of the seat's are
/// out: how many, and how long ago the first of them left, in whole seconds
/// rounded down as the briefing rounds them (module docs, "Who is still out").
fn with_scouts(why: String, situation: &Situation) -> String {
    let Some(out) = situation.scouts_out else {
        return why;
    };
    let gone = out.longest_out_ms.get().div_euclid(1_000);
    match out.count.get() {
        1 => format!("{why} 1 scout is out and has not reported, gone {gone} s."),
        scouts => {
            format!("{why} {scouts} scouts are out and have not reported, the first gone {gone} s.")
        }
    }
}

/// Where every candidate weighed would stand, as columns: the ways the
/// Sentry and the House keep clear of.
fn sites_of(evaluated: &[Candidate]) -> Vec<[i32; 2]> {
    evaluated
        .iter()
        .map(|candidate| [candidate.place[0], candidate.place[1]])
        .collect()
}

/// The round's why once its own plan is taken: the composition's, then the
/// guns', the House's, the network's, the pledge's and the scans', then the
/// scouts still out, after the seed line, with last round's stones
/// said when they were not all known.
fn sealed_why(situation: &Situation, composed: &str, round: &Played) -> String {
    let why = [
        crate::guns::guns_why(&round.guns),
        crate::house::house_why(&round.house),
        crate::network::joins_why(&round.joins),
        crate::network::network_why(&round.network),
        crate::surety::surety_why(&round.surety),
        crate::house::scan_why(&round.scan),
        crate::tamper::doubt_why(&round.doubt),
        crate::tamper::strip_why(&round.strip),
    ]
    .into_iter()
    .flatten()
    .fold(composed.to_owned(), |why, more| format!("{why} {more}"));
    let why = with_scouts(why, situation);
    with_stones(compose::with_seed(situation, &why), &round.failed_stones)
}

/// Offer `text` at `door`, and say whether it was taken: a refusal, and an
/// answer that does not read, are not taken.
fn submit(wire: &mut Wire<'_, '_>, door: Door, text: &str) -> bool {
    offer(wire, door, text).is_ok_and(|offered| offered.taken)
}

/// The steps the round's cards may have written, each with its card's name
/// and why ([`crate::draft::Written`]): the composition's, named by the claim
/// each came from, then the guns', the network's and the pledge's when the
/// round took them, the House's and the scans'. A repair may take a goal back out, and the network writes the core's
/// visit, the partner's or both, so a step listed here is a part only where
/// the final text holds it ([`crate::draft::drafted`]).
///
/// # Errors
///
/// [`Undrafted::NoCard`] for a step whose claim names no card for its kind,
/// which no claim a card made can be.
fn written(
    composed: &Composed,
    cards: &crate::doctrine::Round,
    round: &Played,
    sentry: Option<&crate::sentry::Sentry>,
) -> Result<Vec<Written>, Undrafted> {
    let sentry_label = sentry.and_then(|sentry| crate::compose::label_of(&sentry.step));
    let mut out: Vec<Written> = Vec::with_capacity(composed.authored.len().saturating_add(3));
    for authored in &composed.authored {
        let card = cards
            .by
            .get(authored.claim)
            .and_then(|by| by.of(authored.kind))
            .ok_or(Undrafted::NoCard)?;
        // The Sentry's sentence as the arc check left it: its facing, a
        // Fix's turn, or a warning that stands; none when its step was
        // taken out, which then names no part.
        let line = match (sentry, &sentry_label) {
            (Some(sentry), Some(label)) if *label == authored.label => {
                match crate::sentry::settled_why(sentry, &round.sentry) {
                    Some(line) => line,
                    None => continue,
                }
            }
            _ => authored.line.clone(),
        };
        out.push(Written {
            label: authored.label.clone(),
            card: card.to_owned(),
            line,
        });
    }
    if let (Some(card), Some(line)) = (&cards.guns_card, crate::guns::guns_why(&round.guns)) {
        out.push(Written {
            label: String::from(crate::guns::ARM_GUNS),
            card: card.clone(),
            line,
        });
    }
    if let (Some(card), Some(line)) = (
        &cards.network_card,
        crate::network::network_why(&round.network),
    ) {
        for label in [
            crate::network::COMMISSION_CORE,
            crate::network::COMMISSION_STAKE,
        ] {
            out.push(Written {
                label: String::from(label),
                card: card.clone(),
                line: line.clone(),
            });
        }
    }
    if let (Some(card), Some(line)) = (
        &cards.underwrite_card,
        crate::surety::surety_why(&round.surety),
    ) {
        out.push(Written {
            label: String::from(crate::surety::UNDERWRITE_CORE),
            card: card.clone(),
            line,
        });
    }
    if let (crate::HouseRound::Written { line: studied, .. }, Some(line)) =
        (&round.house, crate::house::house_why(&round.house))
    {
        let card = cards
            .houses
            .iter()
            .find(|card| card.line == *studied)
            .ok_or(Undrafted::NoCard)?;
        out.push(Written {
            label: String::from(crate::house::RAISE_HOUSE),
            card: card.card.clone(),
            line,
        });
    }
    if let (crate::ScanRound::Written { stakes }, Some(card), Some(line)) = (
        &round.scan,
        &cards.scan_card,
        crate::house::scan_why(&round.scan),
    ) {
        for stake in stakes {
            out.push(Written {
                label: crate::house::scan_label(stake),
                card: card.clone(),
                line: line.clone(),
            });
        }
    }
    tampering_written(&mut out, cards, round);
    Ok(out)
}

/// [`written`]'s parts of the scans of Stakes in doubt and of the strip.
fn tampering_written(out: &mut Vec<Written>, cards: &crate::doctrine::Round, round: &Played) {
    if let (crate::DoubtRound::Written { stakes, .. }, Some(card), Some(line)) = (
        &round.doubt,
        &cards.doubt_card,
        crate::tamper::doubt_why(&round.doubt),
    ) {
        for stake in stakes {
            out.push(Written {
                label: crate::tamper::clear_label(stake),
                card: card.clone(),
                line: line.clone(),
            });
        }
    }
    if let (crate::StripRound::Written { .. }, Some(card), Some(line)) = (
        &round.strip,
        &cards.strip_card,
        crate::tamper::strip_why(&round.strip),
    ) {
        out.push(Written {
            label: String::from(crate::tamper::STRIP_SENTRY),
            card: card.clone(),
            line,
        });
    }
}

/// One suggestion per template Easy knows and the library lists, in
/// declaration order: own beacons and fixed targets only. Each `why` opens
/// with the seed line (decision C15: recorded, unused).
///
/// Which templates the operator suggests for a human (all five Easy knows),
/// and that a suggestion names only the seat's own beacons and named
/// features (Easy's row; decisions-log item 111, section D), except a raid's
/// target, which names another seat's beacon by the `e_NN` the seat's own
/// listing gives it, or another seat's commander it sees (S2's `opra`).
///
/// PLACEHOLDER: the templates suggested to a human, and own beacons, named features and a raid's own-knowledge target only — owner, S5
fn suggestions(
    situation: &Situation,
    tuning: &Tuning,
    evaluated: &[Candidate],
    declared: &[Declared],
    safe: Option<&SafePlan>,
    card: &dyn Fn(GoalKind) -> Option<String>,
) -> Vec<Suggestion> {
    let fill = compose::fill_ms(situation);
    let mut out: Vec<Suggestion> = Vec::new();
    for template in declared {
        let mut parameters: Vec<SuggestedValue> = Vec::new();
        // The goal the suggestion offers, whose card names it.
        let mut offered: Option<GoalKind> = None;
        let mut put = |pointer: Option<&str>, value: String| {
            if let Some(pointer) = pointer {
                parameters.push(SuggestedValue {
                    pointer: pointer.to_owned(),
                    value,
                });
            }
        };
        let covering = template.pointer_ending("/place_beacon/at/covering");
        let why = match template.template_id.as_str() {
            EXPAND_AND_MINE => match (candidates::best_for(evaluated, EXPAND_AND_MINE), fill) {
                (Some(best), Some(fill)) => {
                    offered = Some(candidates::kind_of(&best.goal));
                    put(covering, named_text(best.goal.feature()));
                    compose::why_for(best, 1, fill)
                }
                _ => compose::why_none(Kind::Seam),
            },
            HOLD_AND_BUILD => match (candidates::best_for(evaluated, HOLD_AND_BUILD), fill) {
                (Some(best), Some(fill)) => {
                    offered = Some(candidates::kind_of(&best.goal));
                    put(covering, named_text(best.goal.feature()));
                    // The wizard's playbook is the template alone, with no
                    // step at the core, so nothing is held back for one. The
                    // goal was costed from the core, where the commander
                    // opens round 1.
                    if let Some(hold) = compose::hold_left(best, fill, 0) {
                        put(template.pointer_ending("/hold/ms"), hold.to_string());
                    }
                    compose::why_for(best, 1, fill)
                }
                _ => compose::why_no_vent(&candidates::no_vent(situation, tuning)),
            },
            // The guard post's site, whatever it is worth this round: the
            // person decides whether to place it, and the why says what Easy
            // would weigh.
            DEFEND_THE_CORE => match (candidates::guard_site(evaluated), fill) {
                (Some(site), Some(fill)) => {
                    offered = Some(candidates::kind_of(&site.goal));
                    put(covering, named_text(site.goal.feature()));
                    if let Some(hold) = compose::hold_left(site, fill, 0) {
                        put(template.pointer_ending("/hold/ms"), hold.to_string());
                    }
                    format!(
                        "{} {}",
                        compose::why_for(site, 1, fill),
                        compose::guard_reason(situation, tuning)
                    )
                }
                _ => compose::why_no_guard(),
            },
            // The nearest raid any route reaches, whatever it is worth this
            // round, as the guard's site is offered: the person decides.
            RAID_AN_ENEMY_BEACON => match (candidates::raid_site(evaluated), fill) {
                (Some(site), Some(fill)) => {
                    offered = Some(candidates::kind_of(&site.goal));
                    if let candidates::Goal::Raid { seam, target } = &site.goal {
                        put(covering, named_text(seam));
                        put(
                            template.pointer_ending("/attack/target"),
                            compact(&target.json()),
                        );
                        put(
                            template.pointer_ending("/attack/staging"),
                            compact(&crate::wire::voxel_json(site.place)),
                        );
                    }
                    if let Some(hold) = compose::hold_left(site, fill, 0) {
                        put(template.pointer_ending("/hold/ms"), hold.to_string());
                    }
                    compose::why_for(site, 1, fill)
                }
                _ => compose::why_no_raid(),
            },
            SAFE_PLAYBOOK => {
                if let Some(plan) = safe.filter(|plan| !plan.own) {
                    put(
                        template.pointer_ending("/declarative/route"),
                        plan.route.clone(),
                    );
                }
                safe::why_safe(situation, safe)
            }
            _ => continue,
        };
        out.push(Suggestion {
            template_id: template.template_id.clone(),
            parameters,
            why: compose::with_seed(situation, &why),
            why_card: offered.and_then(card).unwrap_or_default(),
        });
    }
    out
}

/// The compact JSON text of a feature reference by name, as a parameter
/// value: `{"feature_id":"vent_324_16"}`.
fn named_text(feature: &str) -> String {
    compact(&object(vec![("feature_id", string(feature))]))
}
