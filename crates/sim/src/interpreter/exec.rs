// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! One decision, for one seat: the writing half of the interpreter.
//!
//! [`decide`] is what [`crate::world::Phase::Decision`] runs, once per seat,
//! once per `match.decision_tick_ms` of game time. The order below is the order
//! the rules bind, and each step is where it is because of the one before it:
//!
//! 1. **The damage marker.** The commander's hit points are compared against
//!    the marker from the last decision. A drop sets `last_damage` — which is
//!    what `cmdr_took_damage_within` reads — and **re-arms the reflex**, which
//!    is what "it re-fires only after new damage" means in code (item 24).
//! 2. **A dead commander drives nothing.** Death interrupts any visit in
//!    progress (spec section 4): the step fails as `commander_dead` and is
//!    cleared, by [`abort_for_death`], which the match phase calls on the
//!    tick of the death whatever tick that is, a decision tick or not.
//!    Nobody comes back: the same match phase defeats the seat (the defeat
//!    rule, decisions-log item 229, point 68), and a defeated seat makes no
//!    further decision.
//! 3. **The reflex**, the only interrupt. At commander HP ≤
//!    [`REFLEX_HP_PERCENT`] it aborts any visit, walks the commander to the
//!    safest own beacon, and nothing else runs until it arrives; then the route
//!    continues from the step it was on — which *restarts* that step, so a
//!    resumed visit is a new visit and pays the handshake again.
//! 4. **Handlers**, but only while no body is running *and* the current step is
//!    not inside a visit or a deploy. The second half is spec section 5's own
//!    sentence: a visit stops only when the commander dies, the reflex fires,
//!    the beacon is destroyed, or the commander leaves range — a rule firing is
//!    not on that list. Those are the only two conditions: a seat that has
//!    reached its guaranteed tail still evaluates its handlers, because spec
//!    section 10 lists rules and the tail as two separate things a playbook
//!    has and says nothing about one ending the other.
//! 5. **The step**: the running rule body's, or the route's, or — once the
//!    route has ended — the fallback posture's.

use crate::events::{Emission, EventKind};
use crate::interpreter::cond::{self, View, resolve_beacon};
use crate::interpreter::state::{
    Binding, NO_INDEX, NO_TICK, PlanState, StepFailed, StepFailure, VisitState, deadline_of,
};
use crate::interpreter::{
    Action, Anchor, BeaconSpec, Cond, FailAction, FeatureSpec, InterfaceTimes, Place, Plan,
    PlanStep, Posture, REFLEX_HP_PERCENT, Removal, Resume, Row, ticks_of,
};
use crate::knowledge::{AssetId, Position};
use crate::math::fixed::Fx;
use crate::math::quantity::Tick;
use crate::pathing::Scratch;
use crate::pathing::route::{Surcharge, Zone};
use crate::programs::within;
use crate::tables::{AreaKind, BeaconId, SeatId, TargetKind};
use crate::targeting::{DESCRIPTION_VOXEL, Ground, NO_FEATURE};
use crate::world::{BuildEntry, World};

/// What one pass over the step in progress concluded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Outcome {
    /// Still going; the next decision looks again.
    Running,
    /// Done: move on.
    Complete,
    /// Skipped by its own `skip_if` guard.
    Skipped,
    /// Failed; `on_fail` decides what happens next.
    Failed(StepFailure),
}

/// Run one decision for one seat.
pub(crate) fn decide(
    world: &mut World,
    seat_index: usize,
    plan: &Plan,
    state: &mut PlanState,
    units: &dyn crate::seams::Meter,
) {
    let Some(raw) = world.seats().seats().get(seat_index).copied() else {
        return;
    };
    if !world.seats().is_alive(seat_index) {
        return;
    }
    let seat = SeatId::new(raw);
    let tick = world.tick();

    let hp = view(world, seat, seat_index, state, units).commander_hp();
    if hp < state.last_hp {
        state.last_damage = tick.raw();
        state.reflex_armed = true;
    }
    state.last_hp = hp;

    if hp <= 0 {
        // A commander killed earlier in this tick: this tick's match phase
        // fails its step and defeats its seat ([`abort_for_death`]), so that
        // a death says the same thing on a decision tick as on any other.
        return;
    }

    if run_reflex(world, seat, seat_index, state, units) {
        return;
    }

    // Handlers are evaluated in the guaranteed tail too. Spec section 10 lists
    // "rules with explicit resume semantics" and "a guaranteed tail" as two
    // things a playbook has, and nowhere says the first stops when the second
    // starts — so stopping them would be an invented rule (AGENTS.md §12), and
    // an author's flee rule would quietly stop working the moment the route
    // ran out. A rule that fires in the tail runs its body and hands the seat
    // back to the tail afterwards, because every `resume` a body can name
    // leaves a cursor of [`NO_INDEX`] where it is.
    //
    // Nor while a placement has a beacon in the ground and rows left to write:
    // **handlers do not fire during a deploy or a commit**, and a placement
    // cleared by death or the reflex after its deploy is still that deploy's
    // commit, resumed (`docs/design/targeting.md`, "Companion changes").
    // Nor while the commander works at another seat's machine (M6's `tamp0`):
    // its handshake and its work are a visit's, and stop for what a visit does.
    if state.rule == NO_INDEX
        && state.restart_beacon == NO_INDEX
        && !matches!(
            state.stage,
            VisitState::Handshake
                | VisitState::Committing
                | VisitState::Deploying
                | VisitState::TamperHandshake
                | VisitState::Tampering
        )
    {
        try_fire(world, seat, seat_index, state, plan, units);
    }

    if state.rule != NO_INDEX {
        advance_body(world, seat, seat_index, state, plan, units);
    } else if state.in_fallback() {
        run_fallback(world, seat, seat_index, state, plan, units);
    } else {
        advance_route(world, seat, seat_index, state, plan, units);
    }
}

/// The fixed 20 % reflex. Returns `true` when it is holding the decision.
fn run_reflex(
    world: &mut World,
    seat: SeatId,
    seat_index: usize,
    state: &mut PlanState,
    units: &dyn crate::seams::Meter,
) -> bool {
    let tick = world.tick();
    let pct = view(world, seat, seat_index, state, units).commander_hp_pct();
    if state.reflex_armed && pct <= i64::from(REFLEX_HP_PERCENT) {
        state.reflex_armed = false;
        if state.stage.is_visiting() {
            let subject = state.pinned_beacon();
            emit(
                world,
                tick,
                EventKind::VisitEnded,
                seat,
                subject,
                None,
                i64::from(state.visit_row),
            );
        }
        drop_step(world, seat, state);
        emit(world, tick, EventKind::ReflexFired, seat, None, None, pct);
        let target = {
            read_beacon(
                world,
                seat,
                seat_index,
                state,
                BeaconSpec::Safest,
                &[],
                units,
            )
            .and_then(|beacon| beacon_at(world, beacon).map(|at| (beacon, at)))
        };
        match target {
            Some((beacon, at)) => {
                state.reflex_active = true;
                state.pinned = true;
                state.pinned_beacon = beacon.raw();
                state.pinned_at = voxels_of(at);
                walk_commander(world, seat, at);
            }
            None => {
                // Nowhere safe to walk to: the seat has no living beacon, which
                // is the tick its elimination is being settled on. The reflex
                // has fired and is over in the same decision rather than
                // pretending to walk somewhere that does not exist.
                emit(world, tick, EventKind::ReflexCleared, seat, None, None, pct);
            }
        }
    }
    if !state.reflex_active {
        return false;
    }
    let arrived = {
        let seen = view(world, seat, seat_index, state, units);
        let radius = world.arrive_radius();
        match (seen.commander_at(), pinned_point(state.pinned_at)) {
            (Some(at), Some(target)) => within(at, target, radius),
            _ => false,
        }
    };
    // The reflex has the same two exits a `move` step has, and for the same
    // reason: while it holds the decision **nothing else in the playbook runs**,
    // so a reflex with only an arrival exit is a seat frozen for the rest of the
    // segment the first time the commander cannot get home. A commander walled
    // in by its own craters (item 60's "park and report") or walking to a beacon
    // that has since died is exactly that case, and it is not hypothetical:
    // `tests/pathing.rs` builds the walled-in walker on purpose.
    let gone = state.pinned_beacon().is_none_or(|beacon| {
        let seen = view(world, seat, seat_index, state, units);
        !seen
            .beacon_row(beacon)
            .is_some_and(|row| seen.beacon_alive(row))
    });
    // A pinned target no point can stand on is a place the reflex can never
    // reach, so it ends as a gone beacon does.
    let unreachable = pinned_point(state.pinned_at).is_none();
    if arrived || gone || unreachable || sealed_in(world, seat) {
        state.reflex_active = false;
        drop_step(world, seat, state);
        emit(world, tick, EventKind::ReflexCleared, seat, None, None, pct);
        return false;
    }
    true
}

/// Evaluate the handlers in priority order and start the first enabled one
/// whose condition is true.
fn try_fire(
    world: &mut World,
    seat: SeatId,
    seat_index: usize,
    state: &mut PlanState,
    plan: &Plan,
    units: &dyn crate::seams::Meter,
) {
    let tick = world.tick();
    let chosen = world.with_scratch(|world, scratch| {
        let seen = view(world, seat, seat_index, state, units);
        let mut walks = cond::Walks::of(world, seat, scratch)?;
        let mut found: Option<u32> = None;
        // The per-handler columns are sized from the plan at the seal, so they
        // walk with its handlers (S2's plan, E7).
        for (index, ((rule, fires), ready)) in plan
            .handlers()
            .iter()
            .zip(state.fires.iter().copied())
            .zip(state.ready.iter().copied())
            .enumerate()
        {
            if fires >= rule.max_fires || tick.raw() < ready {
                continue;
            }
            // P1's counted half: a handler tried is one evaluation unit, and
            // its condition's nodes are counted as they are evaluated.
            seen.meter.rows(1);
            if cond::evaluate(&seen, &mut walks, &rule.when) {
                found = u32::try_from(index).ok();
                break;
            }
        }
        found
    });
    let Some(index) = chosen else {
        return;
    };
    let Some(at) = slot_of(index) else {
        return;
    };
    let Some(rule) = plan.handlers().get(at) else {
        return;
    };
    if let Some(slot) = state.fires.get_mut(at) {
        *slot = slot.saturating_add(1);
    }
    if let Some(slot) = state.ready.get_mut(at) {
        *slot = tick.raw().saturating_add(ticks_of(rule.cooldown_ms));
    }
    // The route step in flight is forgotten, not suspended: a body that walks
    // the commander somewhere else makes the old step's pinned target and its
    // elapsed time meaningless, and `CONTINUE` then means "carry on with that
    // step", which restarts it.
    drop_step(world, seat, state);
    state.rule = index;
    state.rule_step = 0;
    emit(
        world,
        tick,
        EventKind::RuleFired,
        seat,
        None,
        None,
        i64::from(index),
    );
}

/// Advance the running rule body by one decision.
fn advance_body(
    world: &mut World,
    seat: SeatId,
    seat_index: usize,
    state: &mut PlanState,
    plan: &Plan,
    units: &dyn crate::seams::Meter,
) {
    let Some(rule) = slot_of(state.rule).and_then(|at| plan.handlers().get(at)) else {
        state.rule = NO_INDEX;
        return;
    };
    let index = state.rule_step;
    let Some(step) = slot_of(index).and_then(|at| rule.body.get(at)) else {
        let resume = rule.resume;
        end_body(world, seat, state, plan, resume);
        return;
    };
    let times = plan.interface_times();
    let outcome = run_step(world, seat, seat_index, state, step, index, times, units);
    let body_len = rule.body.len();
    let resume = rule.resume;
    if outcome != Outcome::Running {
        // The step has ended, so nothing of it is resumed.
        state.clear_restart();
    }
    match outcome {
        Outcome::Running => {}
        Outcome::Complete | Outcome::Skipped => {
            drop_step(world, seat, state);
            state.rule_step = state.rule_step.saturating_add(1);
            if !within_list(state.rule_step, body_len) {
                end_body(world, seat, state, plan, resume);
            }
        }
        Outcome::Failed(_) => {
            drop_step(world, seat, state);
            match step.on_fail {
                FailAction::Skip => {
                    state.rule_step = state.rule_step.saturating_add(1);
                    if !within_list(state.rule_step, body_len) {
                        end_body(world, seat, state, plan, resume);
                    }
                }
                // Inside a body, "abort route" ends the **body**: the route is
                // what `resume` decides about, and a step guard cannot reach
                // past its own body.
                FailAction::AbortRoute => end_body(world, seat, state, plan, resume),
                FailAction::JumpForward(target) => {
                    end_body(world, seat, state, plan, Resume::JumpForward(target));
                }
            }
        }
    }
}

/// End the running body and apply the handler's `resume`.
fn end_body(world: &mut World, seat: SeatId, state: &mut PlanState, plan: &Plan, resume: Resume) {
    let tick = world.tick();
    state.rule = NO_INDEX;
    state.rule_step = 0;
    state.clear_restart();
    drop_step(world, seat, state);
    let mut ended = false;
    match resume {
        Resume::Continue => {}
        Resume::SkipStep => {
            state.cursor = state.cursor.saturating_add(1);
        }
        Resume::JumpForward(target) => {
            // A jump only ever goes forward. The route's cursor is not known
            // until the rule fires, so the compile-time check a route step gets
            // is made here instead: a target at or behind the cursor leaves the
            // cursor alone rather than moving it backwards.
            if target > state.cursor {
                state.cursor = target;
            }
        }
        Resume::EndRoute => ended = true,
    }
    emit(
        world,
        tick,
        EventKind::RuleEnded,
        seat,
        None,
        None,
        i64::from(resume.id()),
    );
    if ended || !within_list(state.cursor, plan.route().len()) {
        enter_fallback(world, seat, state, plan);
    }
}

/// Advance the route by one decision.
fn advance_route(
    world: &mut World,
    seat: SeatId,
    seat_index: usize,
    state: &mut PlanState,
    plan: &Plan,
    units: &dyn crate::seams::Meter,
) {
    let index = state.cursor;
    let Some(step) = slot_of(index).and_then(|at| plan.route().get(at)) else {
        enter_fallback(world, seat, state, plan);
        return;
    };
    let outcome = run_step(
        world,
        seat,
        seat_index,
        state,
        step,
        index,
        plan.interface_times(),
        units,
    );
    // `None` means the route has ended and the fallback takes over. Every arm
    // below either leaves the cursor alone or moves it **forward**, which is
    // what bounds the number of steps a route can enter.
    let next: Option<u32> = match outcome {
        Outcome::Running => return,
        Outcome::Complete | Outcome::Skipped => Some(index.saturating_add(1)),
        Outcome::Failed(_) => match step.on_fail {
            FailAction::Skip => Some(index.saturating_add(1)),
            FailAction::AbortRoute => None,
            FailAction::JumpForward(target) => Some(target.max(index.saturating_add(1))),
        },
    };
    // The step has ended, so nothing of it is resumed.
    state.clear_restart();
    drop_step(world, seat, state);
    match next {
        Some(cursor) if within_list(cursor, plan.route().len()) => {
            state.cursor = cursor;
        }
        _ => enter_fallback(world, seat, state, plan),
    }
}

