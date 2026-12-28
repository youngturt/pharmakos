// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Composing a round: greedy insertion by utility per second, and the "why".
//!
//! Spec section 14: "compose visit goals by greedy insertion by utility per
//! second until the route fills its target share of the segment (the
//! segment's length comes from the snapshot)". At Easy the share is 70 %.
//!
//! # One ranking
//!
//! Every candidate -- a placement, a tap, a stone, a raid, the guard post and
//! the Survey post -- is scored in the same terms ([`crate::candidates`]) and
//! funded in score order from **one** budget: the share, the treasury and the
//! kW headroom (the forecast's supply less its draw; S3's `opr3`, fix pass 2,
//! item 2). A doctrine's card outside its pool is funded where the card
//! stands, so a card before the pool is funded ahead of that ranking. Easy's
//! Resonance Spire is, as ruled, once the licence is held (S3's plan,
//! decisions 6 and 13); Raider's and Sapper's is their last card, after the
//! pool. The Survey post is, in every shipped doctrine (M7's
//! `sense3-scouts`). A Sensor Spire's card would be funded the same way (M7's
//! `sense3-spire`; no shipped doctrine holds one, decisions-log item 383
//! (13)).
//! The guard post was funded ahead too, in the round after a Push in which
//! the commander died (S2's plan, decision 35), until the defeat rule: a seat
//! whose Keybearer dies plans no further round (decisions-log items 235 and
//! 236), so the guard is ranked on its threat like every other candidate.
//! The top-k of what those leave -- every candidate worth something
//! whose time fits the share and that the walk would not refuse for good, by
//! utility per second, ties to the lowest id -- is walked in rank order.
//! Whatever the walk funds, a post or a goal, takes its time out of the
//! share, so the places of the top-k the walk has not yet used are cut again
//! against what is left (the owner's "Re-cut it now", decisions-log item 238,
//! after a post; and "Yes, both", item 252, after a goal too): a goal that
//! no longer fits gives its place to the next that does. Every cut, the
//! first included, also leaves out a candidate the walk is certain to refuse
//! whatever it funds next ([`refused_for_good`], item 252): a post when a
//! post is funded or no Defend the Core template is declared, a goal of
//! another template than the first, a feature something funded already
//! names, a second stone, and anything whose price is past the treasury left
//! or, for a post, whose draw is past the headroom left. Each of those only
//! hardens as the walk funds more, so the place it would have held goes to
//! the next candidate that can be funded. The walk:
//!
//! * a **post** (the guard, the Survey post) is funded when no post is yet:
//!   both cover the post seam beside the core, so a round places one; its step
//!   goes in front of the template's, beside the core where the route opens;
//! * a **goal** is funded when it is the same template's goal as the first
//!   (the first chooses the template), names a feature no goal or post before
//!   it names, is the round's one stone if it is a stone, and fits what is
//!   left of the budget, its timeout fitting the round.
//!
//! Each further goal becomes one more step of the template -- a Mine beacon
//! covering its seam for Expand & Mine; a Build beacon covering its vent, a
//! Generator added to an existing beacon's list, or a stepping stone placed
//! `toward` a far feature, for Hold & Build -- written as a JSON Patch the
//! gateway's `patch_plan` applies to the template's own instantiation, so
//! comments and layout survive. A round with a post and no goal fills Defend
//! the Core with the guard, or the Safe Playbook template's frame with the
//! Survey post.
//!
//! Every target the patch writes is a **name** (Easy's row: "fixed targets
//! only"; `docs/design/targeting.md`, its surfaces section): the template's description,
//! "the nearest seam (or vent) you do not cover yet", becomes the feature Easy
//! chose, `{"feature_id": "seam_348_31"}`. Since walk-in
//! (`docs/design/targeting.md`, "Companion changes") a `place_beacon` walks
//! to its site itself, so no walk is written before it.
//!
//! # The core's dig depth
//!
//! Every composed route **opens** with one more step, at the seat's core: a
//! settings row giving its Mine settings a `dig_max_depth`
//! ([`deepen_core`]; decisions-log item 133 (3) (a)). The core is on the
//! Build mandate, and its starting mining drone works the starting seam
//! because a unit's kind is its job (item 127 (6)); at the default depth of
//! 0 it takes the seam's top layer and stops, which is the demo's F2. The
//! safe playbook ends with the same step ([`crate::safe`]), so a seat nobody
//! edits keeps earning past round 2.
//!
//! It goes first so that it lands however the rest of the route runs: a
//! setting persists, and the commander opens round 1 beside its core, so
//! there it costs little more than its interface time. Every goal is costed
//! from the core ([`crate::candidates::evaluate`]). The share is the visit
//! goals' (spec section 14: "compose visit goals ... until the route fills
//! its target share"), so the core's step is not inserted into it: its cost
//! -- the walk from the commander to the core, each candidate's `lead_ms`,
//! and the interface time -- comes out of Hold & Build's hold, so that route
//! still ends at the share, and is otherwise carried by the part of the
//! segment Easy leaves unfilled. A hold with nothing left for it is taken out
//! rather than left at the template's own length.
//!
//! # Each step's timeout
//!
//! A `place_beacon`'s `timeout_ms` bounds its walk up to arrival (the sim's
//! `begin_visit` and `begin_deploy` stop the clock), and a step that runs past
//! it fails `timeout`. So every placement Easy composes -- the template's own
//! place step, each copy of it, a stone, the guard post, the Survey post --
//! carries a timeout **derived from its own price** ([`timeout_ms`]), never
//! the template's literal (S3's `opr3`, fix pass 2, item 1: Hold & Build's
//! 60 s, copied onto a stone whose priced walk was 80 s, failed it from round
//! 2): the walk back from the step before it, its own walk and its on-site
//! time as [`crate::price`] gives it, plus the travel estimate's own
//! allowance for the wait before a walk starts (`walk_allowance_ms` in
//! [`crate::tuning`], a derived bound). A step whose timeout is longer than
//! the segment cannot finish in the round, and is not composed. A tap and the
//! core's own steps are `interface` steps with no timeout, as the library's
//! own `interface` steps have none.
//!
//! No lookahead of any kind: a goal is inserted on its own estimate, and
//! nothing asks what the match would do with it (AGENTS.md section 3 rule 2).

use pharmakos_proto::doctrine::SpireKind;
use pharmakos_proto::json::Json;

use crate::candidates::{Candidate, Goal, NoVent, RaidTarget, core_threat, route_index, tap_step};
use crate::doctrine::{Claim, Kind as GoalKind, Walk};
use crate::easy::{
    CORE_DIG_MAX_DEPTH, DEFEND_THE_CORE, EASY_ROUTE_FILL_PERCENT, SAFE_PLAYBOOK, SURVEY_SCOUT_COUNT,
};
use crate::playbook::{Declared, op, pointer_get, with_member, with_pointer};
use crate::sentry::{Sentry, sentry_why};
use crate::situation::{Kind, Situation};
use crate::tuning::Tuning;
use crate::wire::{number, object, string, voxel_json};

/// A composed round: the template and the patch that fills it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Composed {
    /// Which template.
    pub(crate) template_id: &'static str,
    /// The JSON Patch, applied to the template's own instantiation.
    pub(crate) patch: Vec<Json>,
    /// For each goal after the first, the patch that takes it out again:
    /// the repair of last resort.
    pub(crate) removals: Vec<Vec<Json>>,
    /// Why, in the sentences the playbook's note carries after its seed line.
    pub(crate) why: String,
    /// The JSON Pointer of the Sentry's step in the composed route, when the
    /// patch writes one ([`crate::sentry`]): right after the core's dig depth,
    /// so the arc check can take it out whatever its report says.
    pub(crate) sentry_step: Option<String>,
    /// Each step a claim on the purse wrote, by its label (M4's `draft1`):
    /// what a Steward's draft names its parts by. The core's dig depth and
    /// the template's own steps are the engine's and the library's, written
    /// by no card, so none of them is here.
    pub(crate) authored: Vec<Authored>,
    /// Whether the round's House was funded (M5's `study3`): its step is not
    /// in the patch, since it comes with the round's last steps
    /// ([`crate::house`]).
    pub(crate) house: bool,
}

/// One step a claim on the round's purse wrote ([`Composed::authored`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Authored {
    /// The step's label, as the composed route carries it.
    pub(crate) label: String,
    /// Which claim, by its place in the round's claims
    /// ([`crate::doctrine::Round::by`] names its card).
    pub(crate) claim: usize,
    /// The kind of goal it serves, for a walk's step; none for a Spire's
    /// and the Sentry's.
    pub(crate) kind: Option<GoalKind>,
    /// Why, in one sentence of English.
    pub(crate) line: String,
}

/// The claim each funded part came from ([`Funded`]), in [`fund`]'s
/// numbering of the round's claims.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Bys {
    sentry: Option<usize>,
    post: Option<usize>,
    house: Option<usize>,
}

/// A Spire queued at the core, by the card that raises its kind (S3's plan,
/// `opr3`, decisions 6 and 13; M7's `sense3-spire`): once the seat holds that
/// Spire's licence, while no Spire of that kind of the seat's stands or is
/// going up, and while the grid's headroom carries its draw. It is **funded
/// where its card stands** (module docs, "One ranking"), Easy's ahead of the
/// ranking: its price and draw come out of the budget before any later
/// claim's, and its time out of the hold.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Spire {
    /// Which Spire.
    pub(crate) kind: SpireKind,
    /// The core's `b_NN`, where it is queued.
    pub(crate) core: String,
    /// Game milliseconds it costs the route: one more visit at the core, its
    /// handshake and its one `queue_structure` row ([`crate::price`]).
    pub(crate) time_ms: i64,
    /// Whole $ the row takes when it commits.
    pub(crate) cost_dollars: i64,
    /// Whole kW it draws once it stands.
    pub(crate) draw_kw: i64,
}

