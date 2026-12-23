// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The director camera (the watch pass's W2, decisions-log item 281): it picks where a
//! watched Push is worth looking from what this seat was sent, and says so as a shot.
//!
//! **It decides nothing about the game** (AGENTS.md section 3 rule 4, which names it). It
//! reads only what the gateway sent this seat's connection, as the view does: the feed's
//! rows at the place the feed told (`gp.api.v1.Event.at`, which the gateway tells only where
//! this seat may know it, decisions-log item 279), and, between two complete views, a unit
//! of another seat coming into sight, another seat's shell, and a hit-point drop as sent. It
//! holds no visibility rule and can show nothing the seat was not shown (the decided Push
//! camera rule: the camera shows only that seat's vision). What it answers is a point to
//! look at, whether to glide or cut there, and whether to drift; `godot/scripts/camera_rig.gd`
//! moves the camera.
//!
//! **Scenes.** A shot is a scene: a sight within [`Rules::scene_within`] of the shot on
//! screen keeps that scene fresh rather than waiting for a shot of its own, so the camera
//! settles on a fight instead of gliding about inside it. It leaves a fresh scene only for a
//! sight of strictly higher priority, and a scene that has had no sight for
//! [`Rules::fresh_us`] gives way to any waiting sight; so two fights of equal weight do not
//! pull it back and forth. A shot is held at least [`Rules::hold_us`] before another takes
//! its place, except the drift over the base, which any sight replaces at once.
//!
//! **Its rules are data** ([`RULES`]). It computes no time: whether a span has gone by is the
//! pacer's ([`crate::pacer::waited_at_least`]), the client's one clock.
//!
//! **It listens while off**, so a sight that came just before it was switched on (the rows
//! that arrive with a Push's first answer, an enemy already in sight) is still waiting when it
//! is; what waits is pruned to what is fresh and bounded by [`Rules::max_waiting`]. Off, it
//! takes no shot.

use std::collections::BTreeMap;
use std::fmt;

use crate::pacer::waited_at_least;
use crate::rig::{EventRow, Speaker};
use crate::view::{Entity, EntityKind};

/// What the director may see in the view, beside the feed's rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sight {
    /// A unit of another seat that was not in sight within [`Rules::fresh_us`].
    Enemy,
    /// Another seat's shell that was not in the last complete view.
    Shell,
    /// Anything whose hit points the view sent lower than the last complete view did.
    Hurt,
    /// A commander at work by hand on another seat's gun or key-core, where its work is, as the
    /// view tells it (M6's `tamp4b`): seen again in every complete view while it lasts, so the
    /// shot stays on it.
    Work,
}

/// Why the director refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DirectorError {
    /// It was switched on, or told a seat, with no seat: it could not tell this seat's units
    /// from another's.
    NoSeat,
}

impl fmt::Display for DirectorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSeat => formatter.write_str("the director camera was given no seat"),
        }
    }
}

impl std::error::Error for DirectorError {}

/// The director's rules, as data.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// Each feed kind worth a look, with its priority; a kind not listed is not looked at.
    /// `tests/feed_kinds.rs` holds every name to the sim's event vocabulary.
    pub events: &'static [(&'static str, u8)],
    /// The priority of a unit of another seat coming into sight.
    pub enemy: u8,
    /// The priority of another seat's shell in the air.
    pub shell: u8,
    /// The priority of a hit-point drop.
    pub hurt: u8,
    /// The priority of a commander's work by hand at another seat's machine.
    pub work: u8,
    /// The least wall time a shot is held before another may take its place.
    pub hold_us: u64,
    /// How long a sight stays worth a look, and how long a scene stays fresh with no sight
    /// in it; also how long a unit must have been out of sight to come into it again.
    pub fresh_us: u64,
    /// How long nothing worth a look may go by before the camera drifts over the base.
    pub quiet_us: u64,
    /// The farthest, in voxels across the ground, a shot glides to; farther is a cut.
    pub glide_within: i32,
    /// How near, in voxels across the ground, a sight must be to the shot on screen, or to
    /// the chosen sight, to be part of its scene.
    pub scene_within: i32,
    /// The most sights that wait; past it the weakest, then the oldest, is dropped.
    pub max_waiting: usize,
}