/// Run one step: start it if it has not started, then look at it.
#[allow(
    clippy::too_many_arguments,
    reason = "the step's own arguments and the seat's decision meter, handed down from `phase_decision` (dunit part 2); a parameter struct would be built at each caller only to be taken apart here"
)]
fn run_step(
    world: &mut World,
    seat: SeatId,
    seat_index: usize,
    state: &mut PlanState,
    step: &PlanStep,
    index: u32,
    times: &InterfaceTimes,
    units: &dyn crate::seams::Meter,
) -> Outcome {
    let tick = world.tick();
    if state.stage == VisitState::NotStarted {
        if let Some(guard) = step.skip_if.as_ref()
            && holds(world, seat, seat_index, state, guard, units)
        {
            emit(
                world,
                tick,
                EventKind::StepSkipped,
                seat,
                None,
                None,
                i64::from(index),
            );
            return Outcome::Skipped;
        }
        if state.rule == NO_INDEX && (state.reached == NO_INDEX || index > state.reached) {
            state.reached = index;
        }
        match start_step(world, seat, seat_index, state, step, index, times, units) {
            Ok(()) => {}
            Err(failure) => {
                // A step that fails *while starting* — an unresolvable
                // selector, an illegal site, a commander out of interface
                // range — still announces itself first, so that every
                // `step_failed` in a transcript has a `step_started` above it
                // naming which step failed. The line carries no place, because
                // the step never got one.
                emit(
                    world,
                    tick,
                    EventKind::StepStarted,
                    seat,
                    None,
                    None,
                    i64::from(index),
                );
                return fail(world, seat, state, failure);
            }
        }
    }
    if state.deadline != NO_TICK && tick.raw() >= state.deadline {
        return fail(world, seat, state, StepFailure::Timeout.into());
    }
    match look(world, seat, seat_index, state, step, index, times, units) {
        Outcome::Failed(failure) => fail(world, seat, state, failure.into()),
        other => other,
    }
}

/// Report a failure and hand the decision back to `on_fail`.
///
/// The step's own index is not on the event: a `step_failed` follows the
/// `step_started` that named it, and the value slot carries the reason, which
/// is the thing a transcript and a scenario assertion want, and for a step that
/// read a feature how many candidates matched ([`StepFailed`]'s layout).
fn fail(world: &mut World, seat: SeatId, state: &PlanState, failure: StepFailed) -> Outcome {
    let tick = world.tick();
    emit(
        world,
        tick,
        EventKind::StepFailed,
        seat,
        state.pinned_beacon(),
        None,
        failure.value(),
    );
    Outcome::Failed(failure.reason)
}

/// Start a step: resolve and pin its target, read every target its rows write,
/// set its clocks, report it.
///
/// **A step reads all its targets when it starts**, including the ones it
/// writes into a new beacon's initial settings or an interface row, and keeps
/// them until it ends (`docs/design/targeting.md`, "Three reading rules", 1):
/// a `covering` site, and every `on` anchor of its rows, are resolved here and
/// bound on the state, never read again by a later decision.
///
/// **`place_beacon` and `interface` walk to their target first** (targeting.md,
/// "Companion changes"): a step whose commander is not yet within interface
/// range starts by walking there, and the step's `timeout_ms` bounds that walk
/// up to arrival; a target the commander cannot reach fails `no_path`. The
/// placement range no longer plays a part (amending item 11).
#[allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "one arm per action, and the placement arm is two halves -- a fresh placement and a resumed one -- that share the walk in; splitting it would hand the state between functions as a parameter list as long as the arm"
)]
fn start_step(
    world: &mut World,
    seat: SeatId,
    seat_index: usize,
    state: &mut PlanState,
    step: &PlanStep,
    index: u32,
    times: &InterfaceTimes,
    units: &dyn crate::seams::Meter,
) -> Result<(), StepFailed> {
    let tick = world.tick();
    let resuming =
        matches!(step.action, Action::PlaceBeacon { .. }) && state.resumes(state.rule, index);
    if !resuming {
        state.clear_restart();
    }
    state.started = tick.raw();
    state.deadline = deadline_of(tick, step.timeout_ms);
    state.stage = VisitState::Running;
    state.visit_row = 0;
    state.visit_due = NO_TICK;

    let mut where_at: Option<[Fx; 3]> = None;
    // A visit's own line is emitted *after* the step's, so a transcript reads
    // in the order the events happened: the step started, and then the visit
    // inside it began.
    let mut visit: Option<(BeaconId, [Fx; 3], usize)> = None;
    match &step.action {
        Action::Move {
            to,
            avoid_known_threats,
            ..
        } => {
            let zones = threats_to_avoid(world, seat, *avoid_known_threats, units);
            let pinned = pin_place(world, seat, seat_index, state, *to, &zones, units);
            world.put_zone_scratch(zones);
            let at = pinned?;
            walk_commander(world, seat, at);
            where_at = Some(as_told(world, seat, at));
        }
        Action::Interface { beacon, rows, .. } => {
            let resolved = {
                // *Touch to change* is a rule about your **own** beacons:
                // beacon capture is out of v1 (AGENTS.md §11). Since S1 a
                // `b_NN` counts only the seat's own beacons and an `e_NN`
                // resolves to nothing, so "someone else's" is `no_target`, the
                // one answer hidden and absent get too; `not_own` (id 10),
                // which told a seat whether an unseen enemy beacon was alive,
                // is retired (`docs/design/targeting.md`, "Failure").
                read_beacon(world, seat, seat_index, state, *beacon, &[], units)
                    .ok_or(StepFailure::NoTarget)?
            };
            let at = beacon_at(world, resolved).ok_or(StepFailure::NoTarget)?;
            let commander = commander_at(world, seat).ok_or(StepFailure::CommanderDead)?;
            bind_rows(world, seat, state, rows, at, Some(resolved), units)?;
            state.pinned = true;
            state.pinned_beacon = resolved.raw();
            state.pinned_at = voxels_of(at);
            state.visit_beacon = resolved.raw();
            if within(commander, at, world.interface_range()) {
                stay_in_reach(world, seat, at);
                begin_visit(world, state, times);
                visit = Some((resolved, at, rows.len()));
            } else {
                walk_in(world, seat, commander, at)?;
            }
            where_at = Some(at);
        }
        Action::Tamper { stake, act } => {
            // Whether the Stake or the machine still stands is read on
            // arrival ([`run_tamper`]) and never here, so a step tells its
            // seat nothing about a place its commander has not reached.
            let beacon = stake.pinned.ok_or(StepFailure::NoTarget)?;
            let commander = commander_at(world, seat).ok_or(StepFailure::CommanderDead)?;
            let (at, said) = match act {
                crate::tamper::Act::StripMachine { at } => {
                    let at = ground_point(world, *at).ok_or(StepFailure::NoPath)?;
                    (at, as_told(world, seat, at))
                }
                crate::tamper::Act::StripStake => {
                    let at = stake_place(world, seat, beacon).ok_or(StepFailure::NoTarget)?;
                    (at, at)
                }
            };
            state.pinned = true;
            state.pinned_beacon = beacon.raw();
            state.pinned_at = voxels_of(at);
            state.visit_beacon = beacon.raw();
            if within(commander, at, world.interface_range()) {
                stay_in_reach(world, seat, at);
            } else {
                walk_in(world, seat, commander, at)?;
            }
            where_at = Some(said);
        }
        Action::PlaceBeacon { at, rows, .. } => {
            let commander = commander_at(world, seat).ok_or(StepFailure::CommanderDead)?;
            if resuming {
                // **Restart keeps the placed beacon** (targeting.md,
                // "Companion changes"): the step resumes as a visit to the
                // beacon it placed, with the rows it had left, and reads
                // nothing again -- so it never pays for a second beacon.
                let placed = BeaconId::new(state.restart_beacon);
                let alive = world_beacon_row(world, placed).is_some_and(|row| {
                    world
                        .beacons()
                        .hit_points()
                        .get(row)
                        .is_some_and(|hp| hp.is_alive())
                });
                if !alive {
                    return Err(StepFailure::BeaconGone.into());
                }
                let site = beacon_at(world, placed).ok_or(StepFailure::BeaconGone)?;
                state.resumed = true;
                state.pinned = true;
                state.pinned_beacon = placed.raw();
                state.pinned_at = voxels_of(site);
                state.visit_beacon = placed.raw();
                state.visit_row = state.restart_row;
                if within(commander, site, world.interface_range()) {
                    stay_in_reach(world, seat, site);
                    begin_visit(world, state, times);
                    visit = Some((placed, site, rows_left(rows, state.restart_row)));
                } else {
                    walk_in(world, seat, commander, site)?;
                }
                where_at = Some(site);
            } else {
                let site = match at {
                    Place::Covering(spec) => {
                        let found = {
                            let (ground, scratch) = walk_ground(world, seat, units)?;
                            crate::targeting::cover_in(&ground, scratch, seat, commander, *spec)?
                        };
                        let [x, y] = found.site;
                        let point = world
                            .land()
                            .standing(x, y)
                            .ok_or(StepFailure::IllegalSite)?;
                        // A feature index past `u32` names no feature the
                        // map's table can hold.
                        state.bound_feature =
                            u32::try_from(found.feature).map_err(|_| StepFailure::NoTarget)?;
                        state.pinned = true;
                        state.pinned_beacon = NO_INDEX;
                        state.pinned_at = voxels_of(point);
                        point
                    }
                    // S3's `pred`: the stepping-stone site (E23). It binds no
                    // feature: `covered {}` is refused under `toward`, so the
                    // initial settings name their vents themselves.
                    Place::Toward(spec) => {
                        let mut candidates = world.take_stone_scratch();
                        let found = {
                            let (ground, scratch) = walk_ground(world, seat, units)?;
                            crate::targeting::toward_in(
                                &ground,
                                scratch,
                                &mut candidates,
                                seat,
                                commander,
                                *spec,
                            )
                        };
                        world.put_stone_scratch(candidates);
                        let [x, y] = found?.site;
                        let point = world
                            .land()
                            .standing(x, y)
                            .ok_or(StepFailure::IllegalSite)?;
                        state.pinned = true;
                        state.pinned_beacon = NO_INDEX;
                        state.pinned_at = voxels_of(point);
                        point
                    }
                    Place::Voxel(_) | Place::Beacon(_) => {
                        pin_place(world, seat, seat_index, state, *at, &[], units)?
                    }
                };
                if !site_seems_legal(world, seat, site, units)? {
                    return Err(StepFailure::IllegalSite.into());
                }
                bind_rows(world, seat, state, rows, site, None, units)?;
                if within(commander, site, world.interface_range()) {
                    begin_deploy(world, seat, state, site, times, units)?;
                    stay_in_reach(world, seat, site);
                } else {
                    walk_in(world, seat, commander, site)?;
                }
                where_at = Some(as_told(world, seat, site));
            }
        }
        Action::WaitUntil(_) | Action::Hold { .. } | Action::Broadcast => {}
    }
    let mut emission = Emission::of(EventKind::StepStarted)
        .seat(seat)
        .value(i64::from(index));
    if let Some(point) = where_at {
        emission = emission.at(Position::from_array(point));
    }
    world.emit(tick, emission);
    if let Some((beacon, at, rows)) = visit {
        emit(
            world,
            tick,
            EventKind::VisitStarted,
            seat,
            Some(beacon),
            Some(at),
            // E7: rule: an event's value is derived output, never hashed, and saturates
            i64::try_from(rows).unwrap_or(i64::MAX),
        );
    }
    Ok(())
}

/// Read every `on` anchor `rows` write, in order, and bind each on the state
/// (`docs/design/targeting.md`, "Three reading rules", 1).
///
/// `centre` is the sphere the targets are written into -- the beacon a visit
/// is at, or, for a placement's initial settings, the site -- and `except` is
/// that beacon, whose own targets do not count against the `on` candidate
/// rule. `covered {}` names the feature this step's `covering` chose.
///
/// The bindings vector was reserved at the seal to the plan's largest step, so
/// nothing here allocates.
fn bind_rows(
    world: &mut World,
    seat: SeatId,
    state: &mut PlanState,
    rows: &[Row],
    centre: [Fx; 3],
    except: Option<BeaconId>,
    units: &dyn crate::seams::Meter,
) -> Result<(), StepFailed> {
    state.bindings.clear();
    let covered = (state.bound_feature != NO_INDEX)
        .then(|| usize::try_from(state.bound_feature).ok())
        .flatten();
    for row in rows {
        // One unit a row read, and one a target of it (dunit part 2).
        units.rows(1);
        // A switch binds what the settings it carries bind.
        let row = match row {
            Row::Mandate {
                settings: Some(settings),
                ..
            } => settings.as_ref(),
            other => other,
        };
        let targets: &[crate::interpreter::Target] = match row {
            Row::AddTarget { target } => core::slice::from_ref(target),
            Row::Settings { targets, .. } => targets,
            Row::Mandate { .. }
            | Row::Priority { .. }
            | Row::KinTag { .. }
            | Row::Say { .. }
            | Row::Recycle
            | Row::RemoveTarget { .. }
            | Row::QueueStructure { .. }
            | Row::InstallRote { .. }
            | Row::RecycleStructure { .. }
            | Row::Press { .. }
            | Row::PressKey { .. } => {
                continue;
            }
        };
        for target in targets {
            units.rows(1);
            if let Anchor::On(spec) = target.anchor {
                let binding = bind_one(world, seat, centre, except, covered, spec, units)?;
                state.bindings.push(binding);
            }
        }
    }
    Ok(())
}

/// The ground as `seat`'s commander knows it ([`crate::known`]) and the world's
/// search scratch, to bind a step with. Every seat of the match has a graph and
/// only a seat of the match has a plan to run, so no step fails here.
fn walk_ground<'a>(
    world: &'a mut World,
    seat: SeatId,
    units: &'a dyn crate::seams::Meter,
) -> Result<(Ground<'a>, &'a mut Scratch), StepFailure> {
    world
        .ground_as_heard(seat, units)
        .ok_or(StepFailure::NoPath)
}

