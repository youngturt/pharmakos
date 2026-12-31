// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the match sounds like where (the watch pass's W3, decisions-log item 282): the cues a
//! watched match plays, each a sound of [`crate::synth::BANK`] at a voxel.
//!
//! **It decides nothing about the game** (AGENTS.md section 3 rule 4, which names it). It hears
//! only what the gateway sent this seat's connection, as the view does: the feed's rows at the
//! place the feed told (`gp.api.v1.Event.at`, told only where this seat may know it,
//! decisions-log item 279), a gun firing where this seat saw it fire (the gateway's `fired`,
//! decisions-log item 289), and, between two complete views of an asset, a hit-point drop (a hit)
//! and a structure going up. A row told at no place is not heard: a sound is always somewhere, and a
//! shot is heard at the gun that fired, which the seat was sent. `godot/scripts/sound.gd` plays the cues in 3D, so a
//! far one is quiet and the camera is the listener.
//!
//! **It plays only what is happening now.** A row told later than it was seen
//! ([`EventRow::late`]) is not heard, nor a hit on a thing out of touch or a structure going up
//! there, which the view draws at its last report; news brought home is one [`KNOCK`] at the Stake
//! it was told at, whatever it tells (M7's `sense4-news`). Gunfire that nobody sees is one [`THUD`]
//! as it begins to be heard, from the middle of the patch the gateway sent (M8's `ears5`), and none
//! for what was last heard over ten seconds before, which the gateway no longer marks as heard now.
//! It hears while the match is in a Push and is not
//! skipping; otherwise it still remembers what it is sent, so nothing it missed is played later
//! as a burst. A row heard once in a Push is never heard again (a feed read again from its start
//! after a refusal sends the same rows), a structure going up is heard once in a match, and after
//! a keyframe (a reconnect, a new phase) the next complete view is only remembered.
//!
//! **Its rules are data**: [`EVENT_SOUNDS`] (which feed kind sounds as what; `tests/feed_kinds.rs`
//! holds each kind to the sim's event names) and [`VOICES`] (how many of each sound may play at
//! once, the pooled players of section 2.7, item 3). The sounds are named for how they sound,
//! never for the game's words. Cues wait in a queue the client drains each frame; past
//! [`MAX_QUEUED`] the oldest goes. Every cue not queued is counted under its reason.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::heard::{HeardPatch, begun};
use crate::homecoming::Homecoming;
use crate::once::Once;
use crate::rig::{EventRow, Speaker};
use crate::view::{Entity, EntityKind, News};

/// Which feed kind sounds as which sound, each placed where the sim tells it: a kind not listed
/// is not heard. A gun's shots are the view's to hear, every one this seat saw (`ViewEntity.fired`), so
/// `fired_on_card` and `returned_fire` are not listed.
///
/// PLACEHOLDER: which events are heard, and as what — OWNER, at the watch pass's demo.
pub const EVENT_SOUNDS: &[(&str, &str)] = &[
    ("shell_landed", "blast"),
    ("charge_detonated", "blast"),
    ("region_collapsed", "blast"),
    ("unit_destroyed", "kill"),
    ("structure_destroyed", "kill"),
    ("beacon_destroyed", "kill"),
    ("commander_died", "kill"),
    ("structure_completed", "chime"),
    ("beacon_placed", "thunk"),
    ("cable_laid", "zap"),
    ("cable_cut", "zap"),
    // PLACEHOLDER: the Sensor Spire's pulse's sound — OWNER, at S6.
    ("sensor_spire_pulsed", "swell"),
];

/// How many of each sound may play at once: the client pools that many players of it.
///
/// PLACEHOLDER: the sounds' voices — OWNER, at the watch pass's demo.
pub const VOICES: &[(&str, usize)] = &[
    ("shot", 6),
    ("hit", 6),
    ("blast", 4),
    ("kill", 3),
    ("hammer", 3),
    ("chime", 2),
    ("thunk", 2),
    ("zap", 2),
    ("knock", 2),
    ("swell", 2),
    (THUD, 2),
];

/// The sound of gunfire heard far off (M8's `ears5`): dull and low, unlike the `shot` of a gun in
/// sight.
pub const THUD: &str = "thud";