/// The director's rules.
///
/// PLACEHOLDER: the director's priorities, hold, freshness, quiet, glide reach, scene reach and waiting room — OWNER, at the watch pass's demo.
pub const RULES: Rules = Rules {
    events: &[
        ("match_ended", 10),
        ("seat_eliminated", 10),
        ("commander_died", 10),
        ("beacon_destroyed", 10),
        ("structure_destroyed", 9),
        ("killing_shot", 9),
        ("charge_detonated", 9),
        ("unit_destroyed", 8),
        ("tamper_done", 8),
        ("tamper_broken", 8),
        ("marked_against", 7),
        ("region_collapsed", 7),
        ("fired_on_card", 6),
        ("returned_fire", 6),
        ("shell_landed", 6),
        ("cable_cut", 6),
        ("charge_planted", 5),
        ("attack_launched", 5),
        ("retreat_announced", 5),
        ("enemy_beacon_found", 5),
        ("mark_posted", 4),
        ("stake_scanned", 4),
        ("structure_completed", 4),
        ("beacon_placed", 4),
        ("challenge_read", 3),
        ("rote_installed", 3),
        ("stake_vouched", 3),
        ("cable_laid", 3),
        ("unit_fabricated", 2),
    ],
    enemy: 7,
    shell: 5,
    hurt: 6,
    work: 8,
    hold_us: 2_500_000,
    fresh_us: 4_000_000,
    quiet_us: 6_000_000,
    glide_within: 96,
    scene_within: 40,
    max_waiting: 32,
};

/// The rank the director's rules give an event of `kind`, which the narrator ranks its
/// captions by too (the watch pass's W4), or `None` for a kind they do not list.
#[must_use]
pub fn rank_of(kind: &str) -> Option<u8> {
    RULES
        .events
        .iter()
        .find(|(listed, _)| *listed == kind)
        .map(|(_, rank)| *rank)
}

/// Where the camera should go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shot {
    /// The voxel to look at, in the sim's axes (x east, y north, z up), as sent.
    pub at: [i32; 3],
    /// Whether to cut there at once rather than glide.
    pub cut: bool,
    /// Whether this is the quiet drift over the base rather than a sight.
    pub drift: bool,
}

/// One sight waiting to be looked at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Waiting {
    at: [i32; 3],
    priority: u8,
    /// The wall clock's reading when it came.
    arrived_us: u64,
}

/// The shot on screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Scene {
    at: [i32; 3],
    /// The priority of the weightiest sight told in it while fresh.
    priority: u8,
    /// The wall clock's reading when a sight of that priority or more last came in it.
    weighed_us: u64,
    drift: bool,
    /// The wall clock's reading when the shot was taken.
    taken_us: u64,
    /// The wall clock's reading when the last sight in it came.
    refreshed_us: u64,
}

/// What the views showed of one entity: its hit points in the last complete view that held
/// it, and when that view came.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Seen {
    hp: Option<u32>,
    seen_us: u64,
}

/// The director camera's state.
#[derive(Clone, Debug)]
pub struct Director {
    rules: Rules,
    on: bool,
    /// This seat's name as the view spells an owner; empty until told.
    seat: String,
    waiting: Vec<Waiting>,
    scene: Option<Scene>,
    /// The wall clock's reading when the last sight came, or `None` before any.
    last_sight_us: Option<u64>,
    /// What the complete views showed, by entity id, kept while fresh.
    seen: BTreeMap<String, Seen>,
    /// Whether a complete view has been read since the seat was told: the first is what is
    /// there, not what came.
    primed: bool,
}

impl Default for Director {
    fn default() -> Self {
        Self::new(RULES)
    }
}

impl Director {
    /// A director under `rules`, switched off, with no seat.
    #[must_use]
    pub const fn new(rules: Rules) -> Self {
        Self {
            rules,
            on: false,
            seat: String::new(),
            waiting: Vec::new(),
            scene: None,
            last_sight_us: None,
            seen: BTreeMap::new(),
            primed: false,
        }
    }