/// Resolve one `on` anchor ([`crate::targeting::on_vent`]) into a binding.
fn bind_one(
    world: &mut World,
    seat: SeatId,
    centre: [Fx; 3],
    except: Option<BeaconId>,
    covered: Option<usize>,
    spec: FeatureSpec,
    units: &dyn crate::seams::Meter,
) -> Result<Binding, StepFailed> {
    let (ground, scratch) = walk_ground(world, seat, units)?;
    let site =
        crate::targeting::on_vent_in(&ground, scratch, (seat, centre), except, covered, spec)?;
    let [x, y] = site.column;
    // The resolver chose a column of the surface, so it has a node; a column
    // with none is no ground to build on.
    let z = ground
        .heights
        .node_of(x, y)
        .map(|node| ground.heights.standing_z(node))
        .ok_or(StepFailure::IllegalSite)?;
    Ok(Binding {
        // A feature index past `u32` names no feature the map's table holds.
        feature: u32::try_from(site.feature).map_err(|_| StepFailure::NoTarget)?,
        at: [x, y, z],
    })
}

/// Whether every feature the step in progress bound is still there, as `seat`'s
/// commander has heard or seen. A step checks its bound features at each
/// decision, and a lost one fails it `feature_lost` (targeting.md, "Three
/// reading rules", 1).
fn bindings_live(
    world: &World,
    seat: SeatId,
    state: &PlanState,
    units: &dyn crate::seams::Meter,
) -> bool {
    let live = |feature: u32| -> bool { feature == NO_INDEX || feature_live(world, seat, feature) };
    // One unit a binding read (dunit part 2).
    let mut read: usize = 0;
    let all = live(state.bound_feature)
        && state.bindings.iter().all(|binding| {
            read += 1;
            live(binding.feature)
        });
    units.rows(read);
    all
}

/// Begin the visit handshake (spec section 5: 1.5 s, once per visit). The walk
/// in, if there was one, is over, so the step's timeout no longer runs: it
/// bounds the walk up to arrival (targeting.md, "Companion changes").
fn begin_visit(world: &World, state: &mut PlanState, times: &InterfaceTimes) {
    let tick = world.tick();
    state.deadline = NO_TICK;
    state.stage = VisitState::Handshake;
    state.visit_due = tick
        .raw()
        .saturating_add(ticks_of(times.visit_handshake_ms()));
}

/// Begin the deploy at `site`: the site must still be legal, and spec section
/// 7's "`$` leaves the treasury the moment an order commits: deploy starts"
/// charges the beacon's cost **here**, after the walk in and never at the
/// step's start (S1's targeting moved it; X-12's charge is otherwise
/// unchanged). A treasury that cannot cover it fails the step `unaffordable`
/// (decision 7 of S1's plan, id 12). From here until the beacon is in the
/// ground the stage is `Deploying`, and that stage is the only record of the
/// charge: every way out of it that is not the placement refunds it in full
/// ([`drop_step`], and [`abandon_steps`] at segment end).
fn begin_deploy(
    world: &mut World,
    seat: SeatId,
    state: &mut PlanState,
    site: [Fx; 3],
    times: &InterfaceTimes,
    units: &dyn crate::seams::Meter,
) -> Result<(), StepFailure> {
    if !site_is_legal(world, seat, site, units) {
        return Err(StepFailure::IllegalSite);
    }
    if !world.charge_deploy(seat) {
        return Err(StepFailure::Unaffordable);
    }
    let tick = world.tick();
    state.deadline = NO_TICK;
    state.stage = VisitState::Deploying;
    state.visit_due = tick
        .raw()
        .saturating_add(ticks_of(times.place_beacon_deploy_ms()));
    Ok(())
}

/// Walk the commander to `to`, or fail `no_path` at once when its seat knows of
/// no way there: the connectivity oracle's answer, two array reads (item 60),
/// so a sealed-in commander does not spend its whole timeout learning it. One
/// that has learnt of ground its seat was not told of sets out all the same,
/// and looks for a way over that first ([`crate::pathing::look`]).
fn walk_in(
    world: &mut World,
    seat: SeatId,
    commander: [Fx; 3],
    to: [Fx; 3],
) -> Result<(), StepFailure> {
    let [fx, fy] = crate::targeting::column_of(commander);
    let [tx, ty] = crate::targeting::column_of(to);
    let surface = world.surface();
    let (Some(from), Some(goal)) = (surface.node_of(fx, fy), surface.node_of(tx, ty)) else {
        return Err(StepFailure::NoPath);
    };
    let known = world
        .graph(seat)
        .is_some_and(|walk| walk.connected(from, goal));
    let learnt = || {
        commander_row(world, seat).is_some_and(|commander| world.carries_ground(commander.index()))
    };
    if !known && !learnt() {
        return Err(StepFailure::NoPath);
    }
    walk_commander(world, seat, to);
    Ok(())
}

/// Look at a started step and say whether it is done.
#[allow(
    clippy::too_many_arguments,
    reason = "the step's own arguments and the seat's decision meter, handed down from `phase_decision` (dunit part 2); a parameter struct would be built at each caller only to be taken apart here"
)]
fn look(
    world: &mut World,
    seat: SeatId,
    seat_index: usize,
    state: &mut PlanState,
    step: &PlanStep,
    index: u32,
    times: &InterfaceTimes,
    units: &dyn crate::seams::Meter,
) -> Outcome {
    let tick = world.tick();
    if !bindings_live(world, seat, state, units) {
        return Outcome::Failed(StepFailure::FeatureLost);
    }
    match &step.action {
        Action::Move { .. } => {
            let Some(at) = commander_at(world, seat) else {
                return Outcome::Failed(StepFailure::CommanderDead);
            };
            // The pinned place came off a point the step resolved, so it
            // stands on a point; one that does not is nowhere to walk to.
            let Some(target) = pinned_point(state.pinned_at) else {
                return Outcome::Failed(StepFailure::NoTarget);
            };
            if within(at, target, world.arrive_radius()) {
                complete(world, seat, index);
                return Outcome::Complete;
            }
            if sealed_in(world, seat) {
                return Outcome::Failed(StepFailure::NoPath);
            }
            Outcome::Running
        }
        Action::Hold { ms } => {
            if tick.raw() >= state.started.saturating_add(ticks_of(*ms)) {
                complete(world, seat, index);
                return Outcome::Complete;
            }
            Outcome::Running
        }
        Action::WaitUntil(condition) => {
            if holds(world, seat, seat_index, state, condition, units) {
                complete(world, seat, index);
                return Outcome::Complete;
            }
            Outcome::Running
        }
        Action::Broadcast => Outcome::Failed(StepFailure::NoMast),
        Action::Interface {
            rows, durations, ..
        } => {
            if state.stage == VisitState::Running {
                return walk_to_visit(world, seat, state, rows.len(), times);
            }
            run_visit(world, seat, state, rows, durations, index, units)
        }
        Action::Tamper { act, .. } => run_tamper(world, seat, state, *act, index, times, units),
        Action::PlaceBeacon {
            mandate,
            rows,
            durations,
            tags,
            ..
        } => {
            let _ = tags;
            if state.resumed {
                if state.stage == VisitState::Running {
                    let left = rows_left(rows, state.visit_row);
                    return walk_to_visit(world, seat, state, left, times);
                }
                return run_visit(world, seat, state, rows, durations, index, units);
            }
            if state.stage == VisitState::Running {
                return walk_to_deploy(world, seat, state, times, units);
            }
            run_deploy(world, seat, state, *mandate, rows, durations, index, units)
        }
    }
}

/// One decision of a walk in to a visit: arrived within interface range, the
/// handshake begins; a beacon gone or a commander sealed in ends the step.
fn walk_to_visit(
    world: &mut World,
    seat: SeatId,
    state: &mut PlanState,
    rows: usize,
    times: &InterfaceTimes,
) -> Outcome {
    let tick = world.tick();
    let beacon = BeaconId::new(state.visit_beacon);
    let Some(row) = world_beacon_row(world, beacon) else {
        return Outcome::Failed(StepFailure::BeaconGone);
    };
    if !world
        .beacons()
        .hit_points()
        .get(row)
        .is_some_and(|hp| hp.is_alive())
    {
        return Outcome::Failed(StepFailure::BeaconGone);
    }
    let Some(commander) = commander_at(world, seat) else {
        return Outcome::Failed(StepFailure::CommanderDead);
    };
    let Some(at) = world.beacons().positions().get(row).copied() else {
        return Outcome::Failed(StepFailure::BeaconGone);
    };
    if within(commander, at, world.interface_range()) {
        begin_visit(world, state, times);
        emit(
            world,
            tick,
            EventKind::VisitStarted,
            seat,
            Some(beacon),
            Some(at),
            // E7: rule: as above
            i64::try_from(rows).unwrap_or(i64::MAX),
        );
        return Outcome::Running;
    }
    if sealed_in(world, seat) {
        return Outcome::Failed(StepFailure::NoPath);
    }
    Outcome::Running
}

/// One decision of a walk in to a deploy site: arrived within interface range,
/// the deploy begins (and is charged); a commander sealed in ends the step.
fn walk_to_deploy(
    world: &mut World,
    seat: SeatId,
    state: &mut PlanState,
    times: &InterfaceTimes,
    units: &dyn crate::seams::Meter,
) -> Outcome {
    // The site was pinned off a point the step resolved; one no point stands
    // on is no site to deploy at.
    let Some(site) = pinned_point(state.pinned_at) else {
        return Outcome::Failed(StepFailure::IllegalSite);
    };
    let Some(commander) = commander_at(world, seat) else {
        return Outcome::Failed(StepFailure::CommanderDead);
    };
    if within(commander, site, world.interface_range()) {
        return match begin_deploy(world, seat, state, site, times, units) {
            Ok(()) => Outcome::Running,
            Err(failure) => Outcome::Failed(failure),
        };
    }
    if sealed_in(world, seat) {
        return Outcome::Failed(StepFailure::NoPath);
    }
    Outcome::Running
}

/// One decision's worth of a visit: the handshake, then one row at a time.
///
/// Also what a **resumed placement** runs: a visit to the beacon it placed,
/// from the first row it had not committed, which it keeps as its restart
/// point so a second interruption resumes later still.
fn run_visit(
    world: &mut World,
    seat: SeatId,
    state: &mut PlanState,
    rows: &[Row],
    durations: &[i32],
    index: u32,
    units: &dyn crate::seams::Meter,
) -> Outcome {
    let tick = world.tick();
    let beacon = BeaconId::new(state.visit_beacon);
    let Some(row_index) = world_beacon_row(world, beacon) else {
        return Outcome::Failed(StepFailure::BeaconGone);
    };
    if !world
        .beacons()
        .hit_points()
        .get(row_index)
        .is_some_and(|hp| hp.is_alive())
    {
        return Outcome::Failed(StepFailure::BeaconGone);
    }
    let Some(commander) = commander_at(world, seat) else {
        return Outcome::Failed(StepFailure::CommanderDead);
    };
    let Some(at) = world.beacons().positions().get(row_index).copied() else {
        return Outcome::Failed(StepFailure::BeaconGone);
    };
    if !within(commander, at, world.interface_range()) {
        return Outcome::Failed(StepFailure::OutOfRange);
    }
    if tick.raw() < state.visit_due {
        return Outcome::Running;
    }
    if state.stage == VisitState::Handshake {
        state.stage = VisitState::Committing;
        let Some((_, first, first_ms)) = row_at(rows, durations, state.visit_row) else {
            emit(
                world,
                tick,
                EventKind::VisitEnded,
                seat,
                Some(beacon),
                Some(at),
                i64::from(state.visit_row),
            );
            complete(world, seat, index);
            return Outcome::Complete;
        };
        state.visit_due = tick
            .raw()
            .saturating_add(row_length(world, beacon, first, first_ms, units));
        return Outcome::Running;
    }
    let Some((done, row, _)) = row_at(rows, durations, state.visit_row) else {
        emit(
            world,
            tick,
            EventKind::VisitEnded,
            seat,
            Some(beacon),
            Some(at),
            i64::from(state.visit_row),
        );
        complete(world, seat, index);
        return Outcome::Complete;
    };
    let slots = crate::interpreter::binding_slots(done);
    if let Err(failure) = commit_row(world, row_index, seat, row, &state.bindings, slots, units) {
        return Outcome::Failed(failure);
    }
    emit(
        world,
        tick,
        EventKind::RowCommitted,
        seat,
        Some(beacon),
        Some(at),
        i64::from(state.visit_row),
    );
    state.visit_row = state.visit_row.saturating_add(1);
    if state.resumed {
        state.restart_row = state.visit_row;
    }
    if let Some((_, next, next_ms)) = row_at(rows, durations, state.visit_row) {
        state.visit_due = tick
            .raw()
            .saturating_add(row_length(world, beacon, next, next_ms, units));
        return Outcome::Running;
    }
    emit(
        world,
        tick,
        EventKind::VisitEnded,
        seat,
        Some(beacon),
        Some(at),
        i64::from(state.visit_row),
    );
    complete(world, seat, index);
    Outcome::Complete
}

/// Where the seat walks to strip the Stake `beacon`: where its commander's
/// picture last saw it, as an Attack's pinned target is sought. A beacon never
/// moves, and one that fell where nothing of the commander's saw it is walked
/// to as one still standing is, so the step's start says nothing of which it is.
///
/// One the picture holds no look of is walked to where it stands, if it stands.
/// A picture forgets a Stake for room, or once a machine sees its place empty
/// (M7's `sense1b3`, decisions-log item 351 (6)): that one has fallen, so there
/// is no place to walk to and the step fails `NoTarget` as it starts, which
/// tells the seat only what its machine saw.
fn stake_place(world: &World, seat: SeatId, beacon: BeaconId) -> Option<[Fx; 3]> {
    let asset = AssetId::of_beacon(beacon).ok()?;
    // The commander's own knowledge (M7's `sense1b`): its list in the field,
    // or its Stake's group's picture while it stands at one.
    let picture = commander_row(world, seat)
        .and_then(|row| world.holder_of_unit_row(row.index()))
        .unwrap_or(crate::picture::Holder::Seat(seat));
    crate::attack::sighting_of(world, picture, asset.raw())
        .map(|(place, _)| place)
        .or_else(|| beacon_at(world, beacon))
}