/// The sound of news brought home, at the Stake it was told at.
pub const KNOCK: &str = "knock";

/// The most cues that wait for the client; past it the oldest is dropped and counted.
///
/// PLACEHOLDER: the cue queue's length — OWNER, at the watch pass's demo.
pub const MAX_QUEUED: usize = 64;

/// One sound to play somewhere.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cue {
    /// The sound's name, one of [`crate::synth::BANK`]'s.
    pub sound: &'static str,
    /// The voxel it comes from, in the sim's axes, as sent.
    pub at: [i32; 3],
}

/// Cues not queued, or that left the queue unplayed, by reason.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Unheard {
    /// The same sound at the same voxel already waited.
    pub merged: usize,
    /// The queue was full: the oldest cue went.
    pub dropped: usize,
    /// The client held no ground where it was to be played.
    pub no_ground: usize,
}

/// What the last complete view showed of one entity.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Seen {
    kind: EntityKind,
    hp: Option<u32>,
    /// Whether the view drew it at its last report.
    out_of_touch: bool,
}

/// A feed row as heard: its kind, its place and its time, as sent.
type RowKey = (String, [i32; 3], u64);

/// The cues waiting for the client, and what the ear remembers.
#[derive(Clone, Debug, Default)]
pub struct Ear {
    queue: VecDeque<Cue>,
    unheard: Unheard,
    /// The entities of the last complete view, by id, or `None` when the next complete view is
    /// only to be remembered.
    seen: Option<BTreeMap<String, Seen>>,
    /// The patches of the last complete view, or `None` as `seen` is, and until a Push's first view:
    /// no time passes in a Lull, so that view still marks the last Push's gunfire as heard now.
    heard: Option<Vec<HeardPatch>>,
    /// The structures going up already heard in this match, by id.
    heard_ids: BTreeSet<String>,
    /// The rows heard in this Push.
    rows_heard: Once<RowKey>,
}

impl Ear {
    /// The feed's rows came: each told at a place, of a kind [`EVENT_SOUNDS`] lists, and not
    /// heard before in this Push, is a cue when `hearing`; otherwise it is only remembered. A
    /// Ledger memo is never one, nor a row told late.
    pub fn rows(&mut self, rows: &[EventRow], hearing: bool) {
        for row in rows {
            let Some(at) = row.at else {
                continue;
            };
            if row.speaker == Speaker::Ledger || row.late {
                continue;
            }
            let Some((_, sound)) = EVENT_SOUNDS.iter().find(|(kind, _)| *kind == row.kind) else {
                continue;
            };
            let key = (row.kind.clone(), at, row.at_ms);
            if self.rows_heard.take(key) && hearing {
                self.cue(sound, at);
            }
        }
    }

    /// News came home: one [`KNOCK`] at each homecoming's Stake.
    pub fn homecomings(&mut self, homecomings: &[Homecoming]) {
        for home in homecomings {
            self.cue(KNOCK, home.stake);
        }
    }