    /// The seat the director watches for (the view's spelling of this seat's owner). A new
    /// seat starts it afresh, off.
    ///
    /// # Errors
    ///
    /// [`DirectorError::NoSeat`] for an empty name; nothing changes.
    pub fn set_seat(&mut self, seat: &str) -> Result<(), DirectorError> {
        if seat.is_empty() {
            return Err(DirectorError::NoSeat);
        }
        if seat != self.seat {
            *self = Self::new(self.rules);
            seat.clone_into(&mut self.seat);
        }
        Ok(())
    }

    /// Switches the director on or off. Either way no shot is held: switched on, its first
    /// shot is a cut, to what waits or to the base.
    ///
    /// # Errors
    ///
    /// [`DirectorError::NoSeat`] when switched on before a seat was told; it stays off.
    pub fn switch(&mut self, on: bool) -> Result<(), DirectorError> {
        if on && self.seat.is_empty() {
            return Err(DirectorError::NoSeat);
        }
        self.on = on;
        self.scene = None;
        Ok(())
    }

    /// Whether the director is on.
    #[must_use]
    pub const fn on(&self) -> bool {
        self.on
    }

    /// The feed's rows came at `now_us`: each told at a place, of a kind the rules list, is a
    /// sight. A Ledger memo is told at no place and is never one.
    pub fn rows(&mut self, now_us: u64, rows: &[EventRow]) {
        for row in rows {
            let Some(at) = row.at else {
                continue;
            };
            if row.speaker == Speaker::Ledger {
                continue;
            }
            if let Some(priority) = self.event_priority(&row.kind) {
                self.sight(at, priority, now_us);
            }
        }
        self.prune(now_us);
    }

    /// A complete view came at `now_us`: a unit of another seat not in sight within the
    /// freshness span, another seat's shell not in the last complete view, and a hit-point
    /// drop since the last complete view that held the entity, are sights. The first complete
    /// view after the seat is told is only remembered, and nothing is read before a seat is. A
    /// commander's work by hand is a sight in every complete view that tells it, the first too.
    pub fn view(&mut self, now_us: u64, entities: &[Entity]) {
        if self.seat.is_empty() {
            return;
        }
        let mut found: Vec<([i32; 3], Sight)> = Vec::new();
        for entity in entities {
            let hp = entity.hp.map(|health| health.hp);
            let before = self.seen.get(&entity.id).copied();
            let theirs = !entity.owner.is_empty() && entity.owner != self.seat;
            if let Some(work) = &entity.tampering.hand_work {
                found.push((work.at, Sight::Work));
            }
            if self.primed {
                let fresh = before.is_some_and(|seen| {
                    !waited_at_least(now_us, seen.seen_us, self.rules.fresh_us)
                });
                match entity.kind {
                    EntityKind::Shell if theirs && before.is_none() => {
                        found.push((entity.at, Sight::Shell));
                    }
                    EntityKind::Unit if theirs && !fresh => {
                        found.push((entity.at, Sight::Enemy));
                    }
                    _ => {}
                }
                if let (Some(now), Some(Seen { hp: Some(was), .. })) = (hp, before)
                    && now < was
                {
                    found.push((entity.at, Sight::Hurt));
                }
            }
            self.seen.insert(
                entity.id.clone(),
                Seen {
                    hp,
                    seen_us: now_us,
                },
            );
        }
        self.primed = true;
        for (at, sight) in found {
            let priority = self.priority(sight);
            self.sight(at, priority, now_us);
        }
        self.prune(now_us);
    }