/// Whether an enemy's damage landed on the seat's commander since the decision
/// before this one, whatever its hit points read now.
fn attacked_since_last(world: &World, seat: SeatId) -> bool {
    commander_row(world, seat)
        .and_then(|row| world.units().arms().get(row.index()))
        .is_some_and(|arms| {
            arms.attacked_at != crate::tables::NEVER_ATTACKED
                && world.tick().raw().saturating_sub(arms.attacked_at) < world.decision_ticks()
        })
}

/// One decision's worth of tampering (M6's `tamp0`; [`crate::tamper`]): the
/// walk to the target, the visit handshake, then the work, whose end is fixed
/// as it starts.
///
/// The target is read on arrival and at every decision after it. What ends
/// the handshake fails the step by its own name; what ends the work before it
/// is done fails it `tamper_broken`, whatever it was, and so does a hit on the
/// commander. [`drop_step`] tells the seat the work broke.
fn run_tamper(
    world: &mut World,
    seat: SeatId,
    state: &mut PlanState,
    act: crate::tamper::Act,
    index: u32,
    times: &InterfaceTimes,
    units: &dyn crate::seams::Meter,
) -> Outcome {
    let tick = world.tick();
    let beacon = BeaconId::new(state.visit_beacon);
    let working = state.stage == VisitState::Tampering;
    let lost = |failure: StepFailure| {
        Outcome::Failed(if working {
            StepFailure::TamperBroken
        } else {
            failure
        })
    };
    // The place came off a point the step resolved, so it stands on one.
    let Some(at) = pinned_point(state.pinned_at) else {
        return lost(StepFailure::NoTarget);
    };
    let Some(commander) = commander_at(world, seat) else {
        return Outcome::Failed(StepFailure::CommanderDead);
    };
    let near = within(commander, at, world.interface_range());
    if state.stage == VisitState::Running && !near {
        return if sealed_in(world, seat) {
            Outcome::Failed(StepFailure::NoPath)
        } else {
            Outcome::Running
        };
    }
    if !near {
        return lost(StepFailure::OutOfRange);
    }
    let found = match world.tamper_target(seat, beacon, act, units) {
        Ok(found) => found,
        Err(failure) => return lost(failure),
    };
    if state.stage == VisitState::Running {
        // Reach is a straight line and the route is not: one that runs on
        // round a wall would carry the commander out of reach again.
        park_commander(world, seat);
        begin_visit(world, state, times);
        state.stage = VisitState::TamperHandshake;
        return Outcome::Running;
    }
    // [`decide`] marks this tick when the commander lost hit points since the
    // decision before: during the work, a hit since it started. One that was
    // healed before this decision is a hit all the same.
    if working && (state.last_damage == tick.raw() || attacked_since_last(world, seat)) {
        return lost(StepFailure::TamperBroken);
    }
    if tick.raw() < state.visit_due {
        return Outcome::Running;
    }
    if !working {
        let Some(grade) = world.grade_in_force(beacon) else {
            return lost(StepFailure::BeaconGone);
        };
        let work = times.tamper().work(act, grade);
        state.stage = VisitState::Tampering;
        state.visit_due = tick.raw().saturating_add(work.ticks().get());
        return Outcome::Running;
    }
    world.strip(beacon, found, units);
    // The work is done, so what follows is no broken work ([`drop_step`]).
    state.stage = VisitState::Running;
    let (subject, stripped) = match found {
        crate::tamper::Found::Machine { row, kind } => (
            world
                .structures()
                .ids()
                .get(row)
                .copied()
                .map(|id| AssetId::of_structure(crate::tables::StructureId::new(id))),
            crate::tamper::Stripped::Machine(kind),
        ),
        crate::tamper::Found::Stake => (
            Some(AssetId::of_beacon(beacon)),
            crate::tamper::Stripped::Stake,
        ),
    };
    let mut emission = Emission::of(EventKind::TamperDone)
        .seat(seat)
        .at(Position::from_array(at))
        .value(stripped.encode());
    if let Some(subject) = subject {
        emission = emission.subject_of(subject);
    }
    world.emit(tick, emission);
    world.mark_finished_work(seat, beacon, at, units);
    complete(world, seat, index);
    Outcome::Complete
}

/// One decision's worth of a deploy: 12 s of standing still, then the beacon,
/// then its initial settings at interface rates.
#[allow(
    clippy::too_many_arguments,
    reason = "the deploy's step, its writ, its rows and their prices, each read here and nowhere else; a parameter struct would be built at the one caller only to be taken apart"
)]
fn run_deploy(
    world: &mut World,
    seat: SeatId,
    state: &mut PlanState,
    mandate: crate::seams::MandateKind,
    rows: &[Row],
    durations: &[i32],
    index: u32,
    units: &dyn crate::seams::Meter,
) -> Outcome {
    let tick = world.tick();
    let Some(site) = pinned_point(state.pinned_at) else {
        return Outcome::Failed(StepFailure::IllegalSite);
    };
    let Some(commander) = commander_at(world, seat) else {
        return Outcome::Failed(StepFailure::CommanderDead);
    };
    // "The commander must stay for all of it: death, leaving, or an illegal
    // site aborts the deploy" (spec section 5). Leaving is tested against the
    // interface range: the commander walked in to the site, and the deploy
    // requires the interface range (targeting.md: the placement range is
    // moot).
    //
    // Tested on **every** decision of the step, the initial settings rows
    // included, and not only while the deploy's clock runs: those rows are
    // interface rows at interface rates, and `run_visit` re-tests the range on
    // every decision of a visit for the same sentence of the same section. A
    // check that stopped once the beacon was in the ground would have let the
    // commander walk away and the rows commit behind it.
    if !within(commander, site, world.interface_range()) {
        return Outcome::Failed(StepFailure::OutOfRange);
    }
    if tick.raw() < state.visit_due {
        return Outcome::Running;
    }
    if state.stage == VisitState::Deploying {
        if !site_is_legal(world, seat, site, units) {
            return Outcome::Failed(StepFailure::IllegalSite);
        }
        // A `set` already filed on the site's column this tick (a dig
        // credited, a fill or a wall voxel paid for) would be refused by the
        // footing the beacon begins: the placement waits a tick (the owner's
        // footing ruling of 2026-10-20; no paid edit is refused).
        let [x, y] = crate::targeting::column_of(site);
        if world.set_queued_on_metered([x, y], units) {
            return Outcome::Running;
        }
        // Every refusal is the seat's want of room as the step reports it: a
        // seat in the match always has a seat row, and the counter cannot be
        // spent at the beacon room.
        let Ok(placed) = world.place_beacon_metered(seat, site, mandate, units) else {
            return Outcome::Failed(StepFailure::NoBeaconRoom);
        };
        state.visit_beacon = placed.raw();
        state.pinned_beacon = placed.raw();
        // The restart point: from here the step has a beacon to resume at,
        // and a step that death or the reflex clears resumes as a visit to it
        // rather than paying for another (targeting.md, "Companion changes").
        state.restart_beacon = placed.raw();
        state.restart_rule = state.rule;
        state.restart_at = index;
        state.restart_row = 0;
        emit(
            world,
            tick,
            EventKind::BeaconPlaced,
            seat,
            Some(placed),
            Some(site),
            i64::from(mandate.id()),
        );
        state.stage = VisitState::Committing;
        state.visit_row = 0;
        // No handshake: the visit handshake is charged once per visit to an
        // existing beacon (spec section 5's table), and a deploy is the
        // commander standing over the thing it is building.
        let Some((_, _, first_ms)) = row_at(rows, durations, 0) else {
            complete(world, seat, index);
            return Outcome::Complete;
        };
        state.visit_due = tick.raw().saturating_add(ticks_of(first_ms));
        return Outcome::Running;
    }
    let beacon = BeaconId::new(state.visit_beacon);
    let Some(row_index) = world_beacon_row(world, beacon) else {
        return Outcome::Failed(StepFailure::BeaconGone);
    };
    // The beacon a deploy's own settings are being written into can die between
    // the deploy and the last row, exactly as the beacon of a visit can.
    if !world
        .beacons()
        .hit_points()
        .get(row_index)
        .is_some_and(|hp| hp.is_alive())
    {
        return Outcome::Failed(StepFailure::BeaconGone);
    }
    let Some((done, row, _)) = row_at(rows, durations, state.visit_row) else {
        complete(world, seat, index);
        return Outcome::Complete;
    };
    let slots = crate::interpreter::binding_slots(done);
    if let Err(failure) = commit_row(world, row_index, seat, row, &state.bindings, slots, units) {
        return Outcome::Failed(failure);
    }
    emit(
        world,
        tick,
        EventKind::RowCommitted,
        seat,
        Some(beacon),
        Some(site),
        i64::from(state.visit_row),
    );
    state.visit_row = state.visit_row.saturating_add(1);
    state.restart_row = state.visit_row;
    if let Some((_, _, next_ms)) = row_at(rows, durations, state.visit_row) {
        state.visit_due = tick.raw().saturating_add(ticks_of(next_ms));
        return Outcome::Running;
    }
    complete(world, seat, index);
    Outcome::Complete
}

/// Apply one committed row.
///
/// **`set_mandate` is the only row that writes the writ.** A
/// `set_mandate_settings` row names *which* mandate's settings it edits — it
/// does not switch to that mandate — and the two are priced apart on purpose:
/// spec section 5 charges `switch_mandate_ms` (8 s) for the switch and
/// `edit_settings_base_ms` + per extra field, capped (2 s to 6 s), for the
/// edit. A settings row that wrote the writ would buy the 8 s change at the 2 s
/// price, which is the one reading the spec rules out.
///
/// **A row that cannot be applied still commits.** Spec section 5's table
/// prices a change by what it is, not by whether it landed, and item 23's
/// "an order the treasury cannot cover fails like any other step" is about a
/// *spend*, not about an edit. So a Build target added outside the beacon's own
/// sphere, or a removal naming an anchor nothing sits on, pays its time and
/// reports its commit and changes nothing — and the `row_committed` event names
/// the row, so a transcript shows it rather than hiding it.
///
/// **No row ever commits a lost target** (targeting.md, "Three reading
/// rules", 1): a row writing an `on` anchor whose bound feature is lost fails
/// the step `feature_lost` instead. `bindings` are the step's, and `slot` is
/// where this row's first one is.
///
/// Three rows do more than write a column: [`Row::InstallRote`], which writes
/// a Sentry's rote and turns it, [`Row::RecycleStructure`], which takes one of
/// the beacon's structures out of the world, and [`Row::Recycle`], which
/// takes the beacon out with its structures; that one is applied last of its
/// visit because the rows after it would have nothing to write to, which
/// [`run_visit`]'s `BeaconGone` test then catches on the next decision.
fn commit_row(
    world: &mut World,
    row: usize,
    seat: SeatId,
    spec: &Row,
    bindings: &[Binding],
    slot: usize,
    units: &dyn crate::seams::Meter,
) -> Result<(), StepFailure> {
    commit_row_resolved(world, row, seat, spec, bindings, slot, units, None)
}

/// What a [`Row::Settings`] row resolves when it commits, before it writes
/// anything: its Attack target as the table holds it, and its protect list,
/// resolved into the world's protect scratch.
#[derive(Clone, Copy)]
struct Resolved {
    aim: Option<crate::attack::Aim>,
    guarded: Option<crate::world::ResolvedProtect>,
}

/// Resolve what a [`Row::Settings`] row names that can fail to resolve: an
/// Attack target pinned at the seal reads as the beacon it was pinned to (a
/// handle the seal could not pin fails `no_target`, S2's `atk`), and a
/// protect list's beacons resolve once, now, and are held from then on
/// (S2's `dfnd`; one that resolves to nothing fails `no_target`), into the
/// world's protect scratch, which the world lends and takes back itself, so
/// nothing here allocates inside a tick (lane `simroom`). Any other row
/// resolves nothing. Called before the row writes anything: on the switch
/// path, before the switch (lane `simroom`, S3 of its review).
///
/// # Errors
///
/// [`StepFailure::NoTarget`], as above.
fn resolve_settings(
    world: &mut World,
    seat: SeatId,
    spec: &Row,
    units: &dyn crate::seams::Meter,
) -> Result<Resolved, StepFailure> {
    let Row::Settings { defend, attack, .. } = spec else {
        return Ok(Resolved {
            aim: None,
            guarded: None,
        });
    };
    let aim = match attack.as_ref().and_then(|edit| edit.target) {
        Some(target) => Some(attack_aim(target)?),
        None => None,
    };
    let guarded = match defend.as_ref().and_then(|edit| edit.protect.as_ref()) {
        Some(list) => Some(world.resolve_into_protect_scratch(|world, scratch, into| {
            resolve_protected((world, scratch), seat, list, units, into)
        })?),
        None => None,
    };
    Ok(Resolved { aim, guarded })
}