/// The Spires the round's claims would queue, in the claims' order.
pub(crate) fn spires(situation: &Situation, tuning: &Tuning, claims: &[Claim]) -> Vec<Spire> {
    claims
        .iter()
        .filter_map(|claim| match claim {
            Claim::Spire(kind) => spire(situation, tuning, *kind),
            Claim::Walk(_) | Claim::Sentry | Claim::House(_) => None,
        })
        .collect()
}

/// The Spire of `kind` a card would queue this round, or `None`: no licence
/// for that kind, no core, a view that did not complete (so a Spire already
/// queued could not be seen), or a Spire of that kind of the seat's in view.
/// The Resonance Spire's finished work shows on the core too, whose sphere it
/// grows, so a core past the base radius queues no second one; the Sensor
/// Spire grows nothing and is not read there. The treasury and the kW budget
/// are the composition's to weigh ([`compose`]).
///
/// One Resonance Spire per beacon is the sim's rule (`spire_present`, and the
/// verifier's E0513), and the operator queues one only at its core, so any of
/// the seat's is the core's. A Sensor Spire has no such rule; its play raises
/// one while none stands, as the schema says (`raise_sensor_spire`).
fn spire(situation: &Situation, tuning: &Tuning, kind: SpireKind) -> Option<Spire> {
    if !situation.holds(kind.licence())
        || !situation.view_complete()
        || situation.own_spire_seen(kind)
    {
        return None;
    }
    let core = situation.core()?;
    let grown = match kind {
        SpireKind::Resonance => core.sphere_radius_voxels? != tuning.sphere_radius_voxels,
        SpireKind::Sensor => false,
    };
    if grown {
        return None;
    }
    let row = tuning.spire(kind);
    Some(Spire {
        kind,
        core: core.id.clone(),
        time_ms: crate::price::step_ms(&spire_step(&core.id, kind), tuning)?,
        cost_dollars: row.cost_dollars,
        draw_kw: row.draw_kw,
    })
}

/// The label of a Spire's step ([`spire_step`]), one a kind: a draft finds
/// its parts by label.
const fn spire_label(kind: SpireKind) -> &'static str {
    match kind {
        SpireKind::Resonance => "queue_spire",
        SpireKind::Sensor => "queue_sensor_spire",
    }
}

/// The step that queues a Spire of `kind` at the core: one
/// `queue_structure` row, skipped rather than retried if it fails (the
/// licence voided, the core gone, no free column in its sphere, a Resonance
/// Spire already going up).
pub(crate) fn spire_step(core: &str, kind: SpireKind) -> Json {
    object(vec![
        ("label", string(spire_label(kind))),
        (
            "interface",
            object(vec![
                ("beacon", object(vec![("beacon_id", string(core))])),
                (
                    "rows",
                    Json::Array(vec![object(vec![(
                        "queue_structure",
                        object(vec![("blueprint_id", string(kind.blueprint()))]),
                    )])]),
                ),
            ]),
        ),
        ("on_fail", object(vec![("action", string("SKIP"))])),
    ])
}

/// Why a Spire is queued.
///
/// PLACEHOLDER: the wording is the operator's, in English, until the one string table exists — owner, S6
fn spire_why(spire: &Spire, alone: bool) -> String {
    format!(
        "{} a {} at the core {}, which your licence allows, for $ {} and {} kW \
         of draw once it stands.",
        if alone { "Queue" } else { "Then queue" },
        match spire.kind {
            SpireKind::Resonance => "Resonance Spire",
            SpireKind::Sensor => "Sensor Spire",
        },
        spire.core,
        spire.cost_dollars,
        spire.draw_kw
    )
}

/// The share of the segment the route may fill, game milliseconds; `None`
/// when the segment's length does not fit the arithmetic.
pub(crate) fn fill_ms(situation: &Situation) -> Option<i64> {
    situation
        .segment_ms
        .max(0)
        .checked_mul(EASY_ROUTE_FILL_PERCENT)?
        .checked_div(100)
}

/// A composed step's timeout, game milliseconds: the walk back from the step
/// before it (`back_ms`), the step's own walk from the core and its on-site
/// time, and the travel estimate's allowance for the wait before a walk starts
/// ([`crate::tuning::Tuning::walk_allowance_ms`]); `None` when it does not fit
/// a step's `int32`.
///
/// Every goal is estimated from the core, so a step after another starts its
/// walk where that one stood: its walk is bounded by the way back to the core
/// plus its own way out, and the way back is costed as the way there.
///
/// PLACEHOLDER: the way back to the core costed as the way there, not estimated — owner, S5, with Normal and Hard
pub(crate) fn timeout_ms(back_ms: i64, step: &Candidate, tuning: &Tuning) -> Option<i64> {
    let timeout = back_ms
        .checked_add(step.walk_ms)?
        .checked_add(step.on_site_ms)?
        .checked_add(tuning.walk_allowance_ms)?;
    (timeout <= i64::from(i32::MAX)).then_some(timeout)
}

/// A step's timeout when it fits the round: one past the segment cannot
/// finish before the segment ends, so the step is not composed.
fn timeout_within(
    back_ms: i64,
    step: &Candidate,
    tuning: &Tuning,
    situation: &Situation,
) -> Option<i64> {
    timeout_ms(back_ms, step, tuning).filter(|timeout| *timeout <= situation.segment_ms)
}

/// The step that gives the core's Mine settings Easy's dig depth
/// ([`CORE_DIG_MAX_DEPTH`]): one settings row at the core, skipped rather
/// than retried if it fails (the core gone, say). It switches no mandate,
/// recycles nothing and places nothing.
pub(crate) fn deepen_core(core: &str) -> Json {
    object(vec![
        ("label", string("deepen_core")),
        (
            "interface",
            object(vec![
                ("beacon", object(vec![("beacon_id", string(core))])),
                (
                    "rows",
                    Json::Array(vec![object(vec![(
                        "set_mandate_settings",
                        object(vec![(
                            "mine",
                            object(vec![(
                                "dig_max_depth",
                                number(i64::from(CORE_DIG_MAX_DEPTH)),
                            )]),
                        )]),
                    )])]),
                ),
            ]),
        ),
        ("on_fail", object(vec![("action", string("SKIP"))])),
    ])
}

/// The declared template of this id.
fn declared_template<'d>(declared: &'d [Declared], template_id: &str) -> Option<&'d Declared> {
    declared.iter().find(|held| held.template_id == template_id)
}

/// The walk back the template's first goal starts with: none for a template
/// whose place step is not its first (Defend the Core's and Raid's open with
/// their own `to_core`, so the commander stands at the core when it starts),
/// else the walk back from the last post in front of the template's steps.
/// `None` when the template is not declared or names no place step.
fn lead_back(declared: &[Declared], template_id: &str, posts_back_ms: i64) -> Option<i64> {
    let template = declared_template(declared, template_id)?;
    let index = route_index(template.pointer_ending("/place_beacon/at/covering")?)?;
    Some(if index > 0 { 0 } else { posts_back_ms })
}

/// The post a round places in front of the template's steps. The guard post
/// and the Survey post both cover the post seam beside the core
/// ([`crate::candidates`]), so a round places one of them at most.
#[derive(Clone, Copy)]
enum Post<'a> {
    /// A Defend beacon guarding the core and the commander.
    Guard(&'a Candidate),
    /// A Survey beacon whose scouts look over the far half of the map.
    Survey(&'a Candidate),
}

impl<'a> Post<'a> {
    /// The candidate it is.
    const fn candidate(self) -> &'a Candidate {
        match self {
            Post::Guard(candidate) | Post::Survey(candidate) => candidate,
        }
    }
}

/// A Spire the round funds, with the claim it came from.
#[derive(Clone, Copy)]
struct Queued<'a> {
    spire: &'a Spire,
    claim: usize,
}

/// What one round funds.
struct Funded<'a> {
    /// The post in front of the template's steps, if one is funded.
    post: Option<Post<'a>>,
    /// The Spires queued at the core, in the claims' order: one of a kind.
    spires: Vec<Queued<'a>>,
    /// The Sentry raised at the core, if it is funded: last, from what the
    /// rest leave ([`crate::sentry`]).
    sentry: Option<&'a Sentry>,
    /// The goals, in rank order.
    goals: Vec<Candidate>,
    /// The claim each of `goals` came from, in their order.
    goal_by: Vec<usize>,
    /// The claims the post, the Sentry and the House came from.
    by: Bys,
}

/// How many of the evaluated candidates the round's budget would fund on
/// their own: each one funded alone, by the same rules as the round (its
/// worth above zero, its time, price and draw within the budget, its timeout
/// within the segment). What a round that seals its safe playbook is held
/// to: zero (S3's `opr3`, fix pass 3, item 1).
pub(crate) fn fundable(
    situation: &Situation,
    tuning: &Tuning,
    evaluated: &[Candidate],
    declared: &[Declared],
) -> usize {
    let Some(fill) = fill_ms(situation) else {
        return 0;
    };
    evaluated
        .iter()
        .filter(|candidate| {
            fund(
                situation,
                tuning,
                declared,
                std::slice::from_ref(*candidate),
                &[Claim::Walk(EVERY_KIND)],
                (&[], None, None),
                fill,
            )
            .is_some_and(|funded| funded.post.is_some() || !funded.goals.is_empty())
        })
        .count()
}

/// What the round adds beside its walks, each composed before it is funded:
/// the Spires ([`spires`]), the Sentry and the House (M5's `study3`).
pub(crate) type Additions<'a> = (
    &'a [Spire],
    Option<&'a Sentry>,
    Option<&'a crate::house::House>,
);