    /// The shot to take at `now_us`, or `None` to keep the one on screen. `home` is the voxel
    /// of the seat's own base as the view shows it, where a quiet spell drifts; `None` where
    /// the view shows none.
    pub fn shot(&mut self, now_us: u64, home: Option<[i32; 3]>) -> Option<Shot> {
        if !self.on {
            return None;
        }
        self.prune(now_us);
        let best = self
            .waiting
            .iter()
            .copied()
            .max_by_key(|waiting| (waiting.priority, waiting.arrived_us));
        let Some(scene) = self.scene else {
            // Switched on: what waits, or the base.
            return match (best, home) {
                (Some(best), _) => Some(self.take_sight(best, now_us)),
                (None, Some(home)) => Some(self.take(home, 0, true, now_us)),
                (None, None) => None,
            };
        };
        if scene.drift {
            // Any sight replaces the drift at once; a base that moved is followed after a hold.
            return match (best, home) {
                (Some(best), _) => Some(self.take_sight(best, now_us)),
                (None, Some(home))
                    if home != scene.at
                        && waited_at_least(now_us, scene.taken_us, self.rules.hold_us) =>
                {
                    Some(self.take(home, 0, true, now_us))
                }
                _ => None,
            };
        }
        if !waited_at_least(now_us, scene.taken_us, self.rules.hold_us) {
            return None;
        }
        let stale = waited_at_least(now_us, scene.refreshed_us, self.rules.fresh_us);
        match (best, home) {
            (Some(best), _) if stale || best.priority > scene.priority => {
                Some(self.take_sight(best, now_us))
            }
            (None, Some(home)) if stale && self.quiet(now_us) => {
                Some(self.take(home, 0, true, now_us))
            }
            _ => None,
        }
    }

    /// The seat's own base in `entities`, a view's: its beacon with the first name (`b_00`,
    /// its core, while it stands; names compared by length first, so `b_100` follows
    /// `b_99`), or with no beacon its commander; `None` when the view shows neither.
    #[must_use]
    pub fn home(&self, entities: &[Entity]) -> Option<[i32; 3]> {
        let mut beacon: Option<&Entity> = None;
        let mut commander: Option<&Entity> = None;
        for entity in entities.iter().filter(|entity| entity.owner == self.seat) {
            match entity.kind {
                EntityKind::Beacon
                    if beacon.is_none_or(|first| {
                        (entity.id.len(), &entity.id) < (first.id.len(), &first.id)
                    }) =>
                {
                    beacon = Some(entity);
                }
                EntityKind::Unit if entity.subtype == "commander" => commander = Some(entity),
                _ => {}
            }
        }
        beacon.or(commander).map(|entity| entity.at)
    }

    /// Takes the waiting sight `best`, with every sight waiting in its scene: the scene's
    /// priority is the highest among them.
    fn take_sight(&mut self, best: Waiting, now_us: u64) -> Shot {
        let within = self.rules.scene_within;
        let mut priority = best.priority;
        self.waiting.retain(|waiting| {
            let joined = near(waiting.at, best.at, within);
            if joined {
                priority = priority.max(waiting.priority);
            }
            !joined
        });
        self.take(best.at, priority, false, now_us)
    }

    /// Takes the shot at `at` at `now_us`: a cut when nothing is on screen or the shot on
    /// screen is farther than a glide reaches.
    fn take(&mut self, at: [i32; 3], priority: u8, drift: bool, now_us: u64) -> Shot {
        let cut = match self.scene {
            Some(scene) => !near(scene.at, at, self.rules.glide_within),
            None => true,
        };
        self.scene = Some(Scene {
            at,
            priority,
            weighed_us: now_us,
            drift,
            taken_us: now_us,
            refreshed_us: now_us,
        });
        Shot { at, cut, drift }
    }

    /// A sight at `at` of `priority` came at `now_us`: it freshens the scene on screen when it
    /// is in it, and otherwise waits. The scene weighs as much as its weightiest sight while
    /// that one is fresh, and then as much as the next told: what goes on being told (a
    /// commander at work) keeps the shot at its own weight and not at a past blow's.
    fn sight(&mut self, at: [i32; 3], priority: u8, now_us: u64) {
        self.last_sight_us = Some(now_us);
        let fresh_us = self.rules.fresh_us;
        if let Some(scene) = self.scene.as_mut()
            && !scene.drift
            && near(scene.at, at, self.rules.scene_within)
        {
            scene.refreshed_us = now_us;
            if priority >= scene.priority || waited_at_least(now_us, scene.weighed_us, fresh_us) {
                scene.priority = priority;
                scene.weighed_us = now_us;
            }
            return;
        }
        // The same sight told again while it waits is the same sight, come later.
        if let Some(waiting) = self
            .waiting
            .iter_mut()
            .find(|waiting| waiting.at == at && waiting.priority == priority)
        {
            waiting.arrived_us = now_us;
            return;
        }
        if self.waiting.len() >= self.rules.max_waiting
            && let Some(weakest) = self
                .waiting
                .iter()
                .enumerate()
                .min_by_key(|(_, waiting)| (waiting.priority, waiting.arrived_us))
                .map(|(index, _)| index)
        {
            self.waiting.remove(weakest);
        }
        self.waiting.push(Waiting {
            at,
            priority,
            arrived_us: now_us,
        });
    }