/// [`commit_row`], with what a settings row resolves already resolved when
/// `resolved` holds it: the switch path resolves its settings before the
/// switch writes anything, so a target or a protect entry that resolves to
/// nothing leaves the old writ exactly as it was.
#[allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "one arm per interface row, each the whole of what that row writes; the settings arm is the longest because a settings edit replaces three lists at once; the eighth argument carries what the switch path resolved before it wrote"
)]
fn commit_row_resolved(
    world: &mut World,
    row: usize,
    seat: SeatId,
    spec: &Row,
    bindings: &[Binding],
    slot: usize,
    units: &dyn crate::seams::Meter,
    resolved: Option<Resolved>,
) -> Result<(), StepFailure> {
    let beacon = world
        .beacons()
        .ids()
        .get(row)
        .copied()
        .map(BeaconId::new)
        .ok_or(StepFailure::BeaconGone)?;
    let live =
        |world: &World, binding: &Binding| -> bool { feature_live(world, seat, binding.feature) };
    match spec {
        Row::Mandate { kind, settings } => {
            // The switch first, which clears the old mandate's settings, then
            // the settings the row carries over the defaults it left: one row,
            // committing at the end of its own duration, all or nothing. The
            // ways the settings can fail -- a lost `on` target, a list past its
            // room, a wall off the ground, a target or a protect entry that
            // resolves to nothing -- are all tested before the switch writes
            // anything, so a failed row leaves the old writ, its settings and
            // its held seam exactly as they were.
            let resolved = match settings {
                Some(settings) => Some(resolve_settings(world, seat, settings, units)?),
                None => None,
            };
            if let Some(settings) = settings {
                if !targets_live(world, seat, settings, bindings, slot, units) {
                    return Err(StepFailure::FeatureLost);
                }
                // A switch clears every list the beacon holds, so the room the
                // settings need is counted against the beacon's rows all gone
                // (ruling 10: the whole row or none of it).
                settings_room(
                    world,
                    beacon,
                    settings,
                    bindings,
                    slot,
                    &TargetKind::ALL,
                    units,
                )?;
                avoid_room(world, beacon, settings, true, units)?;
                walls_stand(world, seat, beacon, settings, units)?;
            }
            world.set_beacon_mandate_metered(row, *kind, units);
            if let Some(settings) = settings {
                commit_row_resolved(world, row, seat, settings, bindings, slot, units, resolved)?;
                crate::attack::all_have_heard(world, beacon, units);
            }
            crate::kept::settle(world, beacon, units);
        }
        Row::Priority { priority } => world.set_beacon_priority(row, *priority),
        Row::KinTag { on } => world.set_beacon_kin_tag(seat, row, *on)?,
        Row::Say { says } => world.set_beacon_say(row, *says, units)?,
        Row::Recycle => {
            world.recycle_beacon_metered(seat, beacon, units);
        }
        Row::QueueStructure { kind } => {
            world.queue_capability(seat, beacon, *kind, units)?;
        }
        Row::InstallRote {
            machine,
            cards,
            turn,
            reline,
        } => {
            let turn = turn.map(|(voxel, facing)| (point_of(voxel), facing));
            let reline = reline.map(|(voxel, line)| (point_of(voxel), line));
            world.commit_install(seat, beacon, (*machine, cards), (turn, reline), units)?;
        }
        Row::RecycleStructure { column } => {
            world.recycle_structure_at(seat, beacon, *column, units)?;
        }
        Row::Press { press } => {
            world.commit_press(seat, beacon, *press, units)?;
        }
        Row::PressKey { page } => world.commit_key_press(seat, beacon, *page, units)?,
        Row::AddTarget { target } => {
            // A cable is named by its two Stakes and claims no column (S4's
            // slice 3; [`World::add_cable_target`]).
            if let Anchor::Cable(ordinals) = target.anchor {
                return world
                    .add_cable_target(beacon, ordinals, target.build, units)
                    .map(|_| ());
            }
            let (at, bound) = match target.anchor {
                Anchor::Voxel(voxel) => (point_of(voxel), (NO_FEATURE, DESCRIPTION_VOXEL)),
                Anchor::Cable(_) => return Err(StepFailure::NoTarget),
                Anchor::On(feature) => {
                    let binding = bindings.get(slot).ok_or(StepFailure::NoTarget)?;
                    if !live(world, binding) {
                        return Err(StepFailure::FeatureLost);
                    }
                    (
                        binding_point(binding).ok_or(StepFailure::IllegalSite)?,
                        (binding.feature, feature.description_id()),
                    )
                }
            };
            // One site, one building: a target on a site another target of
            // the seat's has already claimed -- a point target's column, a
            // wall's anchor (decisions-log item 247) -- would be charged for
            // in its own right and would never be built
            // ([`World::anchor_is_claimed`]). The same target written again
            // writes nothing, quietly; another target there writes nothing
            // and is told (`column_claimed`, decisions-log item 246;
            // [`World::claim_admits`]).
            // A full table fails the step rather than dropping the target
            // (decisions-log item 136 (5)). A target outside the beacon's
            // sphere as it stands now is written all the same, and waits: no
            // physical work reaches it until the sphere holds it (S3's plan,
            // decision 6; `crate::mandate::buildable`), rather than the row
            // committing and writing nothing.
            if world.claim_admits(beacon, (at, target.blueprint), units) {
                // A wall's box is checked against the ground before it is
                // written: the verifier sees no terrain (decisions-log item 146
                // (4)), so these halves of its checks are the sim's, by the
                // ground its commander knows.
                if let Some(wall) = target.wall {
                    let eyes = world.commander_picture(seat);
                    crate::site::check_wall(world, beacon, wall, eyes, units)?;
                }
                world.check_room_for_one(beacon, units)?;
                world
                    .add_bound_target_metered(
                        beacon,
                        target.blueprint,
                        at,
                        bound,
                        target.build,
                        target.wall,
                        units,
                    )
                    .map_err(|_| StepFailure::TargetsUnwritten)?;
            }
        }
        Row::RemoveTarget { anchor } => match anchor {
            Removal::Voxel(voxel) => {
                world.remove_target_at(beacon, point_of(*voxel), units);
            }
            Removal::Cable(ordinals) => {
                world.remove_cable_target(beacon, *ordinals, units);
            }
            Removal::Feature { kind, anchor } => {
                // A feature index past `u32` is no feature a target is bound
                // to, so the removal names nothing and changes nothing.
                // The name's lookup reads the feature rows up to it.
                if let Some(feature) = world
                    .features()
                    .index_of_metered(*kind, *anchor, units)
                    .and_then(|index| u32::try_from(index).ok())
                {
                    world.remove_bound_target(beacon, feature, units);
                }
            }
        },
        Row::Settings {
            targets,
            protected,
            probes,
            scouts,
            mine,
            roe,
            retreat_hp_pct,
            build,
            defend,
            attack,
            ..
        } => {
            // The Attack target and the protect list, resolved before anything
            // is written ([`resolve_settings`]), here or, on the switch path,
            // before the switch.
            let switches = resolved.is_some();
            let Resolved { aim, guarded } = match resolved {
                Some(resolved) => resolved,
                None => resolve_settings(world, seat, spec, units)?,
            };
            // A settings edit **replaces** the lists it names, because spec
            // section 5 makes a multi-field edit all-or-nothing and a list that
            // merged would have no way to remove an entry except the dedicated
            // `remove_build_target` row. A list the row does not name is left
            // alone, which is what "edits settings within the current mandate"
            // means for the fields it is silent about.
            // All-or-nothing reaches the bindings and the table's room too: a
            // list with one lost target commits none of it, and a row the
            // list-settings table cannot hold whole writes nothing and fails
            // its step (ruling 10, decisions-log item 139 (1)). Both tests run
            // before the first write, which is what makes the writes below
            // unable to fail part-way.
            if !targets_live(world, seat, spec, bindings, slot, units) {
                return Err(StepFailure::FeatureLost);
            }
            let replaced = replaced_kinds(spec);
            settings_room(world, beacon, spec, bindings, slot, &replaced.iter(), units)?;
            avoid_room(world, beacon, spec, false, units)?;
            // Every wall the list names is checked against the ground first, so
            // a box that cannot stand writes nothing (decisions-log item 146
            // (4)).
            walls_stand(world, seat, beacon, spec, units)?;
            // The guards, the scouts and the drones out that do not hear go on by
            // the orders as they stand (M8's `orders3`). A switch has seen to that,
            // before it cleared them.
            if !switches {
                crate::kept::open(world, beacon, units);
            }
            // The area lists the row names are emptied before anything is
            // written, so the rows they free are free for the Build list too:
            // the room test above counted them freed, and writing the targets
            // first would meet a table still holding them (a clear beside a
            // Build list, decisions-log item 184 (3), found it). Removal
            // keeps the table's order, so the rows end where they did.
            if protected.is_some() {
                world.clear_targets(beacon, TargetKind::Protected, units);
            }
            if probes.is_some() {
                world.clear_targets(beacon, TargetKind::Probe, units);
            }
            if !targets.is_empty() {
                // Replacing is not abandoning: an anchor that survives the
                // edit keeps the structure it has already been paid for, or
                // the mandate would buy it a second time
                // ([`World::replace_build_targets`]). The list goes over as an
                // iterator, so nothing here allocates inside a tick.
                world.check_cable_entries(
                    beacon,
                    targets.iter().filter_map(|target| match target.anchor {
                        Anchor::Cable(ordinals) => Some(ordinals),
                        Anchor::Voxel(_) | Anchor::On(_) => None,
                    }),
                    units,
                )?;
                let entries = build_entries(targets, bindings, slot, units)?;
                world
                    .replace_build_targets(beacon, entries, units)
                    .map_err(|_| StepFailure::TargetsUnwritten)?;
            }
            // A list the row names replaces the beacon's; an empty one is the
            // row's `clear_*` flag, which empties it (decisions-log item 184
            // (10)).
            if let Some(protected) = protected {
                for (centre, area) in protected {
                    // One decision unit a box written (lane `dunit`).
                    units.rows(1);
                    world
                        .add_area_metered(
                            beacon,
                            AreaKind::Protected,
                            point_of(*centre),
                            *area,
                            units,
                        )
                        .map_err(|_| StepFailure::TargetsUnwritten)?;
                }
            }
            if let Some(probes) = probes {
                for (centre, area) in probes {
                    // One decision unit a box written (lane `dunit`).
                    units.rows(1);
                    world
                        .add_area_metered(beacon, AreaKind::Probe, point_of(*centre), *area, units)
                        .map_err(|_| StepFailure::TargetsUnwritten)?;
                }
            }
            // A count past a byte is refused at the seal
            // (`PlanError::ScoutsOutOfRange`), so the row carries a byte; a
            // written 0 stands the scouts down (decisions-log item 184 (3)).
            if let Some(scouts) = scouts {
                world.set_beacon_scouts(row, *scouts);
            }
            // The Mine settings the row names, and nothing it is silent about
            // (`crate::mining::MineEdit`).
            if let Some(edit) = mine {
                world.set_beacon_mine(row, *edit);
            }
            // The Common settings the row names (S2's `fire`; decision 4), and
            // nothing it is silent about.
            world.set_beacon_common(row, *roe, *retreat_hp_pct, units);
            // The Build settings the row names (S2's `site`), and nothing it is
            // silent about.
            if build.writes() {
                let held = world
                    .beacons()
                    .sites()
                    .get(row)
                    .map(|site| site.settings)
                    .ok_or(StepFailure::BeaconGone)?;
                world.set_build_settings(row, build.over(held));
            }
            // The Defend settings the row names (S2's `dfnd`), and nothing it
            // is silent about.
            if let Some(edit) = defend {
                world.set_defend_settings(beacon, edit, guarded, units);
            }
            // The Attack settings the row names (S2's `atk`), and nothing it
            // is silent about.
            if let Some(edit) = attack {
                world.set_attack_settings(beacon, edit, aim, units);
            }
            crate::kept::settle(world, beacon, units);
        }
    }
    Ok(())
}

/// An Attack target as the Attack table holds it (S2's `atk`).
///
/// # Errors
///
/// [`StepFailure::NoTarget`] for an enemy beacon's handle the seal pinned to
/// nothing ([`crate::interpreter::Plan::pin_foreign`]).
pub(crate) fn attack_aim(
    target: crate::attack::TargetSpec,
) -> Result<crate::attack::Aim, StepFailure> {
    Ok(match target {
        crate::attack::TargetSpec::Foreign { pinned, .. } => {
            crate::attack::Aim::Beacon(pinned.ok_or(StepFailure::NoTarget)?)
        }
        crate::attack::TargetSpec::Voxel(at) => crate::attack::Aim::Voxel(at),
        crate::attack::TargetSpec::Commander(seat) => crate::attack::Aim::Commander(seat),
        crate::attack::TargetSpec::NearestKnownBeacon => crate::attack::Aim::NearestKnownBeacon,
    })
}

/// A protect list as the Defend table holds it: its beacons, each resolved
/// for `seat` now, into `beacons` (the world's protect scratch, lent empty
/// by [`World::resolve_into_protect_scratch`]: at most one seat's beacon
/// rows, distinct, its room), and whether it names `my_commander`.
///
/// # Errors
///
/// [`StepFailure::NoTarget`] when a beacon resolves to nothing.
fn resolve_protected(
    (world, scratch): (&World, &mut Scratch),
    seat: SeatId,
    list: &[crate::defend::Protect],
    units: &dyn crate::seams::Meter,
    beacons: &mut Vec<BeaconId>,
) -> Result<bool, StepFailure> {
    let mut walks = cond::Walks::of(world, seat, scratch).ok_or(StepFailure::NoTarget)?;
    let mut escort = false;
    for entry in list {
        units.rows(1);
        match entry {
            crate::defend::Protect::Commander => escort = true,
            crate::defend::Protect::Beacon(spec) => {
                let beacon = cond::resolve_beacon_for((world, &mut walks), seat, *spec, units)
                    .ok_or(StepFailure::NoTarget)?;
                // One unit an entry the duplicate test compares (dunit part 2).
                let seen = beacons.iter().position(|held| *held == beacon);
                crate::seams::Meter::rows(units, seen.map_or(beacons.len(), |at| at + 1));
                if seen.is_none() {
                    beacons.push(beacon);
                }
            }
        }
    }
    Ok(escort)
}

/// The Build entries a settings row's target list writes, in list order, as
/// the cloneable iterator [`World::replace_build_targets`] and
/// [`World::check_list_room`] walk: each `on` anchor takes the next of the
/// step's bindings and stands on its point.
///
/// # Errors
///
/// [`StepFailure::NoTarget`] when the step holds fewer bindings than the list
/// has `on` anchors, and [`StepFailure::IllegalSite`] when a binding stands
/// on no point. Both are checked here, before anything is written, so the
/// iterator reads them without a fallback.
fn build_entries<'a>(
    targets: &'a [crate::interpreter::Target],
    bindings: &'a [Binding],
    slot: usize,
    units: &dyn crate::seams::Meter,
) -> Result<impl Iterator<Item = BuildEntry> + Clone + 'a, StepFailure> {
    let bound = bound_slice(targets, bindings, slot, units).ok_or(StepFailure::NoTarget)?;
    // One unit a binding the point test reads, up to the first with none.
    let mut read: usize = 0;
    let pointless = bound.iter().any(|binding| {
        read += 1;
        binding_point(binding).is_none()
    });
    units.rows(read);
    if pointless {
        return Err(StepFailure::IllegalSite);
    }
    Ok(targets.iter().scan(bound.iter(), |read, target| {
        let (anchor, feature, desc, cable) = match target.anchor {
            Anchor::Voxel(voxel) => (point_of(voxel), NO_FEATURE, DESCRIPTION_VOXEL, None),
            Anchor::On(on) => {
                let binding = read.next()?;
                (
                    binding_point(binding)?,
                    binding.feature,
                    on.description_id(),
                    None,
                )
            }
            // Its anchor is its near Stake's place, read when it is written.
            Anchor::Cable(ordinals) => {
                ([Fx::ZERO; 3], NO_FEATURE, DESCRIPTION_VOXEL, Some(ordinals))
            }
        };
        Some(BuildEntry {
            blueprint: target.blueprint,
            anchor,
            feature,
            desc,
            build: target.build,
            wall: target.wall,
            cable,
        })
    }))
}