/// A walk over every kind of goal, worth over time, as many as fit: what
/// [`fundable`] funds each candidate alone by.
pub(crate) const EVERY_KIND: Walk = Walk {
    kinds: crate::doctrine::Kinds::all(),
    order: crate::doctrine::Order::BestWorthForTime,
    one: false,
};

/// Fund the round from one budget (module docs, "One ranking"), claim by
/// claim in the doctrine's order ([`crate::doctrine::Round`]): each Spire
/// where its card stands, each walk's top-k in rank order, its unwalked
/// places cut again once it funds something, and the Sentry where its card
/// stands, and the round's House where the card on its line stands (M5's
/// `study3`). Easy's doctrine claims the Resonance Spire, the Survey post, one walk
/// over every other kind, the Sentry and its House, in that order. `None`
/// when the headroom does not fit the arithmetic.
fn fund<'a>(
    situation: &Situation,
    tuning: &Tuning,
    declared: &[Declared],
    evaluated: &'a [Candidate],
    claims: &[Claim],
    (spires, sentry, house): Additions<'a>,
    fill: i64,
) -> Option<Funded<'a>> {
    let defend = declared_template(declared, DEFEND_THE_CORE).is_some();
    let mut purse = Purse {
        share: fill,
        treasury: situation.economy.treasury,
        headroom: situation
            .economy
            .supply_kw
            .checked_sub(situation.economy.draw_kw)?,
    };
    let mut funded = Funded {
        post: None,
        spires: Vec::new(),
        sentry: None,
        goals: Vec::new(),
        goal_by: Vec::new(),
        by: Bys::default(),
    };
    let core = situation.core().map(|core| core.id.as_str());
    let ground = Ground {
        segment_ms: situation.segment_ms,
        tuning,
        declared,
        defend,
    };
    // Every walk's candidates, so a candidate one walk weighed is never
    // weighed again by the next.
    let mut walked: Vec<usize> = Vec::new();
    for (index, claim) in claims.iter().enumerate() {
        match claim {
            // Its step is at the core the route opens at, so a seat shown no
            // core queues no Spire; its time comes out of the hold, as the
            // core's step's does, rather than the share.
            Claim::Spire(kind) => {
                if let Some(spire) = spires.iter().find(|spire| spire.kind == *kind)
                    && core == Some(spire.core.as_str())
                    && purse.spend(0, spire.cost_dollars, spire.draw_kw)
                {
                    funded.spires.push(Queued {
                        spire,
                        claim: index,
                    });
                }
            }
            Claim::Walk(walk) => walk_claim(
                situation,
                tuning,
                &ground,
                evaluated,
                (walk, index),
                &mut walked,
                &mut purse,
                &mut funded,
            ),
            // Its time comes out of the hold, as the core's other steps'
            // does, so it spends none of the share.
            Claim::Sentry => {
                funded.sentry = sentry
                    .filter(|sentry| core == Some(sentry.core.as_str()))
                    .filter(|sentry| purse.spend(0, sentry.cost_dollars, sentry.draw_kw));
                if funded.sentry.is_some() {
                    funded.by.sentry = Some(index);
                }
            }
            // Its time comes out of nothing: its step comes with the round's
            // last steps, which fall together if the plan stops qualifying.
            Claim::House(line) => {
                if funded.by.house.is_none()
                    && let Some(house) = house.filter(|house| house.line == *line)
                    && purse.spend(0, house.cost_dollars, house.draw_kw)
                {
                    funded.by.house = Some(index);
                }
            }
        }
    }
    Some(funded)
}

/// One walk of [`fund`]: it uses the top-k's places one by one, and when it
/// funds anything, the places it has left are cut again against what is left
/// of the budget, leaving out what the walk would now refuse for good (module
/// docs, "One ranking"). A lone card's walk stops at its first funded goal.
#[expect(
    clippy::too_many_arguments,
    reason = "the walk's inputs and the round's running state, each its own"
)]
fn walk_claim<'a>(
    situation: &Situation,
    tuning: &Tuning,
    ground: &Ground<'_>,
    evaluated: &'a [Candidate],
    (walk, claim): (&Walk, usize),
    walked: &mut Vec<usize>,
    purse: &mut Purse,
    funded: &mut Funded<'a>,
) {
    let declared = ground.declared;
    let defend = ground.defend;
    let by = crate::candidates::By {
        kinds: walk.kinds,
        order: walk.order,
    };
    let list = crate::candidates::ranked_rest(
        evaluated,
        purse.share,
        walked,
        crate::easy::EASY_TOP_K,
        by,
        |candidate| refused_for_good(candidate, funded, purse, ground),
    );
    let mut rest = list.into_iter();
    while let Some(candidate) = rest.next() {
        walked.push(candidate.id);
        let held = (funded.post.is_some(), funded.goals.len());
        match candidate.goal {
            Goal::Guard { .. } | Goal::Survey { .. } => {
                if defend {
                    fund_post(situation, tuning, declared, purse, funded, candidate);
                }
            }
            Goal::Mine { .. }
            | Goal::Generator { .. }
            | Goal::Tap { .. }
            | Goal::Raid { .. }
            | Goal::Stone { .. } => {
                fund_goal(situation, tuning, declared, purse, funded, candidate);
            }
        }
        if held != (funded.post.is_some(), funded.goals.len()) {
            // What this walk funded is this claim's.
            if !held.0 && funded.post.is_some() {
                funded.by.post = Some(claim);
            }
            if funded.goals.len() > held.1 {
                funded.goal_by.push(claim);
            }
            if walk.one {
                return;
            }
            // Every reason a cut leaves a candidate out only hardens as the
            // walk funds more, so every candidate this cut can hold passed the
            // filters of the cut before, and none ranks above one already
            // walked: the walk keeps its rank order. It may hold one the cut
            // before had no place for, which is the point; the places stay
            // those the cut before had not used, so the walk still reads at
            // most the top-k's number of candidates.
            let places = rest.len();
            rest = crate::candidates::ranked_rest(
                evaluated,
                purse.share,
                walked,
                places,
                by,
                |candidate| refused_for_good(candidate, funded, purse, ground),
            )
            .into_iter();
        }
    }
}

/// What the walk judges by and never changes while it walks: the segment,
/// the rules, the declared templates and whether Defend the Core is one.
struct Ground<'g> {
    segment_ms: i64,
    tuning: &'g Tuning,
    declared: &'g [Declared],
    defend: bool,
}

/// Whether the walk refuses `candidate` whatever it funds after this
/// (decisions-log item 252), so a cut leaves it out rather than give it a
/// place it could only waste. Each reason only hardens as the walk funds
/// more: the purse only shrinks, a funded post or goal is never unfunded,
/// the first goal's template never changes, and a post's timeouts read only
/// itself and the first goal ([`post_out_of_time`]). A goal's timeout, which
/// depends on the goal walked before it, can still change, so it is not one
/// of them and stays the walk's to judge ([`fund_goal`]).
fn refused_for_good(
    candidate: &Candidate,
    funded: &Funded<'_>,
    purse: &Purse,
    ground: &Ground<'_>,
) -> bool {
    if purse.short(candidate.time_ms, candidate.cost_dollars, 0) {
        return true;
    }
    match candidate.goal {
        Goal::Guard { .. } | Goal::Survey { .. } => {
            let draw = match candidate.goal {
                Goal::Survey { .. } => ground.tuning.survey_draw_kw,
                Goal::Guard { .. }
                | Goal::Mine { .. }
                | Goal::Generator { .. }
                | Goal::Tap { .. }
                | Goal::Raid { .. }
                | Goal::Stone { .. } => ground.tuning.guard_draw_kw,
            };
            !ground.defend
                || post_ruled_out(funded, candidate)
                || post_out_of_time(ground, funded, candidate)
                || purse.short(0, 0, draw)
        }
        Goal::Mine { .. }
        | Goal::Generator { .. }
        | Goal::Tap { .. }
        | Goal::Raid { .. }
        | Goal::Stone { .. } => goal_ruled_out(funded, candidate),
    }
}

/// What funded rules a post out for the round: a post already funded (both
/// cover the post seam beside the core, so a round places one), or a goal
/// naming its feature.
fn post_ruled_out(funded: &Funded<'_>, candidate: &Candidate) -> bool {
    funded.post.is_some()
        || funded
            .goals
            .iter()
            .any(|goal| goal.goal.feature() == candidate.goal.feature())
}

/// Whether a post's timeouts rule it out: its own past the segment, or, once
/// a first goal is funded, the first goal's past it when its walk starts at
/// the post's site. The first reads only the post; the second only the post
/// and the first goal, which never changes once funded; so either, once
/// true, stays true for the rest of the walk.
fn post_out_of_time(ground: &Ground<'_>, funded: &Funded<'_>, candidate: &Candidate) -> bool {
    let within = |back: i64, step: &Candidate| {
        timeout_ms(back, step, ground.tuning).is_some_and(|timeout| timeout <= ground.segment_ms)
    };
    !within(0, candidate)
        || funded.goals.first().is_some_and(|first| {
            !lead_back(ground.declared, first.goal.template(), candidate.walk_ms)
                .is_some_and(|back| within(back, first))
        })
}

/// What funded rules a goal out for the round: a first goal of another
/// template (the first chooses the template), a feature a goal or the post
/// already names (a second beacon covering one seam, or a second Generator on
/// one vent, would buy nothing the first did not, and a raid post covers the
/// posts' seam), or a stone when one is funded (a round walks toward one far
/// feature, and the next round's scoring says whether the same one is still
/// the one to reach).
fn goal_ruled_out(funded: &Funded<'_>, candidate: &Candidate) -> bool {
    let goals = &funded.goals;
    let other_template = goals
        .first()
        .is_some_and(|first| first.goal.template() != candidate.goal.template());
    let named_before = goals
        .iter()
        .chain(funded.post.map(Post::candidate))
        .any(|held| held.goal.feature() == candidate.goal.feature());
    let second_stone = matches!(candidate.goal, Goal::Stone { .. })
        && goals
            .iter()
            .any(|held| matches!(held.goal, Goal::Stone { .. }));
    other_template || named_before || second_stone
}