    /// Drops what waits and what was seen once it is no longer fresh at `now_us`.
    fn prune(&mut self, now_us: u64) {
        let fresh_us = self.rules.fresh_us;
        self.waiting
            .retain(|waiting| !waited_at_least(now_us, waiting.arrived_us, fresh_us));
        self.seen
            .retain(|_, seen| !waited_at_least(now_us, seen.seen_us, fresh_us));
    }

    /// Whether nothing worth a look has come for the quiet span by `now_us`.
    fn quiet(&self, now_us: u64) -> bool {
        match self.last_sight_us {
            Some(last) => waited_at_least(now_us, last, self.rules.quiet_us),
            None => true,
        }
    }

    /// The rules' priority for a feed row of `kind`, or `None` for a kind they do not list.
    fn event_priority(&self, kind: &str) -> Option<u8> {
        self.rules
            .events
            .iter()
            .find(|(listed, _)| *listed == kind)
            .map(|(_, priority)| *priority)
    }

    /// The rules' priority for `sight`.
    const fn priority(&self, sight: Sight) -> u8 {
        match sight {
            Sight::Enemy => self.rules.enemy,
            Sight::Shell => self.rules.shell,
            Sight::Hurt => self.rules.hurt,
            Sight::Work => self.rules.work,
        }
    }
}

/// Whether `a` and `b` are within `reach` voxels of each other across the ground. Wide
/// enough that no pair of `i32` columns overflows it.
fn near(a: [i32; 3], b: [i32; 3], reach: i32) -> bool {
    let [ax, ay, _] = a;
    let [bx, by, _] = b;
    let dx = i128::from(ax) - i128::from(bx);
    let dy = i128::from(ay) - i128::from(by);
    let reach = i128::from(reach);
    dx * dx + dy * dy <= reach * reach
}

#[cfg(test)]
mod tests {
    use super::{Director, DirectorError, RULES, Shot};
    use crate::rig::{EventRow, Speaker};
    use crate::view::{Entity, EntityKind, Health};
    use std::num::NonZeroU32;

    const SEAT: &str = "seat.0";
    const THEM: &str = "seat.1";
    const HOME: [i32; 3] = [100, 100, 10];
    const HOLD: u64 = RULES.hold_us;
    const FRESH: u64 = RULES.fresh_us;
    const QUIET: u64 = RULES.quiet_us;

    fn row(kind: &str, at: Option<[i32; 3]>) -> EventRow {
        EventRow {
            caption: None,
            clock: "0:01".to_owned(),
            kind: kind.to_owned(),
            text: String::new(),
            speaker: Speaker::Event,
            at,
        }
    }

    fn entity(id: &str, kind: EntityKind, owner: &str, at: [i32; 3], hp: Option<u32>) -> Entity {
        Entity {
            id: id.to_owned(),
            kind,
            subtype: String::new(),
            owner: owner.to_owned(),
            at,
            hp: hp.map(|hp| Health {
                hp,
                max_hp: NonZeroU32::new(100).expect("not zero"),
            }),
            heading: None,
            ring: None,
            arc: None,
            danger: None,
            look: None,
            title: String::new(),
            building: false,
            holdfast: None,
            cable: None,
            marked_by: Vec::new(),
            guarantors: Vec::new(),
            study: None,
            line: None,
            tampering: crate::view::Tampering::default(),
            fired: false,
            news: crate::view::News::default(),
        }
    }

    fn told() -> Director {
        let mut director = Director::default();
        director.set_seat(SEAT).expect("a seat");
        director
    }

    /// A director switched on that has cut to the base at 0.
    fn on() -> Director {
        let mut director = told();
        director.switch(true).expect("on");
        assert!(director.shot(0, Some(HOME)).is_some_and(|shot| shot.drift));
        director
    }