/// The list kinds a [`Row::Settings`] row replaces: each list it names. A list
/// it is silent about is left alone.
fn replaced_kinds(spec: &Row) -> ReplacedKinds {
    let mut kinds = ReplacedKinds::default();
    if let Row::Settings {
        targets,
        protected,
        probes,
        ..
    } = spec
    {
        // A cleared list is a list the row names, so its rows are freed for
        // the room test as a replaced list's are.
        for (named, kind) in [
            (!targets.is_empty(), TargetKind::Build),
            (protected.is_some(), TargetKind::Protected),
            (probes.is_some(), TargetKind::Probe),
        ] {
            if named {
                kinds.push(kind);
            }
        }
    }
    kinds
}

/// Up to the three list kinds a settings row replaces, without allocating.
#[derive(Clone, Copy, Debug, Default)]
struct ReplacedKinds {
    kinds: [Option<TargetKind>; 3],
}

impl ReplacedKinds {
    /// Add a kind: at most three, one of each, which [`replaced_kinds`]'s three
    /// tests are, so the first empty slot is always there.
    fn push(&mut self, kind: TargetKind) {
        if let Some(slot) = self.kinds.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(kind);
        }
    }

    /// The kinds, in the order they were added.
    fn iter(&self) -> impl Iterator<Item = TargetKind> + Clone + '_ {
        self.kinds.iter().flatten().copied()
    }
}

/// Whether the list-settings table can hold the whole of what a settings row
/// writes to `beacon` once the beacon's rows of the kinds `replaces` names are
/// gone ([`World::check_list_room`]). Any other row writes no list and has
/// room.
///
/// # Errors
///
/// [`StepFailure::TargetsUnwritten`] when it cannot (ruling 10), and the two
/// failures of [`build_entries`].
fn settings_room<K>(
    world: &World,
    beacon: BeaconId,
    spec: &Row,
    bindings: &[Binding],
    slot: usize,
    replaces: &K,
    units: &dyn crate::seams::Meter,
) -> Result<(), StepFailure>
where
    K: IntoIterator<Item = TargetKind> + Clone,
{
    let Row::Settings {
        targets,
        protected,
        probes,
        retreat_hp_pct,
        ..
    } = spec
    else {
        return Ok(());
    };
    // The probe areas scouts are out by count as well, and with them the Stake's
    // own where this row leaves some of its scouts out by those.
    let row = world.beacons().row_of(beacon);
    let now = row
        .ok()
        .and_then(|row| world.beacons().commons().get(row.index()))
        .map(|common| common.retreat_hp_pct);
    // A switch replaces every list, whatever it names, and files by the old writ.
    let switches = TargetKind::ALL
        .into_iter()
        .all(|kind| replaces.clone().into_iter().any(|gone| gone == kind));
    let changes = switches
        || retreat_hp_pct.is_some_and(|told| now != Some(told))
        || probes.as_ref().is_some_and(|list| {
            !crate::survey::probe_areas(world, crate::attack::Party::Stake(beacon))
                .eq(list.iter().map(|(_, area)| *area))
        });
    let left = if changes {
        crate::kept::probes_to_keep(world, beacon, units)
    } else {
        0
    };
    units.rows(world.kept().probe_count());
    let held = world.kept().probes_held(world.seat_of_beacon(beacon));
    // A list the row is silent about writes no area; a cleared one writes
    // none either, and frees the beacon's rows through `replaces`.
    let written = |list: &Option<Vec<_>>| match list {
        Some(list) => list.len(),
        None => 0,
    };
    let areas = written(protected)
        .checked_add(written(probes))
        .and_then(|areas| areas.checked_add(left)?.checked_add(held))
        .ok_or(StepFailure::TargetsUnwritten)?;
    let build = if targets.is_empty() {
        None
    } else {
        Some(build_entries(targets, bindings, slot, units)?)
    };
    world
        .check_list_room(beacon, build, areas, replaces, units)
        .map_err(|_| StepFailure::TargetsUnwritten)
}

/// Whether the Attack table can hold the avoid list a [`Row::Settings`] row
/// writes, in place of the beacon's (lane `simroom`): the same all-or-nothing
/// test [`settings_room`] gives the Build lists, asked before anything is
/// written, failing the step with the same reason. A row that names no avoid
/// list, and any other row, passes; a cleared list writes none. `switches` is for
/// the settings a switch carries, whose force's own orders go with the old writ.
///
/// # Errors
///
/// [`StepFailure::TargetsUnwritten`] when the list would pass the table's
/// seat's stated room ([`World::avoid_fits`]).
fn avoid_room(
    world: &World,
    beacon: BeaconId,
    spec: &Row,
    switches: bool,
    units: &dyn crate::seams::Meter,
) -> Result<(), StepFailure> {
    let Row::Settings { attack, .. } = spec else {
        return Ok(());
    };
    let Some(list) = attack.as_ref().and_then(|edit| edit.avoid.as_ref()) else {
        return Ok(());
    };
    if world.avoid_fits(beacon, list.len(), switches, units) {
        Ok(())
    } else {
        Err(StepFailure::TargetsUnwritten)
    }
}

/// Whether every `on` target a [`Row::Settings`] row writes is still bound to
/// a live feature: the one test a settings edit can fail at commit time, kept
/// in one place so the switch that carries the edit can ask it before it
/// writes anything. Any other row has no targets and answers `true`.
fn targets_live(
    world: &World,
    seat: SeatId,
    spec: &Row,
    bindings: &[Binding],
    slot: usize,
    units: &dyn crate::seams::Meter,
) -> bool {
    let Row::Settings { targets, .. } = spec else {
        return true;
    };
    if targets.is_empty() {
        return true;
    }
    bound_slice(targets, bindings, slot, units).is_some_and(|bound| {
        // One unit a binding read.
        let mut read: usize = 0;
        let all = bound.iter().all(|binding| {
            read += 1;
            feature_live(world, seat, binding.feature)
        });
        units.rows(read);
        all
    })
}

/// The bindings a target list's `on` anchors read when the step started: the
/// `used` of them from `slot`, `None` when the step holds fewer.
fn bound_slice<'a>(
    targets: &[crate::interpreter::Target],
    bindings: &'a [Binding],
    slot: usize,
    units: &dyn crate::seams::Meter,
) -> Option<&'a [Binding]> {
    // One unit a target the count reads: every target (dunit part 2).
    units.rows(targets.len());
    let used = targets
        .iter()
        .filter(|target| target.anchor.binds())
        .count();
    bindings.get(slot..slot.checked_add(used)?)
}

/// Whether `seat`'s commander holds the feature at index `feature` of the map's
/// table to be open ([`crate::known::Heard`]): one bit, so nothing is charged.
/// An index past `usize` is no feature, so it is not.
fn feature_live(world: &World, seat: SeatId, feature: u32) -> bool {
    usize::try_from(feature).is_ok_and(|index| world.heard().of(seat).holds(index))
}

/// The point a binding's `on` column stands on: `None` for one no voxel
/// coordinate holds, which no column the resolver chose can be.
fn binding_point(binding: &Binding) -> Option<[Fx; 3]> {
    pinned_point(binding.at)
}

/// The guaranteed tail (spec section 10): hold, shadow or patrol, for ever.
fn run_fallback(
    world: &mut World,
    seat: SeatId,
    seat_index: usize,
    state: &mut PlanState,
    plan: &Plan,
    units: &dyn crate::seams::Meter,
) {
    let target = match plan.fallback() {
        Posture::Hold(place) => resolve_place(world, seat, seat_index, state, *place, units),
        Posture::Shadow(beacon) => read_beacon(world, seat, seat_index, state, *beacon, &[], units)
            .and_then(|id| beacon_at(world, id)),
        Posture::Patrol(waypoints) => {
            // A leg past the patrol's end starts it over, the wrap the
            // arrival below applies; the compile refuses a patrol with no
            // waypoints, so the first is always there.
            if !within_list(state.fallback_leg, waypoints.len()) {
                state.fallback_leg = 0;
            }
            slot_of(state.fallback_leg)
                .and_then(|at| waypoints.get(at))
                .copied()
                .and_then(|place| resolve_place(world, seat, seat_index, state, place, units))
        }
    };
    let Some(target) = target else {
        return;
    };
    let Some(at) = commander_at(world, seat) else {
        return;
    };
    if within(at, target, world.arrive_radius()) {
        if let Posture::Patrol(waypoints) = plan.fallback() {
            let next = state.fallback_leg.saturating_add(1);
            state.fallback_leg = if within_list(next, waypoints.len()) {
                next
            } else {
                0
            };
            state.pinned = false;
        }
        return;
    }
    // The destination is written once per target rather than every decision, so
    // a fallback does not re-queue a repath twenty times a second.
    if !state.pinned || state.pinned_at != voxels_of(target) {
        state.pinned = true;
        state.pinned_at = voxels_of(target);
        walk_commander(world, seat, target);
    }
}

/// End the route and take up the fallback posture.
fn enter_fallback(world: &mut World, seat: SeatId, state: &mut PlanState, plan: &Plan) {
    if state.in_fallback() && state.stage == VisitState::NotStarted && state.pinned {
        return;
    }
    let tick = world.tick();
    let announce = !state.in_fallback();
    state.rule = NO_INDEX;
    state.rule_step = 0;
    state.cursor = NO_INDEX;
    state.clear_restart();
    drop_step(world, seat, state);
    if announce {
        emit(
            world,
            tick,
            EventKind::FallbackEngaged,
            seat,
            None,
            None,
            i64::from(plan.fallback().id()),
        );
    }
}

// ---------------------------------------------------------------------------
// The small helpers
// ---------------------------------------------------------------------------

/// Forget the step in progress, refunding a deploy that had not yet placed its
/// beacon.
///
/// Spec section 5, Placement: "death, leaving, or an illegal site aborts the
/// deploy and refunds it in full". Every way a step is forgotten goes through
/// here — a failure and its `on_fail`, the commander's death, the reflex
/// walking it away, a rule firing, the route ending — so the refund cannot be
/// missed by one of them. The stage is the whole of the bookkeeping:
/// [`VisitState::Deploying`] means "charged at deploy start and not yet
/// placed", because [`start_step`] charges on the way in and [`run_deploy`]
/// leaves the stage the moment the beacon is placed. Nothing new is hashed.
///
/// And it tells the seat that work at another seat's machine broke (M6's
/// `tamp0`), for the same reason: [`VisitState::Tampering`] means "working,
/// and not done", because [`run_tamper`] leaves the stage the moment the work
/// is.
fn drop_step(world: &mut World, seat: SeatId, state: &mut PlanState) {
    let by = (state.stage == VisitState::Tampering).then(|| broken_by(world, seat, state));
    drop_step_as(world, seat, state, by);
}

/// [`drop_step`], with what broke the work under way where the caller knows
/// it rather than reads it off the world.
fn drop_step_as(
    world: &mut World,
    seat: SeatId,
    state: &mut PlanState,
    by: Option<crate::tamper::BrokenBy>,
) {
    match state.stage {
        VisitState::Deploying => world.refund_deploy(seat),
        VisitState::Tampering => {
            let tick = world.tick();
            let broken = crate::tamper::Broken {
                left: state.visit_due.saturating_sub(tick.raw()),
                by,
            };
            emit(
                world,
                tick,
                EventKind::TamperBroken,
                seat,
                state.pinned_beacon(),
                pinned_point(state.pinned_at),
                broken.encode(),
            );
        }
        VisitState::NotStarted
        | VisitState::Running
        | VisitState::Handshake
        | VisitState::Committing
        | VisitState::TamperHandshake => {}
    }
    state.clear_step();
}

/// What broke the work `state` had under way, read off the world as the step
/// is dropped: a hit first, since a commander that was hit and then walked
/// away was driven off, then its reach, then its target. For a decision tick,
/// or the tick of the commander's death, alone: the hits it reads are those
/// since the last decision. Its reads are no part
/// of the decision's count: work breaks once.
fn broken_by(world: &World, seat: SeatId, state: &PlanState) -> crate::tamper::BrokenBy {
    use crate::tamper::BrokenBy;
    let Some(commander) = commander_at(world, seat) else {
        return BrokenBy::Hit;
    };
    if state.last_damage == world.tick().raw() || attacked_since_last(world, seat) {
        return BrokenBy::Hit;
    }
    match pinned_point(state.pinned_at) {
        Some(at) if !within(commander, at, world.interface_range()) => BrokenBy::OutOfReach,
        Some(at)
            if world
                .worked_at(BeaconId::new(state.visit_beacon), at)
                .is_some() =>
        {
            BrokenBy::Stopped
        }
        Some(_) | None => BrokenBy::TargetGone,
    }
}

/// A seat's commander died: fail the step it was on and clear it.
///
/// Spec section 4: death interrupts any visit in progress. The step fails as
/// `commander_dead`, and a deploy still running is refunded in full
/// ([`drop_step`]; spec section 5). Called by the match phase on the tick of
/// the death, before the seat is defeated, so the line and the refund do not
/// depend on whether that tick was a decision tick. A seat that was on no
/// step says nothing.
pub(crate) fn abort_for_death(
    world: &mut World,
    interpreter: &mut crate::interpreter::state::Interpreter,
    seat_index: usize,
) {
    let Some(seat) = world.seats().seats().get(seat_index).copied() else {
        return;
    };
    let seat = SeatId::new(seat);
    let Some(state) = interpreter.state_mut(seat_index) else {
        return;
    };
    if state.stage != VisitState::NotStarted {
        let subject = state.pinned_beacon();
        let tick = world.tick();
        emit(
            world,
            tick,
            EventKind::StepFailed,
            seat,
            subject,
            None,
            StepFailed::bare(StepFailure::CommanderDead).value(),
        );
        drop_step(world, seat, state);
    }
    state.reflex_active = false;
}

/// Refund every deploy still running as the segment closes, break every work
/// at another seat's machine still going (M6's `tamp0`), and forget that step.
/// Every other seat's state is left exactly as it was.
///
/// The playbook stops at segment end (spec section 10), so a deploy that has
/// not placed its beacon by the segment's last tick never will: the commander
/// cannot "stay for all of it". That is an aborted deploy, and spec section 5
/// refunds an aborted deploy in full. Done inside the tick that closes the
/// segment and before the Ledger settles, so the settlement, the frozen
/// snapshot and the final audit all read the refunded treasury.
pub(crate) fn abandon_steps(
    world: &mut World,
    interpreter: &mut crate::interpreter::state::Interpreter,
) {
    let seats = interpreter.len();
    let mut index: usize = 0;
    while index < seats {
        abandon_step(world, interpreter, index);
        index = index.saturating_add(1);
    }
}