    /// A complete view came. When `hearing`: a gun the gateway says fired is a `shot`, at the
    /// gun, the gateway having said it only where this seat saw it fire, a gun just come into
    /// sight included; on an entity of the same kind as in the last complete view, a hit-point
    /// drop is a `hit`; and a structure going up not heard
    /// before in this match is a `hammer`; neither where a view drew the thing at its last report.
    /// Whether hearing or not, the view is remembered; after
    /// [`Ear::rebase`] it is only remembered.
    pub fn view(&mut self, entities: &[Entity], hearing: bool) {
        let mut now = BTreeMap::new();
        let mut found: Vec<(&'static str, [i32; 3])> = Vec::new();
        let compare = hearing && self.seen.is_some();
        for entity in entities {
            let seen = Seen {
                kind: entity.kind,
                hp: entity.hp.map(|health| health.hp),
                out_of_touch: matches!(entity.news, News::LastReport(_)),
            };
            let was = self
                .seen
                .as_ref()
                .and_then(|before| before.get(&entity.id))
                .filter(|was| was.kind == entity.kind)
                .copied();
            let going_up = entity.kind == EntityKind::Structure && entity.building;
            if going_up && self.heard_ids.insert(entity.id.clone()) && compare && !seen.out_of_touch
            {
                found.push(("hammer", entity.at));
            }
            if compare && entity.fired {
                found.push(("shot", entity.at));
            }
            if compare
                && let (
                    Some(hp),
                    Some(Seen {
                        hp: Some(before),
                        out_of_touch: false,
                        ..
                    }),
                ) = (seen.hp, was)
                && !seen.out_of_touch
                && hp < before
            {
                found.push(("hit", entity.at));
            }
            now.insert(entity.id.clone(), seen);
        }
        self.seen = Some(now);
        for (sound, at) in found {
            self.cue(sound, at);
        }
    }

    /// What a complete view of a Push says was heard, on a map `extent` columns along x and y, `ground`
    /// saying how high the ground of a column stands: when `hearing`, one [`THUD`] for each patch
    /// that begins to be heard now ([`begun`]). One over no ground this client holds is counted.
    /// Whether hearing or not, the rows are remembered; after [`Ear::rebase`] they only are.
    pub fn gunfire(
        &mut self,
        rows: &[HeardPatch],
        extent: [u32; 2],
        ground: impl Fn(i32, i32) -> Option<i32>,
        hearing: bool,
    ) {
        let Some(before) = self.heard.replace(rows.to_vec()).filter(|_| hearing) else {
            return;
        };
        for row in begun(&before, rows) {
            let [x, y] = row.middle(extent);
            match ground(x, y) {
                Some(z) => self.cue(THUD, [x, y, z]),
                None => self.unheard.no_ground = self.unheard.no_ground.saturating_add(1),
            }
        }
    }

    /// A keyframe began: the next complete view is only remembered, so what changed while the
    /// client was not looking is not heard at once.
    pub fn rebase(&mut self) {
        self.seen = None;
        self.heard = None;
    }

    /// A complete view of no Push came: the next Push's first is only remembered.
    pub fn gunfire_over(&mut self) {
        self.heard = None;
    }

    /// A Push began: the rows heard are forgotten, so a row of this Push is heard once, and so is the
    /// last Push's gunfire ([`Ear::gunfire_over`]).
    pub fn push_began(&mut self) {
        self.rows_heard.clear();
        self.gunfire_over();
    }

    /// A new match: everything is forgotten but the counts.
    pub fn forget(&mut self) {
        *self = Self {
            unheard: self.unheard,
            ..Self::default()
        };
    }

    /// The cues waiting, oldest first, and the queue emptied.
    pub fn drain(&mut self) -> Vec<Cue> {
        self.queue.drain(..).collect()
    }

    /// The cues not queued, by reason, since the ear was made.
    #[must_use]
    pub const fn unheard(&self) -> Unheard {
        self.unheard
    }

    /// Queues `sound` at `at`, unless the same sound at the same voxel already waits; past
    /// [`MAX_QUEUED`] the oldest goes. Either is counted.
    fn cue(&mut self, sound: &'static str, at: [i32; 3]) {
        let cue = Cue { sound, at };
        if self.queue.contains(&cue) {
            self.unheard.merged = self.unheard.merged.saturating_add(1);
            return;
        }
        if self.queue.len() >= MAX_QUEUED && self.queue.pop_front().is_some() {
            self.unheard.dropped = self.unheard.dropped.saturating_add(1);
        }
        self.queue.push_back(cue);
    }
}

/// How many of `sound` may play at once, or `None` for a sound [`VOICES`] does not list.
#[must_use]
pub fn voices(sound: &str) -> Option<usize> {
    VOICES
        .iter()
        .find(|(name, _)| *name == sound)
        .map(|(_, voices)| *voices)
}

#[cfg(test)]
mod tests {
    use super::{EVENT_SOUNDS, Ear, KNOCK, MAX_QUEUED, THUD, VOICES, voices};
    use crate::heard::{HeardPatch, Kind, Patch, Strength};
    use crate::homecoming::Homecoming;
    use crate::pacer::clock_text;
    use crate::rig::{EventRow, Speaker};
    use crate::synth;
    use crate::view::{AgeStep, Entity, EntityKind, Health, LastReport, News};
    use std::num::NonZeroU32;