    /// Seat 0's commander beside `place`, at work there by hand while `working`.
    fn worker(place: [i32; 3], working: bool) -> Entity {
        let mut commander = entity("u_0", EntityKind::Unit, SEAT, [304, 300, 10], None);
        commander.tampering.hand_work = working.then(|| crate::view::HandWork {
            stake: "e_01".to_owned(),
            at: place,
            working: true,
            left_ms: 8_000,
            title: "Stripping a Sentry".to_owned(),
        });
        commander
    }

    /// A commander's work by hand takes the shot where the work is and keeps it, view after
    /// view, against another sight; once it is over the scene falls stale.
    #[test]
    fn a_commanders_work_by_hand_keeps_the_shot_while_it_lasts() {
        let place = [300, 300, 10];
        let elsewhere = [600, 600, 10];
        let mut director = on();
        let mut now = HOLD;
        director.view(now, &[worker(place, true)]);
        assert_eq!(
            director.shot(now, Some(HOME)).map(|shot| shot.at),
            Some(place)
        );
        for _ in 0..4 {
            now = now.saturating_add(HOLD);
            director.view(now, &[worker(place, true)]);
            director.rows(now, &[row("unit_destroyed", Some(elsewhere))]);
            assert_eq!(director.shot(now, Some(HOME)), None, "held at {now}");
        }
        now = now.saturating_add(FRESH).saturating_add(HOLD);
        director.view(now, &[worker(place, false)]);
        director.rows(now, &[row("unit_destroyed", Some(elsewhere))]);
        assert_eq!(
            director.shot(now, Some(HOME)).map(|shot| shot.at),
            Some(elsewhere),
            "the work is over"
        );
    }

    /// A blow beside the work weighs on the shot only while it is fresh: after that a sight
    /// weightier than the work takes the camera from it, though the work is still told.
    #[test]
    fn a_past_blow_does_not_hold_the_shot_on_the_work() {
        let place = [300, 300, 10];
        let elsewhere = [600, 600, 10];
        let mut director = on();
        let mut now = HOLD;
        director.view(now, &[worker(place, true)]);
        assert!(director.shot(now, Some(HOME)).is_some());
        director.rows(now, &[row("beacon_destroyed", Some(place))]);
        now = now.saturating_add(HOLD);
        director.view(now, &[worker(place, true)]);
        director.rows(now, &[row("structure_destroyed", Some(elsewhere))]);
        assert_eq!(director.shot(now, Some(HOME)), None, "the blow is fresh");
        now = now.saturating_add(FRESH);
        director.view(now, &[worker(place, true)]);
        director.rows(now, &[row("structure_destroyed", Some(elsewhere))]);
        assert_eq!(
            director.shot(now, Some(HOME)).map(|shot| shot.at),
            Some(elsewhere)
        );
    }

    /// Work told view after view while another scene holds waits as one sight.
    #[test]
    fn work_by_hand_waits_as_one_sight() {
        let mut director = on();
        director.rows(HOLD, &[row("beacon_destroyed", Some([600, 600, 10]))]);
        assert!(director.shot(HOLD, Some(HOME)).is_some());
        for more in 1..60 {
            director.view(HOLD.saturating_add(more), &[worker([300, 300, 10], true)]);
        }
        assert_eq!(director.waiting.len(), 1);
    }

    #[test]
    fn with_no_seat_it_refuses_to_switch_on() {
        let mut director = Director::default();
        assert_eq!(director.switch(true), Err(DirectorError::NoSeat));
        assert_eq!(director.set_seat(""), Err(DirectorError::NoSeat));
        assert!(!director.on());
    }

    #[test]
    fn off_it_takes_no_shot() {
        let mut director = told();
        director.rows(0, &[row("unit_destroyed", Some([1, 2, 3]))]);
        assert_eq!(director.shot(0, Some(HOME)), None);
    }

    #[test]
    fn switched_on_it_cuts_to_the_base_and_drifts_once() {
        let mut director = told();
        director.switch(true).expect("on");
        assert_eq!(
            director.shot(0, Some(HOME)),
            Some(Shot {
                at: HOME,
                cut: true,
                drift: true
            })
        );
        assert_eq!(director.shot(QUIET, Some(HOME)), None, "not taken again");
        let moved = [130, 100, 10];
        assert_eq!(
            director
                .shot(QUIET, Some(moved))
                .map(|shot| (shot.at, shot.cut)),
            Some((moved, false)),
            "a base that moved is followed, by a glide"
        );
    }