/// [`abandon_steps`] for one seat: as the segment closes, and on the tick a
/// seat with no Stake left is eliminated, whose playbook decides nothing
/// again, so its refund and its broken work are told when they happen. That
/// work broke because its orders stopped, and is told so whatever the world
/// shows: this runs on any tick, and [`broken_by`] reads a hit over the ticks
/// since the last decision, which here may hold one the handshake withstood.
pub(crate) fn abandon_step(
    world: &mut World,
    interpreter: &mut crate::interpreter::state::Interpreter,
    seat_index: usize,
) {
    let seat = world
        .seats()
        .seats()
        .get(seat_index)
        .copied()
        .map(SeatId::new);
    if let (Some(seat), Some(state)) = (seat, interpreter.state_mut(seat_index))
        && matches!(
            state.stage,
            VisitState::Deploying | VisitState::TamperHandshake | VisitState::Tampering
        )
    {
        drop_step_as(world, seat, state, Some(crate::tamper::BrokenBy::Stopped));
    }
}

fn view<'a>(
    world: &'a World,
    seat: SeatId,
    seat_index: usize,
    state: &'a PlanState,
    units: &'a dyn crate::seams::Meter,
) -> View<'a> {
    View {
        world,
        seat,
        seat_index,
        state,
        meter: units,
    }
}

/// The beacon `spec` picks for `seat` now, a `nearest` one priced for a walker
/// that pays to cross `zones` ([`resolve_beacon`]).
fn read_beacon(
    world: &mut World,
    seat: SeatId,
    seat_index: usize,
    state: &PlanState,
    spec: BeaconSpec,
    zones: &[Zone],
    units: &dyn crate::seams::Meter,
) -> Option<BeaconId> {
    world.with_scratch(|world, scratch| {
        let surcharge = Surcharge::new(zones, world.rules().attack().step_multiplier);
        // One look a column for every walk priced, however many zones there are.
        let mut mask = core::mem::take(&mut scratch.zone_mask);
        if !surcharge.is_none()
            && matches!(spec, BeaconSpec::Nearest(_))
            && let Some(graph) = world.graph(seat)
        {
            units.rows(mask.lay(graph.surface, zones));
        }
        let found = cond::Walks::of(world, seat, scratch).and_then(|walks| {
            resolve_beacon(
                &view(world, seat, seat_index, state, units),
                &mut walks.paying(surcharge.laid_out(&mask)),
                spec,
            )
        });
        scratch.zone_mask = mask;
        found
    })
}

/// Whether `condition` holds for `seat` now ([`cond::evaluate`]).
fn holds(
    world: &mut World,
    seat: SeatId,
    seat_index: usize,
    state: &PlanState,
    condition: &Cond,
    units: &dyn crate::seams::Meter,
) -> bool {
    world.with_scratch(|world, scratch| {
        cond::Walks::of(world, seat, scratch).is_some_and(|mut walks| {
            cond::evaluate(
                &view(world, seat, seat_index, state, units),
                &mut walks,
                condition,
            )
        })
    })
}

/// The reach of every threat `seat`'s commander knows of, for a `move` that
/// `avoids` them: what its route is priced to keep clear of. Lent from the
/// world, which takes it back ([`World::put_zone_scratch`]).
fn threats_to_avoid(
    world: &mut World,
    seat: SeatId,
    avoids: bool,
    units: &dyn crate::seams::Meter,
) -> Vec<Zone> {
    let mut zones = world.take_zone_scratch();
    if avoids {
        world.threat_zones(seat, &mut zones, units);
    }
    zones
}

/// `at` as `seat` is told of it: its column, at the height the seat's ground
/// has it, so that a line saying where a step goes says nothing of ground the
/// seat was not told of.
fn as_told(world: &World, seat: SeatId, at: [Fx; 3]) -> [Fx; 3] {
    let [column_x, column_y] = crate::targeting::column_of(at);
    let [x, y, _] = at;
    let known = world.graph(seat).and_then(|graph| {
        let node = graph.surface.node_of(column_x, column_y)?;
        i16::try_from(graph.surface.standing_z(node)).ok()
    });
    match known {
        Some(z) => [x, y, Fx::from_voxels(z)],
        None => at,
    }
}

/// Resolve a place, pin it on the state, and hand back the point.
#[allow(
    clippy::too_many_arguments,
    reason = "as `run_step`: the step's own arguments, what its walk avoids and the decision meter"
)]
fn pin_place(
    world: &mut World,
    seat: SeatId,
    seat_index: usize,
    state: &mut PlanState,
    place: Place,
    zones: &[Zone],
    units: &dyn crate::seams::Meter,
) -> Result<[Fx; 3], StepFailure> {
    let beacon = match place {
        Place::Beacon(spec) => Some(
            read_beacon(world, seat, seat_index, state, spec, zones, units)
                .ok_or(StepFailure::NoTarget)?,
        ),
        Place::Voxel(_) => None,
        // `covering` and `toward` are a placement's sites and are resolved by
        // the placement itself; the compile refuses them anywhere else.
        Place::Covering(_) | Place::Toward(_) => return Err(StepFailure::NoTarget),
    };
    let at = match (place, beacon) {
        (Place::Voxel(voxel), _) => ground_point(world, voxel).ok_or(StepFailure::NoPath)?,
        (Place::Beacon(_), Some(id)) => beacon_at(world, id).ok_or(StepFailure::NoTarget)?,
        (Place::Beacon(_) | Place::Covering(_) | Place::Toward(_), None)
        | (Place::Covering(_) | Place::Toward(_), Some(_)) => {
            return Err(StepFailure::NoTarget);
        }
    };
    state.pinned = true;
    state.pinned_beacon = beacon.map_or(NO_INDEX, BeaconId::raw);
    state.pinned_at = voxels_of(at);
    Ok(at)
}

/// Resolve a place without pinning it — what the fallback uses.
fn resolve_place(
    world: &mut World,
    seat: SeatId,
    seat_index: usize,
    state: &PlanState,
    place: Place,
    units: &dyn crate::seams::Meter,
) -> Option<[Fx; 3]> {
    match place {
        Place::Voxel(voxel) => ground_point(world, voxel),
        Place::Beacon(spec) => read_beacon(world, seat, seat_index, state, spec, &[], units)
            .and_then(|id| beacon_at(world, id)),
        // A fallback never covers or steps toward anything: the compile
        // refuses both there.
        Place::Covering(_) | Place::Toward(_) => None,
    }
}

/// Whether a site is legal: inside one of the seat's own spheres (spec section
/// 5, Placement; item 11) and **not on the column of one of the seat's own live
/// beacons** -- no stacking, a legality rule with no rules-table row
/// (`docs/design/targeting.md`, "Companion changes"; decision 10 of S1's plan).
///
/// There is no placement range any more: `place_beacon` walks to its site
/// first, so the commander's distance from the site is the walk's business,
/// and the deploy requires the interface range (targeting.md, amending item
/// 11; `commander.placement_range_voxels` stays in the schema, superseded).
fn site_is_legal(
    world: &World,
    seat: SeatId,
    site: [Fx; 3],
    units: &dyn crate::seams::Meter,
) -> bool {
    let land = world.land();
    let [x, y] = crate::targeting::column_of(site);
    // The rows both tests read, charged to the decision (dunit part 2).
    let meter = units;
    crate::targeting::metered::inside_own_sphere(&land, seat, site, meter)
        && !crate::targeting::metered::building_on(&land, [x, y], meter)
}

/// [`site_is_legal`] as `seat`'s commander knows the ground and the buildings:
/// what a step asks as it starts. What it does not know of is met on the site
/// ([`begin_deploy`]).
///
/// # Errors
///
/// As [`walk_ground`].
fn site_seems_legal(
    world: &mut World,
    seat: SeatId,
    site: [Fx; 3],
    units: &dyn crate::seams::Meter,
) -> Result<bool, StepFailure> {
    let [x, y] = crate::targeting::column_of(site);
    let (ground, _) = walk_ground(world, seat, units)?;
    Ok(ground.standing(x, y).is_some_and(|site| {
        crate::targeting::metered::inside_own_sphere(&ground, seat, site, units)
            && !crate::targeting::metered::building_on(&ground, [x, y], units)
    }))
}

/// Send the commander somewhere. The route itself is the router's (T7): this
/// writes the destination and asks for a repath.
fn walk_commander(world: &mut World, seat: SeatId, to: [Fx; 3]) {
    if let Some(row) = commander_row(world, seat) {
        world.set_unit_destination(row.raw(), to);
    }
}

/// Stop the commander where it is when the walk under way ends out of reach of
/// `target`, as a step whose target is already in reach starts: a rule that
/// fired during a walk leaves that walk under way, and it would carry the
/// commander off what the rule works at. A walk that ends in reach is let end.
fn stay_in_reach(world: &mut World, seat: SeatId, target: [Fx; 3]) {
    let Some(row) = commander_row(world, seat) else {
        return;
    };
    let leaves = world
        .units()
        .destinations()
        .get(row.index())
        .is_some_and(|to| !within(*to, target, world.interface_range()));
    if leaves {
        world.park_unit(row.raw());
    }
}

/// Stop the seat's commander where it stands.
fn park_commander(world: &mut World, seat: SeatId) {
    if let Some(row) = commander_row(world, seat) {
        world.park_unit(row.raw());
    }
}

/// The row of the seat's commander, or `None` for a seat with none. A
/// commander's row is never freed (S2's plan, E1).
fn commander_row(world: &World, seat: SeatId) -> Option<crate::ids::Row> {
    let commander = world.commander_of(seat)?;
    world.units().row_of(commander).ok()
}

/// Whether the commander stands shut in (item 60's "park and report"): it knows
/// of no way, and has learnt of nothing since it asked. One with news asks again
/// in this tick's Pathing phase.
fn sealed_in(world: &World, seat: SeatId) -> bool {
    commander_row(world, seat).is_some_and(|row| {
        world.router().state(row.raw()) == crate::pathing::router::WalkState::Sealed
            && !world.ways().has_news(row.raw())
    })
}

fn commander_at(world: &World, seat: SeatId) -> Option<[Fx; 3]> {
    let index = commander_row(world, seat)?.index();
    let alive = world
        .units()
        .hit_points()
        .get(index)
        .is_some_and(|hp| hp.is_alive());
    if !alive {
        return None;
    }
    world.units().positions().get(index).copied()
}

fn beacon_at(world: &World, beacon: BeaconId) -> Option<[Fx; 3]> {
    let row = world_beacon_row(world, beacon)?;
    world.beacons().positions().get(row).copied()
}

/// The row of a beacon the step holds, checked by generation: one since freed
/// or reused is gone, and the step answers `beacon_gone` (S2's plan, E1).
fn world_beacon_row(world: &World, beacon: BeaconId) -> Option<usize> {
    crate::interpreter::cond::pinned_row(world, beacon)
}

fn complete(world: &mut World, seat: SeatId, index: u32) {
    let tick = world.tick();
    emit(
        world,
        tick,
        EventKind::StepCompleted,
        seat,
        None,
        None,
        i64::from(index),
    );
}

fn emit(
    world: &mut World,
    tick: Tick,
    kind: EventKind,
    seat: SeatId,
    subject: Option<BeaconId>,
    at: Option<[Fx; 3]>,
    value: i64,
) {
    let mut emission = Emission::of(kind).seat(seat).value(value);
    if let Some(beacon) = subject {
        emission = emission.subject_of(AssetId::of_beacon(beacon));
    }
    if let Some(point) = at {
        emission = emission.at(Position::from_array(point));
    }
    world.emit(tick, emission);
}

/// A `u32` position of the plan's lists as an index: `None` for one no
/// `usize` holds, which is past the end of every list.
fn slot_of(at: u32) -> Option<usize> {
    usize::try_from(at).ok()
}

/// Whether the `u32` position `at` lies inside a list of `len` entries.
fn within_list(at: u32, len: usize) -> bool {
    slot_of(at).is_some_and(|at| at < len)
}

/// The row at `index` of a step's rows, with the rows before it and the price
/// it was compiled at: `None` past the end, which is where a visit ends.
/// `rows` and `durations` are one length, because the compile prices every row
/// it compiles ([`crate::interpreter::Row::duration_ms`]).
fn row_at<'a>(rows: &'a [Row], durations: &[i32], index: u32) -> Option<(&'a [Row], &'a Row, i32)> {
    let at = slot_of(index)?;
    let (done, rest) = rows.split_at_checked(at)?;
    Some((done, rest.first()?, durations.get(at).copied()?))
}

/// How many ticks `row` takes at the Stake `beacon`, read at its first tick:
/// the price it was compiled at, but for a scan, whose length is what it has to
/// mend as the world stands then (M6's `tamp1`; `study.md`, section 3.8).
fn row_length(
    world: &World,
    beacon: BeaconId,
    row: &Row,
    ms: i32,
    units: &dyn crate::seams::Meter,
) -> u32 {
    match row {
        Row::Press {
            press: crate::holdfast::Press::Scan,
        } => world.scan_length(beacon, units),
        _ => ticks_of(ms),
    }
}

/// How many of a step's rows are left once `done` have committed: none once
/// `done` reaches the end, which a resumed placement's restart row can.
///
/// Exact, not a fallback: a `done` no `usize` holds is past the end of any
/// slice, so none are left -- the same answer the subtraction gives a `done`
/// at or past `rows.len()`.
fn rows_left(rows: &[Row], done: u32) -> usize {
    match slot_of(done) {
        Some(done) => rows.len().saturating_sub(done),
        None => 0,
    }
}

/// A playbook's voxel, **standing on the ground under it**.
///
/// The router puts a walker on a *column*: it routes to `node_at`, which
/// discards `z`, and stands the unit at `Surface::standing_z` of the column it
/// reaches. Arrival is a squared distance over all three axes, so a target kept
/// at the author's own `z` could only ever be reached when that `z` happened to
/// land within `arrive_radius_voxels` of the terrain height — the spec's own
/// worked example writes `z: 62` in a map 64 voxels tall, which no ground
/// column comes near, and a `move` to it could never complete. The author's
/// `x` and `y` are the question; the `z` is the ground's answer, and the same
/// projection is what makes a `patrol` leg advance.
///
/// A column off the map keeps the author's `z`: there is no ground to stand on,
/// and the step then fails on its own terms — by timing out, or by
/// `no_path` — rather than being silently moved somewhere legal.
///
/// `None` when the ground's standing height is one no voxel coordinate holds,
/// which a map this sim generates never has: the caller fails the step rather
/// than keep a height the ground did not give.
fn ground_point(world: &World, voxel: [i16; 3]) -> Option<[Fx; 3]> {
    let [x, y, z] = voxel;
    let standing = match world.surface().node_of(i32::from(x), i32::from(y)) {
        Some(node) => i16::try_from(world.surface().standing_z(node)).ok()?,
        None => z,
    };
    Some(point_of([x, y, standing]))
}