/// Fund a post when no post is funded yet and no goal names its seam, its
/// timeout and the first goal's (whose walk starts at the post's site) fit
/// the round, and the budget carries its time, its price and its scouts'
/// draw.
fn fund_post<'a>(
    situation: &Situation,
    tuning: &Tuning,
    declared: &[Declared],
    purse: &mut Purse,
    funded: &mut Funded<'a>,
    candidate: &'a Candidate,
) {
    let ground = Ground {
        segment_ms: situation.segment_ms,
        tuning,
        declared,
        defend: true,
    };
    if post_ruled_out(funded, candidate) || post_out_of_time(&ground, funded, candidate) {
        return;
    }
    let (post, draw) = match candidate.goal {
        Goal::Survey { .. } => (Post::Survey(candidate), tuning.survey_draw_kw),
        Goal::Guard { .. }
        | Goal::Mine { .. }
        | Goal::Generator { .. }
        | Goal::Tap { .. }
        | Goal::Raid { .. }
        | Goal::Stone { .. } => (Post::Guard(candidate), tuning.guard_draw_kw),
    };
    if purse.spend(candidate.time_ms, candidate.cost_dollars, draw) {
        funded.post = Some(post);
    }
}

/// Fund a goal when nothing funded rules it out ([`goal_ruled_out`]), its
/// timeout fits the round, and the budget carries its time and its price.
fn fund_goal(
    situation: &Situation,
    tuning: &Tuning,
    declared: &[Declared],
    purse: &mut Purse,
    funded: &mut Funded<'_>,
    candidate: &Candidate,
) {
    if goal_ruled_out(funded, candidate) {
        return;
    }
    let back = match funded.goals.last() {
        Some(before) => Some(before.walk_ms),
        None => lead_back(declared, candidate.goal.template(), walk_of(funded.post)),
    };
    if back
        .and_then(|back| timeout_within(back, candidate, tuning, situation))
        .is_none()
    {
        return;
    }
    if purse.spend(candidate.time_ms, candidate.cost_dollars, 0) {
        funded.goals.push(candidate.clone());
    }
}

/// A post's walk from the core, and none without a post.
const fn walk_of(post: Option<Post<'_>>) -> i64 {
    match post {
        Some(post) => post.candidate().walk_ms,
        None => 0,
    }
}