    #[test]
    fn a_sight_heard_while_off_is_shown_when_switched_on() {
        let mut director = told();
        director.rows(0, &[row("unit_destroyed", Some([300, 300, 10]))]);
        director.switch(true).expect("on");
        assert_eq!(
            director.shot(1, Some(HOME)).map(|shot| shot.at),
            Some([300, 300, 10])
        );
    }

    #[test]
    fn a_placed_row_of_a_listed_kind_is_a_sight_and_others_are_not() {
        let mut director = on();
        let mut memo = row("killing_shot", Some([5, 5, 5]));
        memo.speaker = Speaker::Ledger;
        director.rows(
            1,
            &[
                row("unit_destroyed", None),
                row("ore_delivered", Some([5, 5, 5])),
                memo,
            ],
        );
        assert_eq!(director.shot(HOLD, Some(HOME)), None, "nothing to look at");
        director.rows(2, &[row("killing_shot", Some([120, 110, 10]))]);
        let shot = director.shot(2, Some(HOME)).expect("the killing shot");
        assert_eq!(shot.at, [120, 110, 10]);
        assert!(!shot.cut, "near the base: a glide");
        assert!(!shot.drift);
    }

    #[test]
    fn a_sight_replaces_the_drift_at_once_and_a_far_one_is_a_cut() {
        let mut director = on();
        director.rows(1, &[row("unit_destroyed", Some([400, 400, 10]))]);
        let shot = director.shot(1, Some(HOME)).expect("at once");
        assert!(shot.cut, "far from the base: a cut");
    }

    #[test]
    fn a_shot_is_held_before_another_takes_its_place() {
        let mut director = on();
        director.rows(1, &[row("unit_fabricated", Some([300, 300, 10]))]);
        let _ = director.shot(1, Some(HOME)).expect("the first sight");
        director.rows(2, &[row("beacon_destroyed", Some([500, 500, 10]))]);
        assert_eq!(director.shot(2, Some(HOME)), None, "held");
        assert_eq!(
            director
                .shot(HOLD.saturating_add(1), Some(HOME))
                .map(|shot| shot.at),
            Some([500, 500, 10]),
            "higher, once held"
        );
    }

    #[test]
    fn two_scenes_of_equal_weight_do_not_pull_it_back_and_forth() {
        let mut director = on();
        let a = [300, 300, 10];
        let b = [600, 600, 10];
        director.rows(1, &[row("unit_destroyed", Some(a))]);
        assert_eq!(director.shot(1, Some(HOME)).map(|shot| shot.at), Some(a));
        // Fights at both, each sight at A within its scene: A stays fresh and B waits.
        let mut now: u64 = 1;
        for _ in 0..4 {
            now = now.saturating_add(HOLD);
            director.rows(
                now,
                &[
                    row("unit_destroyed", Some([320, 300, 10])),
                    row("unit_destroyed", Some(b)),
                ],
            );
            assert_eq!(director.shot(now, Some(HOME)), None, "A holds at {now}");
        }
        // A falls quiet: once it is stale, B takes over.
        let later = now.saturating_add(FRESH);
        director.rows(later, &[row("unit_destroyed", Some(b))]);
        assert_eq!(
            director.shot(later, Some(HOME)).map(|shot| shot.at),
            Some(b)
        );
    }

    #[test]
    fn the_highest_priority_wins_and_the_latest_breaks_a_tie() {
        let mut director = on();
        director.rows(
            10,
            &[
                row("unit_fabricated", Some([110, 300, 10])),
                row("beacon_destroyed", Some([300, 100, 10])),
                row("unit_destroyed", Some([500, 100, 10])),
            ],
        );
        director.rows(20, &[row("beacon_destroyed", Some([700, 100, 10]))]);
        assert_eq!(
            director.shot(20, Some(HOME)).map(|shot| shot.at),
            Some([700, 100, 10])
        );
    }