/// Whole voxels to a position, as a playbook writes them. Total: the compile
/// keeps only voxels a voxel coordinate holds
/// ([`crate::interpreter::PlanError::VoxelOutOfMap`] and
/// [`crate::interpreter::PlanError::VoxelOutOfRange`]).
fn point_of(voxel: [i16; 3]) -> [Fx; 3] {
    let [x, y, z] = voxel;
    [Fx::from_voxels(x), Fx::from_voxels(y), Fx::from_voxels(z)]
}

/// A place the state holds in whole voxels, as a position: `None` for one no
/// voxel coordinate holds. The state's places are written by [`voxels_of`]
/// from positions, so every one the run wrote converts; a restored state
/// that holds another is answered by the step's own failure, never by a
/// position at the origin.
pub(crate) fn pinned_point(voxel: [i32; 3]) -> Option<[Fx; 3]> {
    let [x, y, z] = voxel;
    Some(point_of([
        i16::try_from(x).ok()?,
        i16::try_from(y).ok()?,
        i16::try_from(z).ok()?,
    ]))
}

/// A position to whole voxels, for the pinned target the state carries.
fn voxels_of(at: [Fx; 3]) -> [i32; 3] {
    let [x, y, z] = at;
    [x.floor_voxels(), y.floor_voxels(), z.floor_voxels()]
}

/// Whether every wall a [`Row::Settings`] row names can stand where it was
/// written: its box reaches the ground, stands high enough over it and lies
/// in the beacon's sphere ([`crate::site::check_wall`]; decisions-log item 146
/// (4)). Asked before anything is written, so a row with a wall that cannot
/// stand writes nothing.
///
/// # Errors
///
/// The first wall's refusal, as a [`StepFailure`].
fn walls_stand(
    world: &World,
    seat: SeatId,
    beacon: BeaconId,
    spec: &Row,
    units: &dyn crate::seams::Meter,
) -> Result<(), StepFailure> {
    let Row::Settings { targets, .. } = spec else {
        return Ok(());
    };
    // One unit a target read for its wall (dunit part 2).
    units.rows(targets.len());
    for wall in targets.iter().filter_map(|target| target.wall) {
        crate::site::check_wall(world, beacon, wall, world.commander_picture(seat), units)?;
    }
    Ok(())
}

#[cfg(test)]
mod visits {
    //! Dunit part 2: the step helpers a decision runs charge one unit a visit
    //! of each loop, counted here from what they read.

    use super::{
        Outcome, bindings_live, bound_slice, build_entries, commander_at, commit_row, pinned_point,
        resolve_protected, run_deploy, site_is_legal, voxels_of, walls_stand,
    };
    use crate::features::FeatureKind;
    use crate::interpreter::state::VisitState;
    use crate::interpreter::state::{Binding, PlanState};
    use crate::interpreter::{Anchor, BeaconSpec, Row, Target};
    use crate::tables::{BuildOrder, SeatId};
    use crate::world::World;

    fn world() -> World {
        let path = crate::default_rules_path().unwrap_or_else(|| panic!("the rules table"));
        let rules = crate::rules::RulesTable::load(&path)
            .unwrap_or_else(|error| panic!("it loads: {error:?}"));
        World::new(&crate::world::WorldConfig {
            match_seed: crate::DETERMINISM_MATCH_SEED,
            seats: 2,
            rules,
            match_settings: crate::runner::MatchSettings::default(),
        })
        .unwrap_or_else(|error| panic!("a world: {error:?}"))
    }

    /// The units `run` charges to the meter it is handed, from zero.
    fn charged(world: &World, run: impl FnOnce(&World, &crate::seams::UnitTally)) -> u64 {
        let meter = crate::seams::UnitTally::new();
        run(world, &meter);
        meter
            .read()
            .unwrap_or_else(|error| panic!("a measured count: {error}"))
    }

    /// Two `on` targets and a voxel target, and a binding for each `on`.
    fn targets(world: &World) -> (Vec<Target>, Vec<Binding>, usize) {
        let vent = world
            .features()
            .features()
            .iter()
            .position(|feature| feature.kind == FeatureKind::Vent)
            .unwrap_or_else(|| panic!("a vent"));
        let anchor = world
            .features()
            .get(vent)
            .map_or_else(|| panic!("the vent"), |feature| feature.anchor);
        let on = Anchor::On(crate::targeting::FeatureSpec::Name {
            kind: FeatureKind::Vent,
            anchor,
        });
        let target = |anchor| Target {
            blueprint: crate::tables::StructureKind::Generator.id(),
            anchor,
            build: BuildOrder::NONE,
            wall: None,
        };
        let binding = Binding {
            feature: u32::try_from(vent).unwrap_or(0),
            at: [anchor[0], anchor[1], 10],
        };
        (
            vec![target(on), target(Anchor::Voxel([3, 3, 3])), target(on)],
            vec![binding, binding],
            vent,
        )
    }

    #[test]
    fn the_bindings_and_their_list_charge_what_they_read() {
        let mut world = world();
        // Its commander has heard which vents are open.
        world.open_push(crate::math::quantity::Tick::ZERO);
        let (targets, bindings, vent) = targets(&world);
        // The count of the list's `on` anchors reads every target.
        assert_eq!(
            charged(&world, |_, meter| {
                assert!(bound_slice(&targets, &bindings, 0, meter).is_some());
            }),
            3
        );
        // The entries add the binding each point test reads.
        assert_eq!(
            charged(&world, |_, meter| {
                assert!(build_entries(&targets, &bindings, 0, meter).is_ok());
            }),
            3 + 2
        );
        // A step's look reads each binding; whether its feature is open is one
        // bit the commander holds.
        let state = PlanState {
            bound_feature: u32::try_from(vent).unwrap_or(0),
            bindings: bindings.clone().into(),
            ..PlanState::default()
        };
        assert_eq!(
            charged(&world, |world, meter| assert!(bindings_live(
                world,
                SeatId::new(0),
                &state,
                meter
            ))),
            2
        );
    }

    #[test]
    fn a_protect_list_charges_its_entries_and_its_duplicate_test() {
        let world = world();
        let seat = SeatId::new(0);
        let core = BeaconSpec::Own(0);
        let list = [
            crate::defend::Protect::Commander,
            crate::defend::Protect::Beacon(core),
            crate::defend::Protect::Beacon(core),
        ];
        // `b_00` reads the beacon rows up to the core's, each time it is
        // resolved.
        let b_00 = u64::try_from(
            world
                .beacons()
                .row_of_ordinal(seat, 0)
                .unwrap_or_else(|| panic!("a core"))
                + 1,
        )
        .unwrap_or(0);
        let mut scratch = crate::pathing::Scratch::default();
        let units = charged(&world, |world, meter| {
            let mut beacons = Vec::new();
            let ground = (world, &mut scratch);
            let escort = resolve_protected(ground, seat, &list, meter, &mut beacons)
                .unwrap_or_else(|_| panic!("resolved"));
            assert!(escort);
            assert_eq!(beacons.len(), 1, "the duplicate is held once");
        });
        // Three entries; two resolves; the duplicate test reads nothing for
        // the first beacon and the one held for the second.
        assert_eq!(units, 3 + 2 * b_00 + 1);
    }

    #[test]
    fn a_settings_rows_walls_charge_their_targets() {
        let world = world();
        let (targets, _, _) = targets(&world);
        let row = Row::Settings {
            kind: None,
            fields: 0,
            targets,
            protected: None,
            probes: None,
            scouts: None,
            mine: None,
            roe: 0,
            retreat_hp_pct: None,
            build: crate::site::BuildEdit::default(),
            defend: None,
            attack: None,
        };
        let beacon =
            crate::tables::BeaconId::new(world.beacons().ids().first().copied().unwrap_or(0));
        // No target is a wall: each is read, and no box is checked.
        assert_eq!(
            charged(&world, |world, meter| assert!(
                walls_stand(world, SeatId::new(0), beacon, &row, meter).is_ok()
            )),
            3
        );
    }

    /// A settings row with a wall: each target read, then the wall's check,
    /// which reads the sphere's Spire test once (every structure kind byte,
    /// with no Spire standing) and its one column. Whatever the check answers,
    /// it has read that column first.
    #[test]
    fn a_settings_rows_wall_charges_its_sphere_and_its_columns() {
        let mut world = world();
        let seat = SeatId::new(0);
        let beacon =
            crate::tables::BeaconId::new(world.beacons().ids().first().copied().unwrap_or(0));
        let centre = world
            .beacons()
            .positions()
            .first()
            .copied()
            .unwrap_or_else(|| panic!("a beacon"));
        let [x, y] = crate::targeting::column_of(centre);
        // A structure stands, so the Spire test reads a row.
        let far = world.standing_point([x + 30, y, 0]);
        assert!(
            world
                .raise_structure(seat, beacon, crate::tables::StructureKind::Generator, far)
                .is_some()
        );
        let kinds = u64::try_from(world.structures().kinds().len()).unwrap_or(0);
        assert_eq!(kinds, 1);
        let [wx, wy] = [x + 3, y];
        let cell = |v: i32| i16::try_from(v).unwrap_or_else(|_| panic!("on the map"));
        let wall = crate::site::WallBox {
            columns: crate::tables::ColumnBox::new([cell(wx), cell(wy)], [cell(wx), cell(wy)])
                .unwrap_or_else(|| panic!("a box")),
            floor: 0,
            top: 40,
        };
        let (mut targets, _, _) = targets(&world);
        if let Some(first) = targets.first_mut() {
            first.wall = Some(wall);
        }
        let row = Row::Settings {
            kind: None,
            fields: 0,
            targets,
            protected: None,
            probes: None,
            scouts: None,
            mine: None,
            roe: 0,
            retreat_hp_pct: None,
            build: crate::site::BuildEdit::default(),
            defend: None,
            attack: None,
        };
        assert_eq!(
            charged(&world, |world, meter| {
                let _ = walls_stand(world, seat, beacon, &row, meter);
            }),
            3 + kinds + 1
        );
    }

    /// A removal by feature looks the feature's name up (the feature rows up
    /// to it) and removes the target bound to it (the target rows up to it).
    #[test]
    fn a_removal_by_feature_charges_its_lookup_and_its_removal() {
        let mut world = world();
        let seat = SeatId::new(0);
        let row = world
            .beacons()
            .row_of_ordinal(seat, 0)
            .unwrap_or_else(|| panic!("a core"));
        let core =
            crate::tables::BeaconId::new(world.beacons().ids().get(row).copied().unwrap_or(0));
        let (_, binding_list, vent) = targets(&world);
        let binding = binding_list
            .first()
            .copied()
            .unwrap_or_else(|| panic!("a binding"));
        let at = world.standing_point(binding.at);
        world
            .add_bound_target(
                core,
                crate::tables::StructureKind::Generator.id(),
                at,
                (binding.feature, crate::targeting::DESCRIPTION_NAME),
                BuildOrder::NONE,
                None,
            )
            .unwrap_or_else(|_| panic!("room"));
        let anchor = world
            .features()
            .get(vent)
            .map_or_else(|| panic!("the vent"), |feature| feature.anchor);
        let spec = Row::RemoveTarget {
            anchor: crate::interpreter::Removal::Feature {
                kind: FeatureKind::Vent,
                anchor,
            },
        };
        let meter = crate::seams::UnitTally::new();
        assert!(commit_row(&mut world, row, seat, &spec, &[], 0, &meter).is_ok());
        assert_eq!(world.targets().row_count(), 0, "the target was removed");
        // The feature rows up to the vent's, and the one target row.
        assert_eq!(meter.read(), Ok(u64::try_from(vent + 1).unwrap_or(0) + 1));
    }

    /// A deploy's decision, with no settings rows: the site test, the
    /// queued-`set` test on the site's column, then the placement's three
    /// scans of the beacon rows (none free). Each part is measured on its
    /// own first, so a placement that stopped charging is a count short.
    #[test]
    fn a_deploy_charges_its_site_test_and_its_placement() {
        let mut world = world();
        let seat = SeatId::new(0);
        let commander = commander_at(&world, seat).unwrap_or_else(|| panic!("a commander"));
        let [x, y, z] = voxels_of(commander);
        let pinned = voxels_of(world.standing_point([x + 2, y, z]));
        let site = pinned_point(pinned).unwrap_or_else(|| panic!("a site"));
        let legal = charged(&world, |world, meter| {
            assert!(site_is_legal(world, seat, site, meter), "a legal site");
        });
        let queued = charged(&world, |world, meter| {
            assert!(!world.set_queued_on_metered([pinned[0], pinned[1]], meter));
        });
        assert!(world.beacons().frees().iter().all(|free| !*free));
        let rows = u64::try_from(world.beacons().ids().len()).unwrap_or(0);
        assert!(legal > 0 && rows > 0, "each part reads rows");
        let mut state = PlanState {
            pinned_at: pinned,
            stage: VisitState::Deploying,
            visit_due: 0,
            ..PlanState::default()
        };
        let meter = crate::seams::UnitTally::new();
        let outcome = run_deploy(
            &mut world,
            seat,
            &mut state,
            crate::seams::MandateKind::Build,
            &[],
            &[],
            0,
            &meter,
        );
        assert_eq!(outcome, Outcome::Complete);
        assert_eq!(
            u64::try_from(world.beacons().ids().len()).unwrap_or(0),
            rows + 1,
            "the beacon was placed"
        );
        assert_eq!(meter.read(), Ok(legal + queued + 3 * rows));
    }

    /// A recycle row asks whether the beacon is its seat's core: every
    /// beacon row, charged to the decision that commits the row.
    #[test]
    fn a_recycle_row_charges_its_core_search() {
        let mut world = world();
        let seat = SeatId::new(0);
        let commander = commander_at(&world, seat).unwrap_or_else(|| panic!("a commander"));
        let [x, y, z] = voxels_of(commander);
        let site = world.standing_point([x + 2, y, z]);
        let placed = world
            .place_beacon(seat, site, crate::seams::MandateKind::Build)
            .unwrap_or_else(|_| panic!("placed"));
        let row = world
            .beacons()
            .row_of(placed)
            .unwrap_or_else(|_| panic!("its row"))
            .index();
        let rows = u64::try_from(world.beacons().ids().len()).unwrap_or(0);
        let meter = crate::seams::UnitTally::new();
        assert!(commit_row(&mut world, row, seat, &Row::Recycle, &[], 0, &meter).is_ok());
        assert_eq!(meter.read(), Ok(rows));
    }
}