/// What the hold gives up for what stands in front of the template's steps:
/// the core's step, the walk to the core, the Spires' steps, the Sentry's and
/// the post's; `None` when the seat is shown a core but no candidate gave the walk to it.
fn held_back(
    tuning: &Tuning,
    core: Option<&str>,
    lead: Option<i64>,
    spires: &[Queued<'_>],
    sentry: Option<&Sentry>,
    post: Option<Post<'_>>,
) -> Option<i64> {
    let (Some(core), Some(lead)) = (core, lead) else {
        return core.is_none().then_some(0);
    };
    let spires_ms = spires
        .iter()
        .try_fold(0_i64, |all, queued| all.checked_add(queued.spire.time_ms))?;
    let post_ms = match post {
        Some(post) => post.candidate().time_ms,
        None => 0,
    };
    let sentry_ms = match sentry {
        Some(sentry) => sentry.time_ms,
        None => 0,
    };
    crate::price::step_ms(&deepen_core(core), tuning)?
        .checked_add(lead)?
        .checked_add(spires_ms)?
        .checked_add(sentry_ms)?
        .checked_add(post_ms)
}

/// Compose the round from every evaluated candidate and the Spires, or `None`
/// when nothing is funded (module docs, "One ranking").
pub(crate) fn compose(
    situation: &Situation,
    tuning: &Tuning,
    evaluated: &[Candidate],
    claims: &[Claim],
    additions: Additions<'_>,
    declared: &[Declared],
) -> Option<Composed> {
    let fill = fill_ms(situation)?;
    let core = situation.core().map(|core| core.id.clone());
    let Funded {
        post,
        spires,
        sentry,
        goals,
        goal_by,
        by,
    } = fund(
        situation, tuning, declared, evaluated, claims, additions, fill,
    )?;
    // The walk to the core: one estimate's first leg, the same for every
    // candidate, the largest taken so no reading of it is under-held.
    let lead = goals
        .iter()
        .chain(post.map(Post::candidate))
        .map(|candidate| candidate.lead_ms)
        .max();
    // The core's step goes in at route 0 as the patch's last operation, the
    // Sentry's just before it, the Spires' before that and the post's before
    // that, so every pointer above them is the template's; the removals are
    // applied to the patched text, where each step stands one further on for
    // each of them.
    let core_shift = usize::from(core.is_some())
        .checked_add(spires.len())?
        .checked_add(usize::from(sentry.is_some()))?;
    let post_step = match post {
        Some(post) => Some(post_step(situation, tuning, declared, post)?),
        None => None,
    };
    let (template, (goals, goal_by), (mut patch, mut removals, labels), front) =
        match (goals.first(), post) {
            (Some(first), _) => {
                let template = declared_template(declared, first.goal.template())?;
                let filled = Fill {
                    share_ms: fill,
                    held_back: held_back(tuning, core.as_deref(), lead, &spires, sentry, post)?,
                    shift: core_shift.checked_add(usize::from(post.is_some()))?,
                    lead_back: lead_back(declared, &template.template_id, walk_of(post))?,
                };
                let parts = place_patch(template, &goals, filled, tuning)?;
                (template, (goals, goal_by), parts, post_step)
            }
            // Alone, the guard fills the Defend template itself.
            (None, Some(Post::Guard(guard))) => {
                let template = declared_template(declared, DEFEND_THE_CORE)?;
                let goals = vec![guard.clone()];
                let filled = Fill {
                    share_ms: fill,
                    held_back: held_back(tuning, core.as_deref(), lead, &spires, sentry, None)?,
                    shift: core_shift,
                    lead_back: lead_back(declared, &template.template_id, 0)?,
                };
                let parts = place_patch(template, &goals, filled, tuning)?;
                // The guard is the post's claim's, filling the template alone.
                (
                    template,
                    (goals, by.post.into_iter().collect()),
                    parts,
                    None,
                )
            }
            (None, Some(Post::Survey(_)) | None) => {
                let survey = post_step
                    .as_ref()
                    .map(|(post, step)| (post.candidate(), step));
                return additions_alone(
                    situation,
                    tuning,
                    (&spires, sentry, survey),
                    by,
                    core.as_deref()?,
                    declared,
                );
            }
        };
    let template_id = goals.first()?.goal.template();
    let posted = front.as_ref().map(|(post, _)| *post);
    let why = round_why(situation, tuning, &goals, posted, &spires, sentry, fill)?;
    let mut authored = goals_authored(&goals, &labels, &goal_by, fill);
    authored.extend(
        front
            .as_ref()
            .zip(by.post)
            .and_then(|((post, step), claim)| post_authored(post, step, claim, tuning, fill)),
    );
    authored.extend(spires.iter().map(spire_authored));
    authored.extend(sentry_authored(sentry, by));
    patch.push(note_op(template, &with_seed(situation, &why)));
    front_steps(
        &mut patch,
        &mut removals,
        front,
        &spires,
        sentry,
        core.as_deref(),
        core_shift,
    );
    Some(Composed {
        template_id,
        patch,
        removals,
        why,
        // The core's dig depth goes in last, so it is route 0 and the
        // Sentry's step route 1 ([`front_steps`]).
        sentry_step: sentry.map(|_| String::from("/declarative/route/1")),
        authored,
        house: by.house.is_some(),
    })
}

/// Each goal's step that carries a label, as the claim that funded it wrote
/// it: `labels` and `goal_by` in the goals' order.
fn goals_authored(
    goals: &[Candidate],
    labels: &[Option<String>],
    goal_by: &[usize],
    fill: i64,
) -> Vec<Authored> {
    goals
        .iter()
        .zip(labels)
        .zip(goal_by)
        .filter_map(|((goal, label), claim)| {
            Some(Authored {
                label: label.clone()?,
                claim: *claim,
                kind: Some(crate::candidates::kind_of(&goal.goal)),
                line: why_for(goal, 1, fill),
            })
        })
        .collect()
}

/// A step's label, when it carries one: a step with none is no part of a
/// draft, which finds its parts by label ([`crate::draft`]).
pub(crate) fn label_of(step: &Json) -> Option<String> {
    match step.get("label") {
        Some(Json::String(label)) => Some(label.clone()),
        _ => None,
    }
}

/// The post's step, as the claim that funded it wrote it (`place_guard`,
/// `survey_post` or a raid's post); none for a step with no label, which no
/// post's step is.
fn post_authored(
    post: &Post<'_>,
    step: &Json,
    claim: usize,
    tuning: &Tuning,
    fill: i64,
) -> Option<Authored> {
    let candidate = post.candidate();
    let line = match post {
        Post::Guard(guard) => why_for(guard, 1, fill),
        Post::Survey(survey) => survey_why(survey, tuning, fill),
    };
    Some(Authored {
        label: label_of(step)?,
        claim,
        kind: Some(crate::candidates::kind_of(&candidate.goal)),
        line,
    })
}

/// A funded Spire's step, as its claim wrote it.
fn spire_authored(queued: &Queued<'_>) -> Authored {
    Authored {
        label: String::from(spire_label(queued.spire.kind)),
        claim: queued.claim,
        kind: None,
        line: spire_why(queued.spire, true),
    }
}

/// The Sentry's step, when a claim funded it and the step carries a label,
/// which the Sentry's own composition always writes.
fn sentry_authored(sentry: Option<&Sentry>, by: Bys) -> Option<Authored> {
    let sentry = sentry?;
    Some(Authored {
        label: label_of(&sentry.step)?,
        claim: by.sentry?,
        kind: None,
        line: sentry_why(sentry),
    })
}

/// The steps in front of the template's, put in at route 0 one after another
/// so each lands ahead of the last: the post's (with, for the guard, the
/// removal that takes it out, last of all: the repair of last resort removes
/// the goals inserted after the first before the guard), the Spires', the
/// last one's first so they stand in their claims' order, the Sentry's and
/// the core's.
fn front_steps(
    patch: &mut Vec<Json>,
    removals: &mut Vec<Vec<Json>>,
    front: Option<(Post<'_>, Json)>,
    spires: &[Queued<'_>],
    sentry: Option<&Sentry>,
    core: Option<&str>,
    core_shift: usize,
) {
    let mut front_step = |step: Json| patch.push(op("add", "/declarative/route/0", Some(step)));
    if let Some((post, step)) = front {
        front_step(step);
        if matches!(post, Post::Guard(_)) {
            removals.insert(
                0,
                vec![op(
                    "remove",
                    &format!("/declarative/route/{core_shift}"),
                    None,
                )],
            );
        }
    }
    for queued in spires.iter().rev() {
        front_step(spire_step(&queued.spire.core, queued.spire.kind));
    }
    if let Some(sentry) = sentry {
        front_step(sentry.step.clone());
    }
    if let Some(core) = core {
        front_step(deepen_core(core));
    }
}

/// The Survey post's step: the Defend the Core template's own place step
/// covering the post seam by name, its label, tags and initial settings made
/// a Survey post's -- the Survey mandate with one probe area, the half of the
/// ground away from the seat's core ([`far_half`]), and [`SURVEY_SCOUT_COUNT`]
/// scouts -- so its walk and `on_fail` are the library's; its timeout is its
/// own ([`post_step`]).
fn survey_copy(situation: &Situation, defend: &Declared, seam: &str) -> Option<Json> {
    let step = guard_copy(defend, seam)?;
    let step = with_member(&step, "label", string("survey_post"));
    let place = step.get("place_beacon")?;
    let place = with_member(place, "tags", Json::Array(vec![string("survey")]));
    let (min, max) = far_half(situation)?;
    let initial = object(vec![
        ("priority", string("NORMAL")),
        (
            "mandate",
            object(vec![(
                "survey",
                object(vec![
                    (
                        "probe_areas",
                        Json::Array(vec![object(vec![
                            ("min", voxel_json(min)),
                            ("max", voxel_json(max)),
                        ])]),
                    ),
                    ("scout_count", number(i64::from(SURVEY_SCOUT_COUNT))),
                ]),
            )]),
        ),
    ]);
    let place = with_member(&place, "initial", initial);
    Some(with_member(&step, "place_beacon", place))
}

/// The half of the ground away from the seat's own core, as `(min, max)`
/// voxels, all heights: the map is split at its middle across the axis on
/// which the core stands further from the middle (`x` on a tie), and the half
/// the core is not in is the box. Every other seat's core stands somewhere in
/// the ground, and the scouts scan unexplored cells nearest first, so a box
/// that starts across the middle reaches the enemy sooner than one that
/// starts at home (measured on the committed seeds: 3 of 12 posts find an
/// enemy beacon in their own Push, against 1 of 12 for the whole map).
/// `None` for a map size or a core position that does not fit the
/// arithmetic, which no map does.
fn far_half(situation: &Situation) -> Option<([i32; 3], [i32; 3])> {
    let [cx, cy, _] = situation.core()?.at;
    let [x, y, z] = situation.map_size;
    let max = [x.checked_sub(1)?, y.checked_sub(1)?, z.checked_sub(1)?];
    let [mx, my] = [max[0].checked_div(2)?, max[1].checked_div(2)?];
    let off = |at: i32, mid: i32| i64::from(at).checked_sub(i64::from(mid)).map(i64::abs);
    Some(if off(cx, mx)? >= off(cy, my)? {
        if cx <= mx {
            ([mx, 0, 0], max)
        } else {
            ([0, 0, 0], [mx, max[1], max[2]])
        }
    } else if cy <= my {
        ([0, my, 0], max)
    } else {
        ([0, 0, 0], [max[0], my, max[2]])
    })
}

/// Why the Survey post is placed: spec section 14's trigger, as Easy read it.
///
/// PLACEHOLDER: the wording is the operator's, in English, until the one string table exists — owner, S6
fn survey_why(survey: &Candidate, tuning: &Tuning, fill: i64) -> String {
    let seam = survey.goal.feature();
    format!(
        "A Survey beacon beside the core, covering the scrap seam {seam}, at {} as its site \
         reads now, whose {SURVEY_SCOUT_COUNT} scouts look over the far half of the map, because you hold \
         no sighting of an enemy beacon from the last {}: {} of route (Easy fills {} of the \
         segment).",
        place(survey.place),
        seconds(tuning.reach_memory_ms),
        seconds(survey.time_ms),
        seconds(fill)
    )
}

/// A round whose only additions are the Spires, the Sentry and the Survey
/// post, with no goal and no guard: the Safe Playbook template, its route
/// filled with the template's own walk to safety, the core's dig depth, the
/// Spires' steps, the Sentry's and the Survey post's, and its note Easy's.
/// The safe playbook itself never adds any of them (spec section 14: it
/// "leaves configurations untouched", never places, and a person's timeout
/// must not spend their $), so this is Easy's own plan on that template's
/// frame, submitted and reported as its own.
fn additions_alone(
    situation: &Situation,
    tuning: &Tuning,
    (spires, sentry, survey): (&[Queued<'_>], Option<&Sentry>, Option<(&Candidate, &Json)>),
    by: Bys,
    core: &str,
    declared: &[Declared],
) -> Option<Composed> {
    if spires.is_empty() && sentry.is_none() && survey.is_none() {
        return None;
    }
    let template = declared
        .iter()
        .find(|held| held.template_id == SAFE_PLAYBOOK)?;
    let pointer = template.pointer_ending("/declarative/route")?;
    let Json::Array(own) = template.own_value(pointer)? else {
        return None;
    };
    let fill = fill_ms(situation)?;
    let mut authored: Vec<Authored> = spires.iter().map(spire_authored).collect();
    authored.extend(sentry_authored(sentry, by));
    if let (Some((survey, step)), Some(claim)) = (survey, by.post) {
        authored.extend(post_authored(
            &Post::Survey(survey),
            step,
            claim,
            tuning,
            fill,
        ));
    }
    let mut route = vec![own.first()?.clone(), deepen_core(core)];
    let mut sentry_step = None;
    let mut why: Vec<String> = Vec::new();
    for Queued { spire, .. } in spires {
        why.push(spire_why(spire, why.is_empty()));
        route.push(spire_step(&spire.core, spire.kind));
    }
    if let Some(sentry) = sentry {
        sentry_step = Some(format!("/declarative/route/{}", route.len()));
        route.push(sentry.step.clone());
        why.push(sentry_why(sentry));
    }
    if let Some((survey, step)) = survey {
        route.push(step.clone());
        why.push(survey_why(survey, tuning, fill));
    }
    let why = why.join(" ");
    Some(Composed {
        template_id: SAFE_PLAYBOOK,
        patch: vec![
            op("replace", pointer, Some(Json::Array(route))),
            note_op(template, &with_seed(situation, &why)),
        ],
        removals: Vec::new(),
        why,
        sentry_step,
        authored,
        house: by.house.is_some(),
    })
}

/// The one budget a round is funded from, as it stands.
struct Purse {
    share: i64,
    treasury: i64,
    headroom: i64,
}

impl Purse {
    /// Spend `time`, `dollars` and `kw` when all three fit, and say whether
    /// they did; a figure that does not fit is not spent. A figure spends
    /// nothing at zero, so it is not held to what it leaves: a goal that
    /// fields no draw is funded on a grid already short, as the verifier's
    /// E0601 is raised only on draw a route adds.
    fn spend(&mut self, time: i64, dollars: i64, kw: i64) -> bool {
        let fits = |left: i64, spent: i64| spent <= 0 || left >= 0;
        match (
            self.share.checked_sub(time),
            self.treasury.checked_sub(dollars),
            self.headroom.checked_sub(kw),
        ) {
            (Some(share), Some(treasury), Some(headroom))
                if fits(share, time) && fits(treasury, dollars) && fits(headroom, kw) =>
            {
                *self = Purse {
                    share,
                    treasury,
                    headroom,
                };
                true
            }
            _ => false,
        }
    }

    /// Whether `time`, `dollars` or `kw` is past what is left, so
    /// [`Purse::spend`] refuses it now and, the purse only shrinking, ever
    /// after (decisions-log item 252). A figure of zero or less is never
    /// short, as `spend` holds it to nothing.
    const fn short(&self, time: i64, dollars: i64, kw: i64) -> bool {
        (time > 0 && time > self.share)
            || (dollars > 0 && dollars > self.treasury)
            || (kw > 0 && kw > self.headroom)
    }
}

/// The post's step, with its own timeout ([`timeout_ms`]): the guard's or
/// the Survey post's copy of the Defend the Core template's place step, first
/// after the core's steps. `None` when the copy does not build or its timeout
/// does not fit.
fn post_step<'a>(
    situation: &Situation,
    tuning: &Tuning,
    declared: &[Declared],
    post: Post<'a>,
) -> Option<(Post<'a>, Json)> {
    let defend = declared_template(declared, DEFEND_THE_CORE)?;
    let candidate = post.candidate();
    let seam = candidate.goal.feature();
    let step = match post {
        Post::Guard(_) => guard_copy(defend, seam)?,
        Post::Survey(_) => survey_copy(situation, defend, seam)?,
    };
    Some((post, timed(&step, timeout_ms(0, candidate, tuning)?)))
}

/// A step with its `timeout_ms` set.
fn timed(step: &Json, timeout_ms: i64) -> Json {
    with_member(step, "timeout_ms", number(timeout_ms))
}

/// The step a goal is composed as, for pricing it ([`crate::price`]): the
/// declared template's place step naming the goal's feature (a Mine beacon,
/// a Generator's Build beacon, the guard post), the Raid template's with its
/// target, its staging at `place` and no retarget, the Survey post's copy,
/// a tap's `interface` step, or a stone's `toward` placement (a step of Hold
/// & Build's, so only while that template is declared). The timeout each
/// carries when composed is no price ([`timeout_ms`]). `None` when the
/// template it comes from is not declared.
pub(crate) fn step_for(
    goal: &Goal,
    place: [i32; 3],
    situation: &Situation,
    declared: &[Declared],
) -> Option<Json> {
    let template = |id: &str| declared.iter().find(|held| held.template_id == id);
    let place_step = |id: &str| -> Option<(Json, String, String)> {
        let template = template(id)?;
        let covering = template.pointer_ending("/place_beacon/at/covering")?;
        let prefix = format!("/declarative/route/{}", route_index(covering)?);
        let step = pointer_get(&template.body, &prefix)?.clone();
        let below = covering.strip_prefix(&prefix)?.to_owned();
        Some((step, below, prefix))
    };
    match goal {
        Goal::Tap { beacon, vent, .. } => Some(tap_step("add_generator", beacon, vent)),
        // Priced as composed, less the timeout, which is no price.
        Goal::Stone { feature, .. } => {
            place_step(crate::easy::HOLD_AND_BUILD)?;
            Some(stone_step("stone", feature, None))
        }
        Goal::Survey { seam } => survey_copy(situation, template(DEFEND_THE_CORE)?, seam),
        Goal::Guard { seam } => guard_copy(template(DEFEND_THE_CORE)?, seam),
        Goal::Mine { seam: name, .. } | Goal::Generator { vent: name, .. } => {
            let (step, below, _) = place_step(goal.template())?;
            with_pointer(&step, &below, named(name))
        }
        Goal::Raid { seam, target } => {
            let raid = template(crate::easy::RAID_AN_ENEMY_BEACON)?;
            let (mut step, below, prefix) = place_step(crate::easy::RAID_AN_ENEMY_BEACON)?;
            let target_at = raid.pointer_ending("/attack/target")?;
            let staging_at = raid.pointer_ending("/attack/staging")?;
            let retarget_at = format!("{}/retarget", target_at.strip_suffix("/target")?);
            step = with_pointer(&step, &below, named(seam))?;
            for (pointer, value) in [
                (target_at, target.json()),
                (staging_at, voxel_json(place)),
                (retarget_at.as_str(), string("NONE")),
            ] {
                step = with_pointer(&step, pointer.strip_prefix(&prefix)?, value)?;
            }
            Some(step)
        }
    }
}

/// Why the round is composed as it is: its first goal, counting the rest; the
/// guard post beside them and its reason; the Spires; the Sentry; the Survey
/// post. `None` with no goal.
fn round_why(
    situation: &Situation,
    tuning: &Tuning,
    goals: &[Candidate],
    post: Option<Post<'_>>,
    spires: &[Queued<'_>],
    sentry: Option<&Sentry>,
    fill: i64,
) -> Option<String> {
    let first = goals.first()?;
    let mut why = why_for(first, goals.len(), fill);
    let guard = match post {
        Some(Post::Guard(guard)) => Some(guard),
        Some(Post::Survey(_)) | None => None,
    };
    if let Some(guard) = guard {
        why = format!("{why} {}", why_for(guard, 1, fill));
    }
    if guard.is_some() || first.goal.template() == DEFEND_THE_CORE {
        why = format!("{why} {}", guard_reason(situation, tuning));
    }
    for queued in spires {
        why = format!("{why} {}", spire_why(queued.spire, false));
    }
    if let Some(sentry) = sentry {
        why = format!("{why} {}", sentry_why(sentry));
    }
    if let Some(Post::Survey(survey)) = post {
        why = format!("{why} {}", survey_why(survey, tuning, fill));
    }
    Some(why)
}

/// The operation that writes the round's note: a `replace` where the template
/// has one, an `add` where it has none.
fn note_op(template: &Declared, note: &str) -> Json {
    let kind = if pointer_get(&template.body, "/meta/note").is_some() {
        "replace"
    } else {
        "add"
    };
    op(kind, "/meta/note", Some(string(note)))
}

/// `{"feature_id": "<name>"}`: a feature reference by name.
fn named(feature: &str) -> Json {
    object(vec![("feature_id", string(feature))])
}

/// A copy of the template's place step naming `feature`, its label given the
/// goal's number: `place_mine` becomes `place_mine_2`.
fn place_copy(step: &Json, below: &str, feature: &str, n: usize) -> Option<Json> {
    let label = crate::wire::text_of(step, "label").ok()?;
    let out = with_member(step, "label", string(&format!("{label}_{n}")));
    with_pointer(&out, below, named(feature))
}

/// The Defend the Core template's place step, naming the guard's seam, as
/// the template writes it: what a route of another template gains for the
/// guard post.
fn guard_copy(defend: &Declared, seam: &str) -> Option<Json> {
    let covering = defend.pointer_ending("/place_beacon/at/covering")?;
    let index = route_index(covering)?;
    let prefix = format!("/declarative/route/{index}");
    let step = pointer_get(&defend.body, &prefix)?;
    with_pointer(step, covering.strip_prefix(&prefix)?, named(seam))
}

/// The goals into the template: the first replaces the declared place
/// step's description with its name (a tap replaces the whole step with its
/// own `interface` step), and each further goal is one more step inserted
/// after it. Hold & Build's declared hold -- the step after the place --
/// fills what is left of the share once the core's step is paid for, or is
/// taken out when nothing is left, and either is done before any step is
/// inserted ahead of it, since a JSON Patch applies its operations in order.
/// Each removal names its step `shift`
/// places further on than the template does: where it stands once the
/// core's step is in front of it. Every placement gets its own timeout
/// ([`timeout_ms`]), the first from `lead_back`, each further one from the
/// walk of the goal before it.
fn place_patch(
    template: &Declared,
    goals: &[Candidate],
    filled: Fill,
    tuning: &Tuning,
) -> Option<Placed> {
    let Fill {
        share_ms: fill,
        held_back,
        shift,
        lead_back,
    } = filled;
    let covering = template
        .pointer_ending("/place_beacon/at/covering")?
        .to_owned();
    let place_index = route_index(&covering)?;
    let place_prefix = format!("/declarative/route/{place_index}");
    let place_step = pointer_get(&template.body, &place_prefix)?.clone();
    let place_label = label_of(&place_step);
    let below = covering.strip_prefix(&place_prefix)?.to_owned();
    // Each goal's step's label, in the goals' order ([`Composed::authored`]).
    let mut labels: Vec<Option<String>> = Vec::new();
    // A raid's two more settings, which only the Raid template declares.
    let raid_target = template.pointer_ending("/attack/target").map(str::to_owned);
    let raid_staging = template
        .pointer_ending("/attack/staging")
        .map(str::to_owned);
    let mut patch: Vec<Json> = held(template, goals, (fill, held_back), place_index)?;
    let mut removals: Vec<Vec<Json>> = Vec::new();
    let timeout_at = format!("{place_prefix}/timeout_ms");
    let mut back = lead_back;
    for (k, goal) in goals.iter().enumerate() {
        let n = k.checked_add(1)?;
        let timeout = timeout_ms(back, goal, tuning)?;
        back = goal.walk_ms;
        let step = match &goal.goal {
            Goal::Mine { seam: name, .. }
            | Goal::Generator { vent: name, .. }
            | Goal::Guard { seam: name } => {
                if k == 0 {
                    patch.push(op("replace", &covering, Some(named(name))));
                    patch.push(op("add", &timeout_at, Some(number(timeout))));
                    labels.push(place_label.clone());
                    continue;
                }
                timed(&place_copy(&place_step, &below, name, n)?, timeout)
            }
            // A Survey post is funded as the round's post, in front of the
            // template's steps by its own step (`survey_copy`), so no template
            // is filled with one: a goal list holding one is not composed.
            Goal::Survey { .. } => return None,
            Goal::Raid { seam, target } => {
                // The post's seam, its target, and its staging at the site
                // the estimate answered, so the raiders gather at home.
                // Easy's targets are fixed (spec section 14's Easy column:
                // "Fixed only", retargeting a rule of Normal's), so it seals
                // `NONE` where the template says `NEAREST_KNOWN`.
                let retarget = format!(
                    "{}/retarget",
                    raid_target.as_deref()?.strip_suffix("/target")?
                );
                let settings = [
                    (covering.as_str(), named(seam)),
                    (raid_target.as_deref()?, target.json()),
                    (raid_staging.as_deref()?, voxel_json(goal.place)),
                    (retarget.as_str(), string("NONE")),
                ];
                if k == 0 {
                    for (pointer, value) in settings {
                        patch.push(op("replace", pointer, Some(value)));
                    }
                    patch.push(op("add", &timeout_at, Some(number(timeout))));
                    labels.push(place_label.clone());
                    continue;
                }
                let mut step = place_copy(&place_step, &below, seam, n)?;
                for (pointer, value) in settings.into_iter().skip(1) {
                    step = with_pointer(&step, pointer.strip_prefix(&place_prefix)?, value)?;
                }
                timed(&step, timeout)
            }
            Goal::Stone { feature, .. } | Goal::Tap { vent: feature, .. } => {
                let step = match &goal.goal {
                    // An `interface` step, with no timeout (module docs).
                    Goal::Tap { beacon, .. } => {
                        tap_step(&numbered("add_generator", k, n), beacon, feature)
                    }
                    _ => stone_step(&numbered("stone", k, n), feature, Some(timeout)),
                };
                if k == 0 {
                    labels.push(label_of(&step));
                    patch.push(op("replace", &place_prefix, Some(step)));
                    continue;
                }
                step
            }
        };
        labels.push(label_of(&step));
        let index = place_index.checked_add(k)?;
        patch.push(op(
            "add",
            &format!("/declarative/route/{index}"),
            Some(step),
        ));
        let shifted = format!("/declarative/route/{}", index.checked_add(shift)?);
        removals.push(vec![op("remove", &shifted, None)]);
    }
    Some((patch, removals, labels))
}

/// What [`place_patch`] writes: the patch, the removals, and each goal's
/// step's label in the goals' order ([`Composed::authored`]), none for a
/// step that carries none.
type Placed = (Vec<Json>, Vec<Vec<Json>>, Vec<Option<String>>);

/// The operations Hold & Build's declared hold takes, when the template has
/// one: filled with what is left of the share once the goals' time and what
/// the steps in front of the template's hold back are paid, or taken out
/// when nothing is left, so the hold never keeps the template's own length
/// past the share. `None` when the sums do not fit, or the hold to take out
/// stands at or before the place step.
fn held(
    template: &Declared,
    goals: &[Candidate],
    (share, held_back): (i64, i64),
    place_index: usize,
) -> Option<Vec<Json>> {
    let Some(hold) = template.pointer_ending("/hold/ms") else {
        return Some(Vec::new());
    };
    let used = goals
        .iter()
        .try_fold(0_i64, |used, goal| used.checked_add(goal.time_ms))?;
    let left = share.checked_sub(used)?.checked_sub(held_back)?;
    if left > 0 {
        return Some(vec![op("replace", hold, Some(number(left)))]);
    }
    let step = hold.strip_suffix("/hold/ms")?;
    if route_index(step)? <= place_index {
        return None;
    }
    Some(vec![op("remove", step, None)])
}

/// What [`place_patch`] fills the template's route with besides the goals.
#[derive(Clone, Copy)]
struct Fill {
    /// The share of the segment the route may fill.
    share_ms: i64,
    /// What the hold gives up for the steps in front of the template's.
    held_back: i64,
    /// How many steps stand in front of the template's.
    shift: usize,
    /// The walk back the first goal starts with ([`lead_back`]).
    lead_back: i64,
}

/// A whole step's label: the first goal's as given, each further one
/// numbered, `stone` then `stone_2`.
fn numbered(label: &str, k: usize, n: usize) -> String {
    if k == 0 {
        label.to_owned()
    } else {
        format!("{label}_{n}")
    }
}

/// A stepping-stone step: a beacon placed `toward` a named feature, which
/// the sim stands where the seat's spheres reach furthest toward it, with the
/// timeout derived from its own price ([`timeout_ms`]; none when it is only
/// priced) and skipped rather than retried if it finds no site
/// (`scenarios/s3/toward-stepping-stone.playbook.jsonc`'s shape).
pub(crate) fn stone_step(label: &str, feature: &str, timeout_ms: Option<i64>) -> Json {
    let mut members = vec![
        ("label", string(label)),
        (
            "place_beacon",
            object(vec![(
                "at",
                object(vec![("toward", object(vec![("feature", named(feature))]))]),
            )]),
        ),
    ];
    if let Some(timeout_ms) = timeout_ms {
        members.push(("timeout_ms", number(timeout_ms)));
    }
    members.push(("on_fail", object(vec![("action", string("SKIP"))])));
    object(members)
}

/// The hold a Hold & Build suggestion fills the share with, if any is left
/// once the goal and the core's depth are paid for.
pub(crate) fn hold_left(candidate: &Candidate, fill: i64, held_back: i64) -> Option<i64> {
    fill.checked_sub(candidate.time_ms)?
        .checked_sub(held_back)
        .filter(|left| *left > 0)
}

/// Whole seconds, rounded up, for a sentence: "42 s". A duration here is
/// never negative; one that were is written as it is, in milliseconds,
/// rather than read as none.
pub(crate) fn seconds(ms: i64) -> String {
    u64::try_from(ms).map_or_else(
        |_| format!("{ms} ms"),
        |ms| format!("{} s", ms.div_ceil(1_000)),
    )
}

/// "(x, y, z)".
fn place(at: [i32; 3]) -> String {
    let [x, y, z] = at;
    format!("({x}, {y}, {z})")
}

/// Why a newcomer starts with Hold & Build: the guided first pick's reason
/// (spec section 13; S3's plan, decision 5 and E25), shown beside the template
/// in a Probation match's first Lull. One sentence for a person new to the
/// game, with no seed line and no scoring: a suggestion's `why` is the
/// operator's bookkeeping, and this is not.
///
/// PLACEHOLDER: the wording is the operator's, in English, until the one string table exists — owner, S6
pub const START_HERE_WHY: &str = "Start here: this places a beacon by the nearest heat vent \
     you do not cover and builds a Generator on it, which raises your power, and power is what \
     every later structure draws.";

/// The seed line: read, recorded, and unused at Easy (decision C15).
///
/// From S3 a seat's token is not told the match seed (decisions-log item 127
/// (13); S3's plan, E18), and the operator's in-process seats hold seat tokens
/// like any other (AGENTS.md section 3 rule 3), so `get_map_summary` answers
/// none and the line says so rather than naming an empty seed.
///
/// PLACEHOLDER: whether and how Easy uses its (match, seat, round) seed, "top-k" read as best-of-k with no draw — owner, S5
pub(crate) fn seed_note(situation: &Situation) -> String {
    if situation.match_seed.is_empty() {
        format!(
            "Easy, seat {}, round {}, told no seed (Easy draws nothing at random).",
            situation.seat, situation.round
        )
    } else {
        format!(
            "Easy, seat {}, round {}, seed {} (recorded; Easy draws nothing at random).",
            situation.seat, situation.round, situation.match_seed
        )
    }
}

/// A "why" with the seed line in front of it: every "why" Easy gives, for a
/// plan it seals and for each suggestion, records the seed (decision C15).
pub(crate) fn with_seed(situation: &Situation, why: &str) -> String {
    format!("{} {why}", seed_note(situation))
}

/// One sentence for why a goal was chosen.
///
/// PLACEHOLDER: the wording is the operator's, in English, until the one string table exists — owner, S6
pub(crate) fn why_for(candidate: &Candidate, goals: usize, fill: i64) -> String {
    // One goal says nothing more; each further one is counted.
    let more = match goals.checked_sub(1) {
        Some(others) if others > 0 => format!(" and {others} more like it"),
        Some(_) | None => String::new(),
    };
    let tail = format!(
        ": {} points for {} of route (Easy fills {} of the segment).",
        candidate.utility,
        seconds(candidate.time_ms),
        seconds(fill)
    );
    match &candidate.goal {
        Goal::Mine { seam, grade } => format!(
            "A Mine beacon covering the {} scrap seam {seam}, at {} as its site reads \
             now{more}{tail}",
            grade.name(),
            place(candidate.place),
        ),
        Goal::Generator { vent, grade } => format!(
            "A Build beacon covering the {} heat vent {vent}, at {} as its site reads now, with \
             a Generator on the vent as its first Build target{more}{tail}",
            grade.name(),
            place(candidate.place),
        ),
        Goal::Tap {
            beacon,
            vent,
            grade,
        } => format!(
            "A Generator on the {} heat vent {vent}, added on site to the Build list of {beacon}, \
             whose sphere holds it{more}{tail}",
            grade.name(),
        ),
        Goal::Guard { seam } => format!(
            "A Defend beacon beside the core, covering the scrap seam {seam}, at {} as its site \
             reads now, guarding the core and your commander{more}{tail}",
            place(candidate.place),
        ),
        Goal::Raid { seam, target } => format!(
            "An Attack beacon beside the core, covering the scrap seam {seam}, at {} as its site \
             reads now, whose raiders gather there and raid {}{more}{tail}",
            place(candidate.place),
            raid_words(target),
        ),
        Goal::Survey { seam } => format!(
            "A Survey beacon beside the core, covering the scrap seam {seam}, at {} as its site \
             reads now, whose scouts look over the far half of the map{more}{tail}",
            place(candidate.place),
        ),
        Goal::Stone {
            feature,
            kind,
            grade,
        } => format!(
            "A stepping-stone beacon toward the {} {} {feature}, which no site your spheres allow \
             covers yet, at {} as its site reads now, so a later round can place a beacon \
             covering it{more}{tail}",
            grade.name(),
            kind.name(),
            place(candidate.place),
        ),
    }
}

/// Why a guard post is worth placing: decision 12's threat, as the operator
/// read it.
///
/// PLACEHOLDER: the wording is the operator's, in English, until the one string table exists — owner, S6
pub(crate) fn guard_reason(situation: &Situation, tuning: &Tuning) -> String {
    match core_threat(situation, tuning).filter(|threat| *threat > 0) {
        Some(threat) => format!(
            "It guards because the enemies in sight inside your core's sphere deal {} HP a \
             second.",
            threat.div_ceil(1_000)
        ),
        None => String::from("No threat is in sight inside your core's sphere."),
    }
}

/// A raid's target, in words.
///
/// PLACEHOLDER: the wording is the operator's, in English, until the one string table exists — owner, S6
pub(crate) fn raid_words(target: &RaidTarget) -> String {
    match target {
        RaidTarget::Beacon { id, at } => {
            format!("the enemy beacon {id}, last seen at {}", place(*at))
        }
        RaidTarget::Commander { seat, at } => {
            format!("the commander of seat {seat}, in sight at {}", place(*at))
        }
        RaidTarget::LastSeen { id, at } => {
            format!(
                "the place your scouts last saw the enemy beacon {id}, at {}",
                place(*at)
            )
        }
    }
}

/// Why Raid an Enemy Beacon has no suggestion this round.
pub(crate) fn why_no_raid() -> String {
    String::from(
        "No raid was weighed this round: it needs your core and your commander in view, a live \
         scrap seam inside your core's sphere for the post, the treasury for the post and its \
         raiders, and an enemy beacon you saw within the reach window or an enemy commander in \
         sight that a route reaches, so this template's own values stand.",
    )
}

/// Why a template has no suggestion this round.
pub(crate) fn why_none(kind: Kind) -> String {
    format!(
        "No {} you do not cover yet is within reach and worth a beacon this round, so this \
         template's own values stand.",
        kind.name()
    )
}

/// Why Defend the Core has no suggestion this round.
pub(crate) fn why_no_guard() -> String {
    String::from(
        "No guard post was weighed this round: it needs your core and your commander in view, a \
         live scrap seam inside your core's sphere, no Defend beacon of yours beside the core \
         already, and the treasury for the post and its picket, so this template's own values \
         stand.",
    )
}

/// Why Hold & Build has no suggestion this round, said about the vent its
/// own description would read.
pub(crate) fn why_no_vent(no_vent: &NoVent) -> String {
    let why = match no_vent {
        NoVent::NoCommander => {
            String::from("Your commander is not in view, so no heat vent was weighed")
        }
        NoVent::NoneReachable => String::from("No live heat vent is within reach"),
        NoVent::AllCovered => {
            String::from("Every heat vent within reach is inside a sphere of yours already")
        }
        NoVent::Poor {
            vent,
            price,
            treasury,
        } => format!(
            "A Build beacon, its drone and a Generator on the heat vent {vent} cost $ {price}, \
             and the treasury holds $ {treasury}"
        ),
        NoVent::Dropped(vent) => format!(
            "The heat vent {vent} is within reach, but no route covering it was weighed this \
             round as reachable and worth something"
        ),
    };
    format!("{why}, so this template's own values stand.")
}

#[cfg(test)]
mod tests {
    use super::{Funded, Ground, Post, Purse, refused_for_good};
    use crate::candidates::{Candidate, Goal, Rate};
    use crate::situation::Kind;
    use crate::tuning::{Richness, Tuning};

    fn tuning() -> Tuning {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rules/rules.v1.json");
        let text = std::fs::read_to_string(path).expect("the committed rules text");
        Tuning::read(&text).expect("the committed rules text reads")
    }

    fn candidate(id: usize, goal: Goal, time_ms: i64, cost_dollars: i64) -> Candidate {
        Candidate {
            id,
            goal,
            place: [0, 0, 0],
            time_ms,
            lead_ms: 0,
            walk_ms: 0,
            on_site_ms: 0,
            cost_dollars,
            utility: 10,
            rate: Rate::new(10, 1_000).expect("a positive time"),
        }
    }

    fn generator(vent: &str) -> Goal {
        Goal::Generator {
            vent: vent.to_owned(),
            grade: Richness::Lean,
        }
    }

    fn stone(feature: &str) -> Goal {
        Goal::Stone {
            feature: feature.to_owned(),
            kind: Kind::Seam,
            grade: Richness::Rich,
        }
    }

    fn guard(seam: &str) -> Goal {
        Goal::Guard {
            seam: seam.to_owned(),
        }
    }

    /// `refused_for_good` in a 60 s segment, with no template declared but
    /// Defend the Core when `defend` says so.
    fn refused(
        tuning: &Tuning,
        candidate: &Candidate,
        funded: &Funded<'_>,
        purse: &Purse,
        defend: bool,
    ) -> bool {
        let ground = Ground {
            segment_ms: 60_000,
            tuning,
            declared: &[],
            defend,
        };
        refused_for_good(candidate, funded, purse, &ground)
    }

    fn nothing<'a>() -> Funded<'a> {
        Funded {
            post: None,
            spires: Vec::new(),
            sentry: None,
            goals: Vec::new(),
            goal_by: Vec::new(),
            by: super::Bys::default(),
        }
    }

    fn purse(tuning: &Tuning) -> Purse {
        Purse {
            share: 40_000,
            treasury: 500,
            headroom: tuning.guard_draw_kw,
        }
    }

    /// Decisions-log item 252: what the walk refuses for good, whatever it
    /// funds next, and what it may still fund.
    #[test]
    fn what_the_walk_refuses_for_good() {
        let tuning = tuning();
        assert!(tuning.guard_draw_kw > 0, "a guard post draws");
        let nothing = nothing();
        let purse = purse(&tuning);
        let refused = |candidate: &Candidate, funded: &Funded<'_>, purse: &Purse, defend: bool| {
            refused(&tuning, candidate, funded, purse, defend)
        };
        // The purse: time past the share, a price past the treasury, and a
        // post's draw past the headroom; a figure at what is left fits.
        let fits = candidate(0, generator("vent_1_1"), 40_000, 500);
        assert!(!refused(&fits, &nothing, &purse, true));
        assert!(refused(
            &candidate(1, generator("vent_2_1"), 40_001, 0),
            &nothing,
            &purse,
            true
        ));
        assert!(refused(
            &candidate(2, generator("vent_3_1"), 1_000, 501),
            &nothing,
            &purse,
            true
        ));
        let post = candidate(3, guard("seam_9_9"), 1_000, 0);
        assert!(!refused(&post, &nothing, &purse, true));
        let short = Purse {
            headroom: tuning.guard_draw_kw - 1,
            ..purse
        };
        assert!(refused(&post, &nothing, &short, true));
        // With no Defend the Core template declared, no post is ever funded.
        assert!(refused(&post, &nothing, &purse, false));
        // A figure at or below zero is never short, whatever is left.
        let spent = Purse {
            share: 0,
            treasury: 0,
            headroom: -1,
        };
        assert!(!spent.short(0, 0, 0));
        assert!(!spent.short(-1, -1, -1));
        assert!(spent.short(1, 0, 0) && spent.short(0, 1, 0) && spent.short(0, 0, 1));
        // A post whose own timeout is past the segment: its walk alone is.
        let far_post = Candidate {
            walk_ms: 60_001,
            ..candidate(12, guard("seam_12_12"), 1_000, 0)
        };
        assert!(refused(&far_post, &nothing, &purse, true));
        // A post whose seam a funded goal names.
        let mine_on_it = Goal::Mine {
            seam: "seam_13_13".to_owned(),
            grade: Richness::Rich,
        };
        let named = Funded {
            post: None,
            spires: Vec::new(),
            sentry: None,
            goals: vec![candidate(13, mine_on_it, 1_000, 0)],
            goal_by: Vec::new(),
            by: super::Bys::default(),
        };
        assert!(refused(
            &candidate(14, guard("seam_13_13"), 1_000, 0),
            &named,
            &purse,
            true
        ));
    }

    /// Decisions-log item 252: what a funded post and funded goals rule out
    /// for good, each reason alone, and what they leave fundable.
    #[test]
    fn what_funding_rules_out_for_good() {
        let tuning = tuning();
        let purse = purse(&tuning);
        let refused = |candidate: &Candidate, funded: &Funded<'_>, purse: &Purse, defend: bool| {
            refused(&tuning, candidate, funded, purse, defend)
        };
        let post = candidate(3, guard("seam_9_9"), 1_000, 0);
        // What is funded: a guard post, a Generator and a stone, all of Hold
        // & Build's template but the post.
        let first = candidate(4, generator("vent_4_4"), 1_000, 0);
        let far = candidate(5, stone("seam_5_5"), 1_000, 0);
        let funded = Funded {
            post: Some(Post::Guard(&post)),
            spires: Vec::new(),
            sentry: None,
            goals: vec![first, far],
            goal_by: Vec::new(),
            by: super::Bys::default(),
        };
        // A second post, a goal of another template, a feature named
        // already (a funded vent; the post's seam, for a goal of the same
        // template, alone) and a second stone, alone.
        assert!(refused(
            &candidate(6, guard("seam_6_6"), 1_000, 0),
            &funded,
            &purse,
            true
        ));
        let mine = Goal::Mine {
            seam: "seam_7_7".to_owned(),
            grade: Richness::Rich,
        };
        assert!(refused(
            &candidate(7, mine, 1_000, 0),
            &funded,
            &purse,
            true
        ));
        assert!(refused(
            &candidate(8, generator("vent_4_4"), 1_000, 0),
            &funded,
            &purse,
            true
        ));
        let tap_on_seam = Goal::Generator {
            vent: "seam_9_9".to_owned(),
            grade: Richness::Lean,
        };
        assert!(refused(
            &candidate(9, tap_on_seam, 1_000, 0),
            &funded,
            &purse,
            true
        ));
        assert!(refused(
            &candidate(10, stone("seam_10_10"), 1_000, 0),
            &funded,
            &purse,
            true
        ));
        // A Generator on another vent may still be funded.
        assert!(!refused(
            &candidate(11, generator("vent_11_11"), 1_000, 0),
            &funded,
            &purse,
            true
        ));
    }
}