    #[test]
    fn a_stale_scene_with_nothing_waiting_drifts_home_once_quiet() {
        let mut director = on();
        director.rows(1, &[row("unit_destroyed", Some([300, 300, 10]))]);
        let _ = director.shot(1, Some(HOME)).expect("the sight");
        assert_eq!(
            director.shot(FRESH.saturating_add(1), Some(HOME)),
            None,
            "stale, not yet quiet"
        );
        let shot = director
            .shot(QUIET.saturating_add(1), Some(HOME))
            .expect("the drift");
        assert!(shot.drift);
        assert_eq!(shot.at, HOME);
    }

    #[test]
    fn the_view_tells_an_enemy_coming_into_sight_their_shell_and_a_hurt() {
        let mut director = on();
        let own = entity("u_own", EntityKind::Unit, SEAT, [101, 100, 10], Some(50));
        let built = entity("u_new", EntityKind::Unit, SEAT, [102, 100, 10], Some(50));
        let mine = entity("s_mine", EntityKind::Shell, SEAT, [103, 100, 30], None);
        let scout = entity("u_e", EntityKind::Unit, THEM, [300, 300, 10], Some(50));
        director.view(1, &[own, scout.clone()]);
        assert_eq!(
            director.shot(1, Some(HOME)),
            None,
            "the first view is what is there"
        );
        // An own unit made, an own shell, a repair: no sight.
        let repaired = entity("u_own", EntityKind::Unit, SEAT, [101, 100, 10], Some(60));
        director.view(2, &[repaired.clone(), built.clone(), mine, scout.clone()]);
        assert_eq!(director.shot(2, Some(HOME)), None, "nothing came");
        // The scout leaves sight and is back within the freshness span: no sight.
        director.view(3, &[repaired.clone(), built.clone()]);
        director.view(4, &[repaired, built.clone(), scout.clone()]);
        assert_eq!(
            director.shot(4, Some(HOME)),
            None,
            "a flicker at the edge of sight"
        );
        // A raider, their shell and a hurt.
        let raider = entity("u_r", EntityKind::Unit, THEM, [400, 100, 10], Some(50));
        let theirs = entity("s_t", EntityKind::Shell, THEM, [110, 120, 30], None);
        let hurt = entity("u_own", EntityKind::Unit, SEAT, [101, 100, 10], Some(40));
        director.view(5, &[hurt, built, scout, raider, theirs]);
        assert_eq!(
            director.shot(5, Some(HOME)).map(|shot| shot.at),
            Some([400, 100, 10]),
            "the raider outranks the hurt and the shell"
        );
    }

    #[test]
    fn what_waits_is_bounded_and_the_weakest_goes_first() {
        let mut director = told();
        let room = u64::try_from(RULES.max_waiting).expect("small");
        for step in 0..=room {
            let x = i32::try_from(step).expect("small").saturating_mul(100);
            let kind = if step == 0 {
                "beacon_destroyed"
            } else {
                "unit_fabricated"
            };
            director.rows(step, &[row(kind, Some([x, 0, 10]))]);
        }
        assert_eq!(director.waiting.len(), RULES.max_waiting);
        director.switch(true).expect("on");
        assert_eq!(
            director.shot(room, Some(HOME)).map(|shot| shot.at),
            Some([0, 0, 10]),
            "the strongest was kept"
        );
    }

    #[test]
    fn home_is_the_first_beacon_by_name_else_the_commander() {
        let director = told();
        let mut commander = entity("u_c", EntityKind::Unit, SEAT, [9, 9, 9], None);
        commander.subtype = "commander".to_owned();
        let b100 = entity("b_100", EntityKind::Beacon, SEAT, [1, 1, 1], None);
        let b99 = entity("b_99", EntityKind::Beacon, SEAT, [2, 2, 2], None);
        let theirs = entity("e_00", EntityKind::Beacon, THEM, [3, 3, 3], None);
        assert_eq!(
            director.home(&[commander.clone(), b100, b99, theirs.clone()]),
            Some([2, 2, 2])
        );
        assert_eq!(director.home(&[commander, theirs.clone()]), Some([9, 9, 9]));
        assert_eq!(director.home(&[theirs]), None);
    }
}