    fn row(kind: &str, at: Option<[i32; 3]>, at_ms: u64) -> EventRow {
        EventRow {
            caption: None,
            clock: clock_text(at_ms),
            at_ms,
            kind: kind.to_owned(),
            text: String::new(),
            speaker: Speaker::Event,
            at,
            late: false,
            told_at: None,
        }
    }

    fn entity(id: &str, kind: EntityKind, at: [i32; 3], hp: Option<u32>, building: bool) -> Entity {
        Entity {
            id: id.to_owned(),
            kind,
            subtype: String::new(),
            owner: "seat.1".to_owned(),
            at,
            hp: hp.map(|hp| Health {
                hp,
                max_hp: NonZeroU32::new(100).expect("not zero"),
            }),
            heading: None,
            ring: None,
            arc: None,
            danger: None,
            pulse_reach: None,
            look: None,
            title: String::new(),
            building,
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

    /// Gunfire the seat was told of, heard now from `squares` of the map's lowest rows.
    fn now(squares: &[usize]) -> HeardPatch {
        let mut bytes = [0_u8; 32];
        for square in squares {
            *bytes.get_mut(square >> 3).expect("on the map") |= 1 << (square & 7);
        }
        HeardPatch {
            kind: Kind::Gunfire,
            patch: Patch::of_wire(&bytes).expect("a patch"),
            strength: Strength::Faint,
            step: AgeStep::Fresh,
            now: true,
            unreported: false,
        }
    }

    fn sounds(ear: &mut Ear) -> Vec<(&'static str, [i32; 3])> {
        let mut cues: Vec<_> = ear.drain().iter().map(|cue| (cue.sound, cue.at)).collect();
        cues.sort_unstable();
        cues
    }

    #[test]
    fn every_sound_named_is_made_and_pooled() {
        for (_, sound) in EVENT_SOUNDS {
            assert!(synth::recipe(sound).is_some(), "{sound} has no recipe");
        }
        for recipe in synth::BANK {
            assert!(
                voices(recipe.name).is_some_and(|voices| voices > 0),
                "{} has no voices",
                recipe.name
            );
        }
        assert!(synth::recipe(KNOCK).is_some() && synth::recipe(THUD).is_some());
        assert_eq!(VOICES.len(), synth::BANK.len(), "a pool for every sound");
    }

    /// What is told late is not heard as it happened: it knocks once at the Stake it came to, if it
    /// came to one.
    #[test]
    fn a_late_line_plays_no_live_sound() {
        let mut ear = Ear::default();
        for (kind, _) in EVENT_SOUNDS {
            let mut late = row(kind, Some([5, 6, 7]), 2_000);
            late.late = true;
            ear.rows(std::slice::from_ref(&late), true);
            late.told_at = Some([1, 2, 3]);
            ear.rows(&[late], true);
        }
        assert!(ear.drain().is_empty(), "nothing is happening");
        ear.homecomings(&[Homecoming {
            stake: [1, 2, 3],
            place: Some([5, 6, 7]),
            rank: None,
        }]);
        assert_eq!(sounds(&mut ear), vec![(KNOCK, [1, 2, 3])]);
    }

    /// A thing drawn at its last report: what it lost, or what went up there, was before it was
    /// told of.
    #[test]
    fn what_a_last_report_tells_is_not_heard() {
        let mut ear = Ear::default();
        let out = |mut one: Entity| {
            one.news = News::LastReport(LastReport {
                age_ms: NonZeroU32::new(9_000).expect("not zero"),
                step: AgeStep::Fresh,
            });
            one
        };
        let post = |hp, building| entity("n", EntityKind::Structure, [3, 3, 9], Some(hp), building);
        ear.view(&[post(60, false)], true);
        ear.view(&[out(post(50, true))], true);
        ear.view(&[out(post(40, true))], true);
        ear.view(&[post(30, true)], true);
        assert!(ear.drain().is_empty(), "told late");
        ear.view(&[post(20, true)], true);
        assert_eq!(sounds(&mut ear), vec![("hit", [3, 3, 9])]);
    }

    /// Gunfire is one thud as it begins to be heard, at the ground in the middle of its patch, and
    /// none while it goes on, where the client was not hearing, or after a keyframe.
    #[test]
    fn gunfire_is_one_thud_from_the_middle_of_its_patch() {
        let ground = |x, y| (x < 200).then_some(x + y);
        let mut ear = Ear::default();
        let hears = |ear: &mut Ear, rows: &[HeardPatch], hearing| {
            ear.gunfire(rows, [384, 384], ground, hearing);
            sounds(ear)
        };
        let far = now(&[0, 1, 16, 17]);
        assert!(hears(&mut ear, &[far], true).is_empty(), "the first view");
        assert!(hears(&mut ear, &[], true).is_empty());
        assert_eq!(hears(&mut ear, &[far], true), [(THUD, [24, 24, 48])]);
        assert!(hears(&mut ear, &[far], true).is_empty(), "it goes on");
        assert!(hears(&mut ear, &[], false).is_empty());
        assert!(hears(&mut ear, &[far], false).is_empty(), "skipping");
        assert!(hears(&mut ear, &[far], true).is_empty(), "never as a burst");
        assert!(hears(&mut ear, &[], true).is_empty());
        ear.rebase();
        assert!(hears(&mut ear, &[far], true).is_empty(), "a keyframe");
        for ends in [Ear::push_began, Ear::gunfire_over] {
            assert!(hears(&mut ear, &[], true).is_empty());
            ends(&mut ear);
            assert!(hears(&mut ear, &[far], true).is_empty(), "the last Push's");
        }
        assert!(hears(&mut ear, &[far, now(&[15])], true).is_empty());
        assert_eq!(ear.unheard().no_ground, 1);
    }

    /// Gunfire last heard over ten seconds before it is told, and what the seat was not told, make no
    /// sound; told within the ten seconds, by whoever brings it, the row is marked as heard now and
    /// thuds. The feed's line makes none, late or not: the view's patch is what is played.
    #[test]
    fn late_gunfire_makes_no_sound() {
        let mut ear = Ear::default();
        let late = HeardPatch {
            now: false,
            ..now(&[3, 4])
        };
        let untold = HeardPatch {
            unreported: true,
            ..now(&[9])
        };
        ear.gunfire(&[], [384, 384], |_, _| Some(1), true);
        ear.gunfire(&[late, untold], [384, 384], |_, _| Some(1), true);
        for told_late in [true, false] {
            let mut line = row("gunfire_heard", Some([5, 6, 7]), 2_000);
            line.late = told_late;
            ear.rows(&[line], true);
        }
        assert!(ear.drain().is_empty(), "words only");
        ear.gunfire(&[late, untold, now(&[0])], [384, 384], |_, _| Some(1), true);
        assert_eq!(sounds(&mut ear), [(THUD, [12, 12, 1])], "in time");
    }

    #[test]
    fn a_placed_row_of_a_listed_kind_is_a_cue_once_and_others_are_not() {
        let mut ear = Ear::default();
        let mut memo = row("shell_landed", Some([1, 1, 1]), 1_000);
        memo.speaker = Speaker::Ledger;
        let landed = row("shell_landed", Some([5, 6, 7]), 2_000);
        ear.rows(
            &[
                row("shell_landed", None, 1_000),
                row("ore_delivered", Some([1, 1, 1]), 1_000),
                row("returned_fire", Some([1, 1, 1]), 1_000),
                memo,
                landed.clone(),
                row("unit_destroyed", Some([8, 9, 10]), 2_000),
            ],
            true,
        );
        assert_eq!(
            sounds(&mut ear),
            vec![("blast", [5, 6, 7]), ("kill", [8, 9, 10])]
        );
        // The feed read again from its start sends the same row: not heard again.
        ear.rows(std::slice::from_ref(&landed), true);
        assert!(ear.drain().is_empty(), "a row is heard once in a Push");
        ear.push_began();
        ear.rows(&[landed], true);
        assert_eq!(ear.drain().len(), 1, "a new Push hears it");
        // Two at one place within one second of the clock are two rows.
        ear.rows(&[row("shell_landed", Some([5, 6, 7]), 2_950)], true);
        assert_eq!(ear.drain().len(), 1, "another shell in the same second");
    }

    #[test]
    fn rows_and_views_outside_hearing_are_remembered_and_never_played() {
        let mut ear = Ear::default();
        let landed = row("shell_landed", Some([5, 6, 7]), 2_000);
        ear.rows(std::slice::from_ref(&landed), false);
        ear.rows(&[landed], true);
        assert!(ear.drain().is_empty(), "skipped past, not heard later");
        ear.view(&[], true);
        let site = entity("n", EntityKind::Structure, [3, 3, 9], Some(1), true);
        ear.view(std::slice::from_ref(&site), false);
        ear.view(&[site], true);
        assert!(
            ear.drain().is_empty(),
            "a site seen while not hearing is not heard later"
        );
    }

    #[test]
    fn a_gun_is_heard_each_time_the_gateway_says_it_fired() {
        let mut ear = Ear::default();
        let gun = |fired| {
            let mut one = entity("g", EntityKind::Structure, [7, 7, 7], Some(80), false);
            one.fired = fired;
            one
        };
        ear.view(&[gun(false)], true);
        ear.view(&[gun(false)], true);
        assert!(ear.drain().is_empty(), "no shot, no sound");
        ear.view(&[gun(true)], true);
        assert_eq!(sounds(&mut ear), vec![("shot", [7, 7, 7])]);
        ear.view(&[gun(true)], true);
        assert_eq!(sounds(&mut ear), vec![("shot", [7, 7, 7])], "and again");
        ear.view(&[gun(true)], false);
        assert!(ear.drain().is_empty(), "not while not hearing");
        ear.rebase();
        ear.view(&[gun(true)], true);
        assert!(ear.drain().is_empty(), "not across a keyframe");
    }

    #[test]
    fn a_reused_id_of_another_kind_is_no_hit() {
        let mut ear = Ear::default();
        ear.view(
            &[entity("x", EntityKind::Unit, [1, 1, 1], Some(90), false)],
            true,
        );
        ear.view(
            &[entity("x", EntityKind::Wreck, [1, 1, 1], Some(10), false)],
            true,
        );
        assert!(ear.drain().is_empty());
    }

    #[test]
    fn after_a_rebase_the_next_view_is_only_remembered() {
        let mut ear = Ear::default();
        ear.view(
            &[entity("u", EntityKind::Unit, [1, 1, 1], Some(90), false)],
            true,
        );
        ear.rebase();
        ear.view(
            &[entity("u", EntityKind::Unit, [1, 1, 1], Some(10), false)],
            true,
        );
        assert!(
            ear.drain().is_empty(),
            "what changed while not looking is not heard"
        );
    }

    #[test]
    fn the_same_sound_at_one_voxel_waits_once_and_the_queue_is_bounded() {
        let mut ear = Ear::default();
        ear.rows(
            &[
                row("shell_landed", Some([1, 1, 1]), 1_000),
                row("shell_landed", Some([1, 1, 1]), 2_000),
            ],
            true,
        );
        assert_eq!(ear.drain().len(), 1);
        assert_eq!(ear.unheard().merged, 1);
        let rows: Vec<EventRow> = (0..=MAX_QUEUED)
            .map(|x| {
                row(
                    "shell_landed",
                    Some([i32::try_from(x).expect("small"), 0, 0]),
                    3_000,
                )
            })
            .collect();
        ear.rows(&rows, true);
        let cues = ear.drain();
        assert_eq!(cues.len(), MAX_QUEUED);
        assert_eq!(ear.unheard().dropped, 1);
        assert_eq!(
            cues.first().map(|cue| cue.at),
            Some([1, 0, 0]),
            "the oldest went"
        );
    }

    #[test]
    fn forgetting_starts_afresh_and_keeps_the_counts() {
        let mut ear = Ear::default();
        ear.rows(
            &[
                row("shell_landed", Some([1, 1, 1]), 1_000),
                row("shell_landed", Some([1, 1, 1]), 2_000),
            ],
            true,
        );
        ear.forget();
        assert!(ear.drain().is_empty());
        assert_eq!(ear.unheard().merged, 1);
        ear.view(
            &[entity("n", EntityKind::Structure, [3, 3, 9], Some(1), true)],
            true,
        );
        assert!(ear.drain().is_empty(), "remembered, not heard");
    }
}
