// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the operator knows at the start of a round: the fixed reads.
//!
//! Spec section 14's first step, "read the briefing, beacons, known enemies,
//! economy and capabilities", over the methods an ordinary client has
//! (decisions-log item 111, section A3): `get_status`, `get_briefing`,
//! `list_beacons`, `get_economy_forecast`, `get_map_summary`, `get_view`
//! and `list_templates`, and for a built-in seat `get_segment_feed`. Known enemies are what `get_view`
//! shows of another seat's assets, each by what it is, so the threat estimate
//! can weigh it by its weapon's row (S2's plan, decision 12); the segment
//! feed the Lull still holds says which of the seat's own route steps failed
//! in the last Push; and capabilities are the briefing's
//! `licences_held` since S3 (decisions-log item 153 (3)): each Spire's
//! licence is read with the seat's own Spires of that kind in the view, and
//! the Resonance Spire's with the core's sphere radius too
//! ([`crate::compose`]'s `spire`).
//!
//! Every member is read **typed** ([`crate::wire`]'s readers): absent is
//! proto3's default, and a member of the wrong shape refuses the round's read
//! as `MALFORMED`, never as a default (decisions-log item 136 (5)).
//!
//! # A look's two ages and its word (M7's `sense3-picture`)
//!
//! What the seat holds of another seat's Stake or gun is a [`Look`]: how long
//! ago the thing was seen, how long ago the seat was told, and whether the
//! look is unconfirmed (`docs/design/sensing.md`, sections 3.3 and 7;
//! decisions-log item 363). The wire leaves out what says nothing new, so an
//! absent `told_age_ms` is a look told as it was seen, and an absent
//! `unconfirmed` a trusted one. **Every window keys on the seen age**, never
//! the told one: a look is as old as what it saw, however late it came home.
//! **An unconfirmed look bars no play**: it bars no mandate (section 3.3), and
//! an operator that would not plan by one could not plan at all from a Stake
//! it has not vouched. An [`Enemy`] carries no look: it is read from the
//! view's `entities`, which list what is in live vision, so it is seen now.
//! What the seat remembers and does not see is the view's `remembered`, a list
//! apart (decisions-log item 372) that the operator does not read: it reads
//! remembered Stakes from `list_beacons` and remembered guns from the
//! briefing's `known_guns`. `ViewEntity.unconfirmed` is another word, said of
//! the Stakes that marked a unit, a structure or a Stake.
//!
//! # The features, by name
//!
//! Since S1's targeting (decisions-log item 127 (12); `docs/design/
//! targeting.md`) every vent and seam has a **name**, `vent_<x>_<y>` or
//! `seam_<x>_<y>`, and `get_map_summary.features` lists each one with its
//! grade, whether it is still there, whether the seat's own spheres cover it
//! and the travel to it from the commander, by the estimator "nearest" ranks
//! with. That list is what the operator plans from: it no longer decodes the
//! view's voxels to find a patch of vent or seam, and it derives no id and no
//! site itself. A site comes from `estimate_route`'s `covering` waypoint
//! ([`crate::candidates`]), which answers the column the sim's own `cover`
//! would choose.
//!
//! # Read and never used, on purpose
//!
//! * the briefing's notebook -- "It ignores the notebook" (spec section 14);
//! * the phase timer in `get_status`'s `status` and in every `_status`
//!   footer, which the host clock moves ([`crate::wire`]);
//! * a unit's or a structure's `id`, which is a handle minted per viewer in
//!   the order it first saw the thing (decisions-log item 107 (5)). The
//!   operator keys nothing on it; only a beacon's `b_NN` and a feature's
//!   name, which are what a playbook names, are ever used as keys;
//! * the briefing's `known_stakes`, the Stakes `list_beacons` tells already,
//!   by the same rule and with the same look;
//! * whose Stake a unit still out is homed to, and every kind of it but a
//!   scout: read and checked with its row, and kept by nothing
//!   ([`ScoutsOut`]);
//! * the view's chunks: the ground is the gateway's to read now, through the
//!   feature list and the estimates.

use core::num::NonZeroU32;

use pharmakos_proto::doctrine::{Licence, Line, SpireKind};
use pharmakos_proto::json::Json;

use crate::easy::PAGES_MAX;
use crate::tuning::Richness;
use crate::wire::{
    Misread, Refused, Wire, array_of, bool_of, int_of, location_voxel, malformed, object, string,
    text_of, voxel,
};

/// One beacon as `list_beacons` answers it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Beacon {
    /// `b_NN`.
    pub(crate) id: String,
    /// Where it stands.
    pub(crate) at: [i32; 3],
    /// True when it is this seat's.
    pub(crate) own: bool,
    /// The seat that owns it.
    pub(crate) seat: u8,
    /// Own beacons only: the seat's core.
    pub(crate) core: bool,
    /// Own beacons only: false while it is browned out.
    pub(crate) powered: bool,
    /// Own beacons only: its Quartermaster priority, `None` for another
    /// seat's beacon, which carries none on the wire, and for a value that
    /// does not read.
    pub(crate) priority: Option<Priority>,
    /// Another seat's beacon only: the look the seat holds of it; `None` on
    /// an own beacon, which the seat never sights.
    pub(crate) look: Option<Look>,
    /// Own beacons only: its sphere's radius now, whole voxels, as the sim's
    /// one radius function answers it (`BeaconSummary.sphere_radius_voxels`,
    /// S3's plan, E3): the rules table's base, grown while a finished
    /// Resonance Spire stands on the beacon. `None` for another seat's
    /// beacon, whose radius is on no wire.
    pub(crate) sphere_radius_voxels: Option<i64>,
    /// Own beacons only: its writ and its Build list's Houses (M5's
    /// `study3`); empty on another seat's beacon.
    pub(crate) works: Works,
}

/// How the seat holds what it has seen of another seat's thing (module docs,
/// "A look's two ages and its word"), as a beacon row and a known gun tell it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Look {
    /// Game milliseconds since it was last seen (`sighting_age_ms`), 0 in
    /// live vision: the age every window is held to.
    pub(crate) seen_age_ms: i64,
    /// Game milliseconds since the seat was told that look (`told_age_ms`):
    /// never more than `seen_age_ms`, and the same where the wire leaves it
    /// out. No play keys on it.
    pub(crate) told_age_ms: i64,
    /// True where a Stake below Vouched, or one in doubt, had the look, or it came by
    /// radio (`unconfirmed`). It bars no play.
    pub(crate) unconfirmed: bool,
}

impl Look {
    /// The members of a row that tell a look, which no row of the seat's own
    /// carries.
    const MEMBERS: [&'static str; 3] = ["sighting_age_ms", "told_age_ms", "unconfirmed"];

    /// The look `row`, `what` in an answer to `method`, tells.
    ///
    /// # Errors
    ///
    /// `MALFORMED` for a row with no `sighting_age_ms`, which the gateway
    /// writes wherever it tells another seat's thing, so the operator cannot
    /// tell fresh from stale; for an age that is not a whole number from 0
    /// that the wire's `int32` holds; for a told age no smaller than the seen
    /// one, which the wire leaves out where the two agree and which is never
    /// the older; and for a word that is not a boolean.
    fn of(method: &str, what: &str, row: &Json) -> Result<Look, Refused> {
        if row.get("sighting_age_ms").is_none() {
            return Err(malformed(method, &format!("{what} with no sighting age")));
        }
        let age = |key: &str| {
            let age = int_of(row, key).map_err(|misread| misread.refused(method))?;
            if !(0..=i64::from(i32::MAX)).contains(&age) {
                return Err(malformed(
                    method,
                    &format!("{what} whose `{key}` is below zero or past the wire's range"),
                ));
            }
            Ok(age)
        };
        let seen_age_ms = age("sighting_age_ms")?;
        let told_age_ms = if row.get("told_age_ms").is_none() {
            seen_age_ms
        } else {
            let told = age("told_age_ms")?;
            if told >= seen_age_ms {
                return Err(malformed(
                    method,
                    &format!("{what} told no later than it was seen"),
                ));
            }
            told
        };
        Ok(Look {
            seen_age_ms,
            told_age_ms,
            unconfirmed: bool_of(row, "unconfirmed").map_err(|misread| misread.refused(method))?,
        })
    }
}

/// The seat's own scouts that have not reported, off the briefing's
/// `units_out` (M7's `sense3-picture`; `docs/design/sensing.md`, section 3.2):
/// how many and since when, which is all the briefing says of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ScoutsOut {
    /// How many are out, over every Stake they are homed to.
    pub(crate) count: NonZeroU32,
    /// Game milliseconds since the first of them left.
    pub(crate) longest_out_ms: NonZeroU32,
}

/// An own beacon's work, as `list_beacons` tells it (M5's `study3`).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Works {
    /// True while it is on the Build mandate (`BeaconSummary.mandate`),
    /// whose drones raise its Build targets.
    pub(crate) building: bool,
    /// Each line a Proving House target on its Build list studies
    /// (`BeaconSummary.house_lines`): a House written and not yet raised, or
    /// fallen and to be raised again.
    pub(crate) house_lines: Vec<Line>,
    /// True while it is in doubt (`BeaconSummary.in_doubt`, M6's `tamp3`).
    pub(crate) in_doubt: bool,
}

impl Works {
    /// The work `row`, an own beacon's summary, tells.
    ///
    /// # Errors
    ///
    /// `MALFORMED` for a mandate or a line the schema does not name.
    fn of(row: &Json) -> Result<Works, Refused> {
        // Left out on a beacon on no writ, as proto3 leaves out a default; a
        // name the schema does not give is refused.
        let building = match row.get("mandate") {
            None => false,
            Some(value) => {
                Wire::enum_name("gp.v1.BeaconFilter.MandateKind", Some(value)).ok_or_else(|| {
                    malformed(
                        "list_beacons",
                        "a mandate that is no mandate the schema names",
                    )
                })? == "BUILD"
            }
        };
        let mut house_lines = Vec::new();
        let lines =
            array_of(row, "house_lines").map_err(|misread| misread.refused("list_beacons"))?;
        for line in lines {
            let line = line_of(Some(line)).ok_or_else(|| {
                malformed(
                    "list_beacons",
                    "a House line that is no line the schema names",
                )
            })?;
            // The gateway tells each line once, as the briefing tells each
            // line of study once: one told twice is refused, never merged.
            if house_lines.contains(&line) {
                return Err(malformed("list_beacons", "a House line told twice"));
            }
            house_lines.push(line);
        }
        Ok(Works {
            building,
            house_lines,
            in_doubt: bool_of(row, "in_doubt")
                .map_err(|misread| misread.refused("list_beacons"))?,
        })
    }
}

/// One line of study as the briefing tells the seat (`StudyLine`, M5's
/// `study2`): whether it is still open, and where its benches stand.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Study {
    /// Which line.
    pub(crate) line: Line,
    /// True while the seat does not hold its last step.
    pub(crate) open: bool,
    /// Each Stake of the seat's with a bench on the line, by its `b_NN`.
    pub(crate) benches: Vec<String>,
}

/// A Quartermaster priority, in the brownout order's sense: the lowest sheds
/// first (spec section 7; `crates/sim/src/power.rs`'s module doc).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Priority {
    /// `LOW`: shed first.
    Low,
    /// `NORMAL`.
    Normal,
    /// `HIGH`: shed last of the knob's three.
    High,
}

impl Priority {
    /// The proto name, as [`Wire::enum_name`] translates it.
    fn of(name: &str) -> Option<Priority> {
        match name {
            "LOW" => Some(Priority::Low),
            "NORMAL" => Some(Priority::Normal),
            "HIGH" => Some(Priority::High),
            _ => None,
        }
    }
}

/// The seat's own economy as the world stands (`get_economy_forecast`'s
/// present-state fields, `gateway.proto`'s fields 1 to 4).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Economy {
    /// Whole $.
    pub(crate) treasury: i64,
    /// Supply, whole kW.
    pub(crate) supply_kw: i64,
    /// Draw, whole kW: what the seat's lit beacons draw.
    pub(crate) draw_kw: i64,
}

/// Vent or seam: what a feature is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Kind {
    /// A heat vent: a Generator stands on it.
    Vent,
    /// A scrap seam: a Mine beacon's drones dig it.
    Seam,
}

impl Kind {
    /// The lower-case name, for the "why" note.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Kind::Vent => "heat vent",
            Kind::Seam => "scrap seam",
        }
    }
}

/// One vent or seam as `get_map_summary.features` answers it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Feature {
    /// Its name, `vent_<x>_<y>` or `seam_<x>_<y>`, as a playbook writes it.
    pub(crate) id: String,
    /// Vent or seam.
    pub(crate) kind: Kind,
    /// Its grade.
    pub(crate) grade: Richness,
    /// The generation anchor column, with no z.
    pub(crate) anchor: [i32; 2],
    /// False once it is lost.
    pub(crate) live: bool,
    /// True when one of the seat's own living beacons' spheres holds it.
    pub(crate) covered: bool,
    /// Travel from the commander, game milliseconds; `None` when no route
    /// reaches it.
    pub(crate) travel_ms: Option<i64>,
}

/// A unit kind, as `gp.api.v1.ViewEntity.subtype` spells it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum UnitKind {
    /// `commander`: no weapon (spec section 4; a self-defence weapon is
    /// roadmap).
    Commander,
    /// `build_drone`.
    BuildDrone,
    /// `mining_drone`.
    MiningDrone,
    /// `repair_drone`.
    RepairDrone,
    /// `raider`.
    Raider,
    /// `scout`.
    Scout,
}

impl UnitKind {
    /// The kind a wire subtype names; `None` for one the operator does not
    /// read.
    fn of_subtype(subtype: &str) -> Option<UnitKind> {
        Some(match subtype {
            "commander" => UnitKind::Commander,
            "build_drone" => UnitKind::BuildDrone,
            "mining_drone" => UnitKind::MiningDrone,
            "repair_drone" => UnitKind::RepairDrone,
            "raider" => UnitKind::Raider,
            "scout" => UnitKind::Scout,
            _ => return None,
        })
    }
}

/// A structure kind, as `gp.api.v1.ViewEntity.subtype` spells it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum StructureKind {
    /// `generator`.
    Generator,
    /// `autocannon`.
    Autocannon,
    /// `mortar`.
    Mortar,
    /// `survey_post`.
    SurveyPost,
    /// `resonance_spire`.
    ResonanceSpire,
    /// `wall`.
    Wall,
    /// `sentry` (S4's slice 1).
    Sentry,
    /// `cable` (S4's slice 3): never drawn as an entity, since a cable is
    /// buried voxels, but a subtype the view's table names.
    Cable,
    /// `proving_house` (M5's `study0`).
    ProvingHouse,
    /// `sensor_spire` (M7).
    SensorSpire,
    /// `radio_mast` (M8).
    RadioMast,
}

/// What an asset of another seat is, as the view names it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Asset {
    /// A unit.
    Unit(UnitKind),
    /// A structure.
    Structure(StructureKind),
    /// A beacon. Whether it is that seat's core, the one armed beacon, is
    /// that seat's business and on no wire (`gateway.proto`'s
    /// `BeaconSummary.core`), so the threat estimate reads none in it
    /// ([`crate::tuning::Tuning::threat`]).
    Beacon,
}

impl Asset {
    /// The view entity's kind and subtype, read; `None` for a kind that is no
    /// asset (a shell, a wreck, a ruin), which the threat estimate does not
    /// count.
    ///
    /// # Errors
    ///
    /// `MALFORMED` for an asset kind with a subtype the operator does not
    /// read: the gateway's catalogue is closed (`crates/gateway/src/view.rs`'
    /// `unit_subtype` and `structure_subtype`), so an unknown one is an answer
    /// the operator cannot plan around, and it says so rather than reading the
    /// thing as unarmed.
    pub(crate) fn of(kind: Option<&str>, subtype: &str) -> Result<Option<Asset>, Refused> {
        let unknown = || {
            malformed(
                "get_view",
                &format!("an entity whose subtype `{subtype}` the operator does not read"),
            )
        };
        Ok(Some(match kind {
            Some("UNIT") => Asset::Unit(UnitKind::of_subtype(subtype).ok_or_else(unknown)?),
            Some("STRUCTURE") => Asset::Structure(match subtype {
                "generator" => StructureKind::Generator,
                "autocannon" => StructureKind::Autocannon,
                "mortar" => StructureKind::Mortar,
                "survey_post" => StructureKind::SurveyPost,
                "resonance_spire" => StructureKind::ResonanceSpire,
                "wall" => StructureKind::Wall,
                "sentry" => StructureKind::Sentry,
                "cable" => StructureKind::Cable,
                "proving_house" => StructureKind::ProvingHouse,
                "sensor_spire" => StructureKind::SensorSpire,
                "radio_mast" => StructureKind::RadioMast,
                _ => return Err(unknown()),
            }),
            Some("BEACON") => Asset::Beacon,
            Some("SHELL" | "WRECK" | "RUIN") => return Ok(None),
            _ => {
                return Err(malformed(
                    "get_view",
                    "an entity of a kind the operator does not read",
                ));
            }
        }))
    }
}

/// One asset of another seat that the view shows: in live vision, so seen and
/// told now, with no age on the wire to read (module docs, "A look's two ages
/// and its word").
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) struct Enemy {
    /// Where it stands.
    pub(crate) at: [i32; 3],
    /// What it is.
    pub(crate) asset: Asset,
    /// The seat that owns it.
    pub(crate) seat: u8,
}

/// The seat a wire owner names: `seat.N` is N.
///
/// # Errors
///
/// `MALFORMED`, from `method`, for an owner that is not spelt so: an owner
/// the operator cannot read is not one it takes for some seat.
pub(crate) fn seat_of(method: &str, owner: &str) -> Result<u8, Refused> {
    let unread = || malformed(method, &format!("an owner `{owner}` that names no seat"));
    let digits = owner.strip_prefix("seat.").ok_or_else(unread)?;
    // Decimal digits only, and no leading zero: the one spelling the gateway
    // writes, so `seat.+1` or `seat.01` is not read as seat 1.
    if digits.is_empty()
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
        || (digits.len() > 1 && digits.starts_with('0'))
    {
        return Err(unread());
    }
    digits.parse::<u8>().map_err(|_| unread())
}

/// Why the last Push's lines are not all known to a Lull (fix pass 4, items
/// 2 and 3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PushUnread {
    /// The Lull's feed does not show the last Push at all: a Lull resumed
    /// from a save made before the save carried the last Push (format
    /// version 3, which still loads) opens with a feed that shows none. A
    /// save of this build carries it (lane `opsave`; the owner's approval of
    /// 2026-11-23), and its resumed Lull reads the Push as the live one did.
    Resumed,
    /// The lines were not all reached within [`PAGES_MAX`] pages.
    PastPages,
}

/// The route steps of the seat's own that failed in the last Push, by index
/// from 0, read from its own feed lines (a rule body's steps are numbered in
/// their body and are left out).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum FailedSteps {
    /// Not asked for: an advisor does not read them.
    NotRead,
    /// Read to the end: these, none when none failed or there was no Push.
    Known(Vec<usize>),
    /// Not all known: these were seen, and the rest are not known, for this
    /// reason.
    Unread {
        /// The failed steps that were seen.
        seen: Vec<usize>,
        /// Why the rest are not known.
        why: PushUnread,
    },
}

/// Everything the fixed reads told the operator.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Situation {
    /// The seat the operator plays or advises.
    pub(crate) seat: u8,
    /// The round the Lull opens, 1-based.
    pub(crate) round: u32,
    /// The coming segment's length, game milliseconds.
    pub(crate) segment_ms: i64,
    /// The match seed, as `get_map_summary` spells it: empty for a seat's
    /// token, which is told none from S3 (S3's plan, E18).
    pub(crate) match_seed: String,
    /// The map's extent in voxels on each axis, `get_map_summary.size`: what
    /// a Survey post's one probe area spans ([`crate::compose`]).
    pub(crate) map_size: [i32; 3],
    /// Every beacon the seat is shown, ascending by id.
    pub(crate) beacons: Vec<Beacon>,
    /// The seat's own economy.
    pub(crate) economy: Economy,
    /// Every vent and seam, in the gateway's feature id order.
    pub(crate) features: Vec<Feature>,
    /// What the view shows of who stands where: `None` when `get_view` did not
    /// reach its complete page within [`PAGES_MAX`] pages, so no part of a list
    /// is ever read as the whole (S3's `outcap`, fix pass 1).
    view: Option<Seen>,
    /// The route steps of the seat's own that failed in the last Push
    /// ([`read_last_push`]).
    pub(crate) failed_steps: FailedSteps,
    /// The template ids the library lists, ascending.
    pub(crate) templates: Vec<String>,
    /// The licences the briefing's `licences_held` holds (decisions-log item
    /// 153 (3); S3's plan, E2): the Resonance Spire's, from M5 the algs and
    /// parts of the lines of study, from M7 the Sensor Spire's, and from M8
    /// the Radio Mast's.
    pub(crate) licences: Vec<Licence>,
    /// What the seat's own fire hit of its own in the last Push, shots and
    /// blast hits added (`GetBriefingResponse.own_fire`, M5's `study3`): 0 in
    /// the first round, before any Push; `None` where the briefing does not
    /// tell it, so a card reading it does not play.
    pub(crate) own_fire: Option<i64>,
    /// The enemy guns the briefing tells (`known_guns`, M6's `tamp3`), in
    /// sight or remembered, the freshest first.
    pub(crate) known_guns: Vec<KnownGun>,
    /// The seat's scouts still out, `None` while none is.
    pub(crate) scouts_out: Option<ScoutsOut>,
    /// The seat's lines of study as the briefing tells them, in the
    /// briefing's order; a line it does not list is open, with no bench.
    pub(crate) study: Vec<Study>,
}

impl Situation {
    /// The seat's own beacons, ascending by id.
    pub(crate) fn own_beacons(&self) -> impl Iterator<Item = &Beacon> {
        self.beacons.iter().filter(|beacon| beacon.own)
    }

    /// The seat's core, if the seat is shown one.
    pub(crate) fn core(&self) -> Option<&Beacon> {
        self.own_beacons().find(|beacon| beacon.core)
    }

    /// Whether the seat holds `licence`.
    pub(crate) fn holds(&self, licence: Licence) -> bool {
        self.licences.contains(&licence)
    }

    /// Whether `line` is still open to the seat: it does not hold the
    /// line's last step. A line the briefing does not list is open.
    pub(crate) fn line_open(&self, line: Line) -> bool {
        self.study
            .iter()
            .find(|study| study.line == line)
            .is_none_or(|study| study.open)
    }

    /// Every Stake of the seat's where a bench stands, on any line, each
    /// once, ascending by handle (a shorter handle is a lower one).
    pub(crate) fn benches(&self) -> Vec<&str> {
        let mut benches: Vec<&str> = self
            .study
            .iter()
            .flat_map(|study| study.benches.iter().map(String::as_str))
            .collect();
        benches.sort_by(|a, b| (a.len(), *a).cmp(&(b.len(), *b)));
        benches.dedup();
        benches
    }

    /// True when a complete view shows a Proving House of the seat's own on
    /// `line`, finished or still going up.
    pub(crate) fn house_seen(&self, line: Line) -> bool {
        self.view
            .as_ref()
            .is_some_and(|view| view.houses.contains(&line))
    }

    /// Whether `get_view` reached its complete page within [`PAGES_MAX`]
    /// pages: the view is read whole or not at all.
    pub(crate) const fn view_complete(&self) -> bool {
        self.view.is_some()
    }

    /// Where the seat's commander stands, if a complete view shows it.
    pub(crate) fn commander(&self) -> Option<[i32; 3]> {
        self.view.as_ref().and_then(|view| view.commander)
    }

    /// Every asset of another seat that a complete view shows, sorted; none
    /// when the view did not complete.
    pub(crate) fn enemies(&self) -> &[Enemy] {
        match &self.view {
            Some(view) => view.enemies.as_slice(),
            None => &[],
        }
    }

    /// True when a complete view shows a Spire of `kind` of the seat's own,
    /// finished or still going up: a queued Spire stands as a structure from
    /// the moment it is queued (`crates/sim/src/world.rs`' `queue_capability`).
    /// One kind is never read as the other.
    pub(crate) fn own_spire_seen(&self, kind: SpireKind) -> bool {
        self.view
            .as_ref()
            .is_some_and(|view| view.own_spires.contains(&kind))
    }

    /// The core's holdfast as a complete view tells the seat (S4's slice 2;
    /// decisions-log item 261): `None` when the seat is shown no core, the
    /// view did not complete, or it shows no beacon of that id.
    pub(crate) fn core_hold(&self) -> Option<Hold> {
        let core = self.core()?;
        let view = self.view.as_ref()?;
        view.holds
            .iter()
            .find(|(id, _)| *id == core.id)
            .map(|(_, hold)| *hold)
    }

    /// An own beacon's holdfast as a complete view tells the seat (S4's
    /// slices 2 and 3): `None` when the view did not complete or shows no
    /// own beacon of that id.
    pub(crate) fn hold(&self, id: &str) -> Option<Hold> {
        let view = self.view.as_ref()?;
        view.holds
            .iter()
            .find(|(held, _)| held == id)
            .map(|(_, hold)| *hold)
    }

    /// Whether the view tells the seat's own beacon `id` as a guarantor: its
    /// record holds an underwrite (M4, surety).
    pub(crate) fn underwritten(&self, id: &str) -> bool {
        self.view
            .as_ref()
            .is_some_and(|view| view.underwritten.iter().any(|held| held == id))
    }

    /// The seat's own Sentry a complete view shows standing or going up,
    /// with its facing; the least by position when it shows two. A raised
    /// Sentry stands as a structure from the moment its target is paid for,
    /// as every structure does.
    pub(crate) fn own_sentry_standing(&self) -> Option<StandingSentry> {
        self.view.as_ref().and_then(|view| view.standing_sentry)
    }

    /// The guns with no arc of the seat's own a complete view shows, each
    /// with the danger area the view tells it; none when the view did not
    /// complete.
    pub(crate) fn gun_areas(&self) -> &[GunArea] {
        match &self.view {
            Some(view) => view.gun_areas.as_slice(),
            None => &[],
        }
    }

    /// Where each structure of the seat's own that a complete view shows
    /// stands, finished or going up; none when the view did not complete.
    pub(crate) fn own_structures(&self) -> &[[i32; 3]] {
        match &self.view {
            Some(view) => view.own_structures.as_slice(),
            None => &[],
        }
    }

    /// Make the fixed reads.
    ///
    /// # Errors
    ///
    /// The first refusal, and `MALFORMED` for an answer whose member is not
    /// the shape the schema gives it, or a feature row or an entity that does
    /// not read: a round the operator cannot read is a round it does not plan.
    pub(crate) fn read(
        wire: &mut Wire<'_, '_>,
        seat: u8,
        steps: Steps,
    ) -> Result<Situation, Refused> {
        let own = format!("seat.{seat}");

        let answer = wire.call("get_status", object(vec![]))?;
        let status = answer
            .get("status")
            .ok_or_else(|| malformed("get_status", "the answer carries no status"))?;
        let at = |method: &'static str| move |misread: Misread| misread.refused(method);
        // The round and the segment's length. The status also carries the
        // phase timer, which the host clock moves: never read.
        let round = u32::try_from(int_of(status, "round").map_err(at("get_status"))?)
            .map_err(|_| malformed("get_status", "the round is not a whole number of rounds"))?;

        // The notebook at the top of the briefing is never read (spec section
        // 14: the operator ignores it). The segment length is: the briefing's,
        // and the status's when the briefing's is proto3's zero.
        let briefing = wire.call("get_briefing", object(vec![]))?;
        let segment_ms = match int_of(&briefing, "segment_length_ms").map_err(at("get_briefing"))? {
            0 => int_of(status, "segment_length_ms").map_err(at("get_status"))?,
            found => found,
        };
        let licences = read_licences(&briefing)?;
        let own_fire = read_own_fire(&briefing, round)?;
        let known_guns = read_known_guns(&briefing)?;
        let scouts_out = read_scouts_out(&briefing)?;
        let study = read_study(&briefing)?;

        let beacons = read_beacons(wire, &own)?;

        let forecast = wire.call("get_economy_forecast", object(vec![]))?;
        let economy = Economy {
            treasury: int_of(&forecast, "treasury_now").map_err(at("get_economy_forecast"))?,
            supply_kw: int_of(&forecast, "supply_kw_now").map_err(at("get_economy_forecast"))?,
            draw_kw: int_of(&forecast, "draw_kw_now").map_err(at("get_economy_forecast"))?,
        };

        let map = wire.call("get_map_summary", object(vec![]))?;
        let match_seed = text_of(&map, "match_seed")
            .map_err(at("get_map_summary"))?
            .to_owned();
        let map_size = map_size_of(&map)?;
        let features = array_of(&map, "features")
            .map_err(at("get_map_summary"))?
            .iter()
            .map(feature_of)
            .collect::<Result<Vec<Feature>, Refused>>()?;

        let seen = read_view(wire, &own)?;
        let failed_steps = read_last_push(wire, round, steps)?;
        let templates = read_templates(wire)?;

        Ok(Situation {
            seat,
            round,
            segment_ms,
            match_seed,
            map_size,
            beacons,
            economy,
            features,
            view: seen,
            failed_steps,
            templates,
            licences,
            own_fire,
            known_guns,
            scouts_out,
            study,
        })
    }
}

/// The map's extent, `get_map_summary.size`.
///
/// # Errors
///
/// `MALFORMED` for a size that does not read or has an axis of no voxels: a
/// map with no extent is not one the operator can lay a probe area over.
fn map_size_of(map: &Json) -> Result<[i32; 3], Refused> {
    let size = map
        .get("size")
        .ok_or_else(|| malformed("get_map_summary", "the answer carries no map size"))?;
    let size = voxel(size).map_err(|misread| misread.refused("get_map_summary"))?;
    if size.iter().any(|axis| *axis <= 0) {
        return Err(malformed(
            "get_map_summary",
            "a map size with an axis of no voxels",
        ));
    }
    Ok(size)
}

/// One `gp.api.v1.MapFeature`, read.
///
/// # Errors
///
/// `MALFORMED` when the row has no name, or a kind or a grade that is not
/// one of the wire's values: a feature the operator cannot read is not one it
/// can plan around, and it says so rather than guessing.
fn feature_of(row: &Json) -> Result<Feature, Refused> {
    let misread = |misread: Misread| misread.refused("get_map_summary");
    let id = text_of(row, "feature_id").map_err(misread)?;
    if id.is_empty() {
        return Err(malformed("get_map_summary", "a feature with no name"));
    }
    let kind = match Wire::enum_name("gp.api.v1.MapFeature.Kind", row.get("kind")).as_deref() {
        Some("VENT") => Kind::Vent,
        Some("SEAM") => Kind::Seam,
        _ => {
            return Err(malformed(
                "get_map_summary",
                &format!("feature `{id}` is neither a vent nor a seam"),
            ));
        }
    };
    let grade = Wire::enum_name("gp.v1.ByRichness.Richness", row.get("grade"))
        .as_deref()
        .and_then(Richness::of)
        .ok_or_else(|| {
            malformed(
                "get_map_summary",
                &format!("feature `{id}` has no grade the operator reads"),
            )
        })?;
    let axis = |name: &str| {
        i32::try_from(int_of(row, name).map_err(misread)?).map_err(|_| {
            malformed(
                "get_map_summary",
                &format!("feature `{id}`'s {name} is not a column"),
            )
        })
    };
    // Both members are the gateway's answer in a Lull, the one phase the
    // operator plans in, and `travel_ms` stands only beside `reachable:
    // true` (`gateway.proto`'s `MapFeature`). Outside a Lull both are left
    // out (lane `mapw`): an absent `reachable` is withheld, not unreachable,
    // and an absent figure beside `reachable: true` is no walk of 0 ms, so
    // either is a row refused rather than read as a default.
    if row.get("reachable").is_none() {
        return Err(malformed(
            "get_map_summary",
            &format!("feature `{id}` carries no `reachable`: its travel is withheld"),
        ));
    }
    let reachable = bool_of(row, "reachable").map_err(misread)?;
    if reachable != row.get("travel_ms").is_some() {
        return Err(malformed(
            "get_map_summary",
            &format!(
                "feature `{id}`'s `travel_ms` does not stand exactly beside `reachable: true`"
            ),
        ));
    }
    let travel_ms = int_of(row, "travel_ms").map_err(misread)?;
    Ok(Feature {
        id: id.to_owned(),
        kind,
        grade,
        anchor: [axis("x")?, axis("y")?],
        live: bool_of(row, "live").map_err(misread)?,
        covered: bool_of(row, "covered").map_err(misread)?,
        travel_ms: reachable.then_some(travel_ms),
    })
}

/// The licences the briefing's `licences_held` holds. Each value is a
/// `gp.v1.Licence` in the wire's lower case, translated by
/// [`Wire::enum_name`]; the member is left out while the seat holds none,
/// which reads as proto3's empty list.
///
/// # Errors
///
/// `MALFORMED` for a member that is not a list of licence names the schema
/// knows: a licence the operator cannot read is not one it may guess at.
fn read_licences(briefing: &Json) -> Result<Vec<Licence>, Refused> {
    let mut licences = Vec::new();
    for held in
        array_of(briefing, "licences_held").map_err(|misread| misread.refused("get_briefing"))?
    {
        let licence = Wire::enum_name("gp.v1.Licence", Some(held))
            .as_deref()
            .and_then(pharmakos_proto::gp::v1::Licence::from_str_name)
            .and_then(Licence::of_wire)
            .ok_or_else(|| {
                malformed(
                    "get_briefing",
                    "a held licence that is no licence the schema names",
                )
            })?;
        if !licences.contains(&licence) {
            licences.push(licence);
        }
    }
    Ok(licences)
}

/// The last Push's own fire as the briefing tells it (`own_fire`, M5's
/// `study3`): the times its guns opened fire on its own and the assets of
/// its own its blasts held, added. 0 in the first round, which follows no
/// Push; `None` where the briefing leaves it out after one, since the record
/// does not hold it whole (it dropped lines, or was read from a save of
/// format version 9 or earlier).
///
/// # Errors
///
/// `MALFORMED` for a member that is not an object, or a count in it that
/// does not read or is below zero.
fn read_own_fire(briefing: &Json, round: u32) -> Result<Option<i64>, Refused> {
    let misread = |misread: Misread| misread.refused("get_briefing");
    let Some(fire) = briefing.get("own_fire") else {
        return Ok((round <= 1).then_some(0));
    };
    if !matches!(fire, Json::Object(_)) {
        return Err(malformed("get_briefing", "an own fire that is no object"));
    }
    let opened = int_of(fire, "fire_opened").map_err(misread)?;
    let blast_hits = int_of(fire, "blast_hits").map_err(misread)?;
    if opened < 0 || blast_hits < 0 {
        return Err(malformed("get_briefing", "an own-fire count below zero"));
    }
    opened
        .checked_add(blast_hits)
        .map(Some)
        .ok_or_else(|| malformed("get_briefing", "own-fire counts past the arithmetic"))
}

/// An enemy gun the briefing tells.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct KnownGun {
    /// Whose it was when it was seen.
    pub(crate) seat: u8,
    /// What it is.
    pub(crate) machine: KnownMachine,
    /// Where it stands, or stood when it was last seen.
    pub(crate) at: [i32; 3],
    /// The look the seat holds of it, which no play reads: a remembered gun
    /// is as good a target as one in sight.
    pub(crate) look: Look,
}

/// What a gun the briefing tells is, as far as a play reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum KnownMachine {
    /// A core's own gun, which stands where the core does.
    Core,
    /// A Sentry.
    Sentry,
    /// An autocannon or a mortar, which no play reads.
    Other,
}

/// The enemy guns the briefing tells (`known_guns`, M6's `tamp3`); none where
/// it leaves them out, which is how it says the seat knows of none.
///
/// # Errors
///
/// `MALFORMED` for a gun with no place, an owner that is no seat, a machine
/// this build does not name or a look that does not read ([`Look::of`]).
fn read_known_guns(briefing: &Json) -> Result<Vec<KnownGun>, Refused> {
    let misread = |misread: Misread| misread.refused("get_briefing");
    array_of(briefing, "known_guns")
        .map_err(misread)?
        .iter()
        .map(|gun| {
            let at = gun
                .get("at")
                .ok_or_else(|| malformed("get_briefing", "a known gun with no place"))?;
            Ok(KnownGun {
                seat: seat_of("get_briefing", text_of(gun, "owner").map_err(misread)?)?,
                machine: match text_of(gun, "machine").map_err(misread)? {
                    "core" => KnownMachine::Core,
                    "sentry" => KnownMachine::Sentry,
                    "autocannon" | "mortar" => KnownMachine::Other,
                    other => {
                        return Err(malformed(
                            "get_briefing",
                            &format!("a known gun `{other}` that is no machine"),
                        ));
                    }
                },
                at: location_voxel(at).map_err(misread)?,
                look: Look::of("get_briefing", "a known gun", gun)?,
            })
        })
        .collect()
}

/// The seat's scouts still out as the briefing tells them (`units_out`, M7's
/// `sense2-wire`): every row read and checked, and the scouts' added up over
/// their Stakes. `None` where it lists none, which is how it says none is out.
///
/// # Errors
///
/// `MALFORMED` for a row with no Stake; a kind that is no unit the operator
/// reads, or the commander, which is in no row; a count or a time that is not
/// a whole number above 0 that fits the wire's; a Stake and kind told twice;
/// or counts whose sum does not fit.
fn read_scouts_out(briefing: &Json) -> Result<Option<ScoutsOut>, Refused> {
    let misread = |misread: Misread| misread.refused("get_briefing");
    let unread = |message: &str| malformed("get_briefing", message);
    let above_zero = |row: &Json, key: &str, most: u32| {
        let found = int_of(row, key).map_err(misread)?;
        u32::try_from(found)
            .map_err(|_| unread(&format!("units out whose `{key}` does not fit")))
            .and_then(|found| {
                NonZeroU32::new(found)
                    .filter(|found| found.get() <= most)
                    .ok_or_else(|| {
                        unread(&format!(
                            "units out whose `{key}` is zero or past the wire's range"
                        ))
                    })
            })
    };
    let mut told: Vec<(&str, UnitKind)> = Vec::new();
    let mut scouts: Option<ScoutsOut> = None;
    for row in array_of(briefing, "units_out").map_err(misread)? {
        let home = text_of(row, "beacon_id").map_err(misread)?;
        if home.is_empty() {
            return Err(unread("units out that are homed to no Stake"));
        }
        let kind = match UnitKind::of_subtype(text_of(row, "subtype").map_err(misread)?) {
            Some(kind) if kind != UnitKind::Commander => kind,
            _ => return Err(unread("units out of a kind that goes out for no Stake")),
        };
        if told.contains(&(home, kind)) {
            return Err(unread("a Stake's units of one kind told out twice"));
        }
        told.push((home, kind));
        let count = above_zero(row, "count", u32::MAX)?;
        let longest_out_ms = above_zero(row, "longest_out_ms", i32::MAX.unsigned_abs())?;
        if kind != UnitKind::Scout {
            continue;
        }
        scouts = Some(match scouts {
            None => ScoutsOut {
                count,
                longest_out_ms,
            },
            Some(so_far) => ScoutsOut {
                count: so_far
                    .count
                    .checked_add(count.get())
                    .ok_or_else(|| unread("more scouts out than a count holds"))?,
                longest_out_ms: so_far.longest_out_ms.max(longest_out_ms),
            },
        });
    }
    Ok(scouts)
}

/// The seat's lines of study as the briefing tells them (`study`, M5's
/// `study2`): each line, whether it is open, and its benches.
///
/// # Errors
///
/// `MALFORMED` for a line the schema does not name, a line told twice, a
/// row or bench that does not read, a line of no steps, or steps held below
/// zero or past the line's length.
fn read_study(briefing: &Json) -> Result<Vec<Study>, Refused> {
    let misread = |misread: Misread| misread.refused("get_briefing");
    let mut lines: Vec<Study> = Vec::new();
    for row in array_of(briefing, "study").map_err(misread)? {
        let line = line_of(row.get("line")).ok_or_else(|| {
            malformed(
                "get_briefing",
                "a line of study that is no line the schema names",
            )
        })?;
        if lines.iter().any(|study| study.line == line) {
            return Err(malformed("get_briefing", "a line of study told twice"));
        }
        let held = int_of(row, "steps_held").map_err(misread)?;
        let steps = int_of(row, "steps").map_err(misread)?;
        if steps < 1 {
            return Err(malformed("get_briefing", "a line of study with no steps"));
        }
        if !(0..=steps).contains(&held) {
            return Err(malformed(
                "get_briefing",
                "a line of study holding steps below zero or past its length",
            ));
        }
        let mut benches = Vec::new();
        for bench in array_of(row, "benches").map_err(misread)? {
            benches.push(text_of(bench, "beacon_id").map_err(misread)?.to_owned());
        }
        lines.push(Study {
            line,
            open: held < steps,
            benches,
        });
    }
    Ok(lines)
}

/// The line a `gp.v1.BuildTarget.Line` member names, `None` for an absent,
/// unset or unknown one.
fn line_of(value: Option<&Json>) -> Option<Line> {
    match Wire::enum_name("gp.v1.BuildTarget.Line", value).as_deref() {
        Some("JUDGEMENT") => Some(Line::Judgement),
        Some("KIN") => Some(Line::Kin),
        _ => None,
    }
}

/// The look a beacon row tells: another seat's always one, the seat's own
/// (`mine`) none.
///
/// # Errors
///
/// `MALFORMED` for another seat's beacon whose look does not read
/// ([`Look::of`]), and for an own one told as a look, which the gateway never
/// tells: a seat knows its own as they stand.
fn look_of(row: &Json, mine: bool) -> Result<Option<Look>, Refused> {
    if !mine {
        return Look::of("list_beacons", "another seat's beacon", row).map(Some);
    }
    if Look::MEMBERS.iter().any(|member| row.get(member).is_some()) {
        return Err(malformed("list_beacons", "an own beacon told as a look"));
    }
    Ok(None)
}

/// Every beacon `list_beacons` shows, ascending by id, at most
/// [`PAGES_MAX`] pages.
///
/// # Errors
///
/// The refusal, and `MALFORMED` for a row that does not read.
fn read_beacons(wire: &mut Wire<'_, '_>, own: &str) -> Result<Vec<Beacon>, Refused> {
    let misread = |misread: Misread| misread.refused("list_beacons");
    let mut beacons: Vec<Beacon> = Vec::new();
    let mut cursor = String::new();
    for _ in 0..PAGES_MAX {
        let page = wire.call("list_beacons", object(vec![("cursor", string(&cursor))]))?;
        for row in array_of(&page, "beacons").map_err(misread)? {
            let at = row
                .get("at")
                .ok_or_else(|| malformed("list_beacons", "a beacon with no position"))?;
            let at = voxel(at).map_err(misread)?;
            let owner = text_of(row, "owner").map_err(misread)?;
            let mine = owner == own;
            let seat = seat_of("list_beacons", owner)?;
            let look = look_of(row, mine)?;
            // An own beacon's sphere radius, which the gateway always writes:
            // a radius of zero or less is no sphere, and an answer the
            // operator cannot plan a reach around.
            let sphere_radius_voxels = if mine {
                let radius = int_of(row, "sphere_radius_voxels").map_err(misread)?;
                if radius <= 0 {
                    return Err(malformed(
                        "list_beacons",
                        "an own beacon with no sphere radius",
                    ));
                }
                Some(radius)
            } else {
                None
            };
            let priority = Wire::enum_name(
                "gp.v1.InterfaceRow.QuartermasterPriority",
                row.get("priority"),
            )
            .as_deref()
            .and_then(Priority::of);
            let works = if mine {
                Works::of(row)?
            } else {
                Works::default()
            };
            beacons.push(Beacon {
                id: text_of(row, "beacon_id").map_err(misread)?.to_owned(),
                at,
                own: mine,
                seat,
                core: mine && bool_of(row, "core").map_err(misread)?,
                powered: mine && bool_of(row, "powered").map_err(misread)?,
                priority: if mine { priority } else { None },
                look,
                sphere_radius_voxels,
                works,
            });
        }
        text_of(&page, "next_cursor")
            .map_err(misread)?
            .clone_into(&mut cursor);
        if cursor.is_empty() {
            break;
        }
    }
    beacons.sort_by(|a, b| a.id.cmp(&b.id));
    beacons.dedup_by(|a, b| a.id == b.id);
    Ok(beacons)
}

/// What a COMPLETE `get_view` shows of who stands where: a view that did
/// not complete is no `Seen` at all ([`read_view`]), so nothing of a part
/// of a list reaches a reader.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Seen {
    commander: Option<[i32; 3]>,
    enemies: Vec<Enemy>,
    /// The kind of each Spire of the seat's own, finished or going up.
    own_spires: Vec<SpireKind>,
    standing_sentry: Option<StandingSentry>,
    own_structures: Vec<[i32; 3]>,
    /// Each gun with no arc of the seat's own and its danger area, as the
    /// view tells them (M3's `site`).
    gun_areas: Vec<GunArea>,
    /// Each own beacon's holdfast, by its `b_NN`.
    holds: Vec<(String, Hold)>,
    /// Each own beacon whose record holds an underwrite: a guarantor (M4,
    /// surety; the view's `underwritten`).
    underwritten: Vec<String>,
    /// The line of each Proving House of the seat's own, finished or going
    /// up (M5's `study3`; `ViewEntity.line`).
    houses: Vec<Line>,
}

#[cfg(test)]
impl Situation {
    /// A round of seat 0's for a play's own tests: its commander's place (a
    /// view that did not complete for `None`), what it lists and what it
    /// knows, and nothing else.
    pub(crate) fn of_places(
        commander: Option<[i32; 3]>,
        beacons: Vec<Beacon>,
        features: Vec<Feature>,
        known_guns: Vec<KnownGun>,
    ) -> Situation {
        Situation {
            seat: 0,
            round: 5,
            segment_ms: 480_000,
            match_seed: String::new(),
            map_size: [384, 384, 64],
            beacons,
            economy: Economy {
                treasury: 0,
                supply_kw: 0,
                draw_kw: 0,
            },
            features,
            view: commander.map(|at| Seen {
                commander: Some(at),
                enemies: Vec::new(),
                own_spires: Vec::new(),
                standing_sentry: None,
                own_structures: Vec::new(),
                gun_areas: Vec::new(),
                holds: Vec::new(),
                underwritten: Vec::new(),
                houses: Vec::new(),
            }),
            failed_steps: FailedSteps::Known(Vec::new()),
            templates: Vec::new(),
            licences: Vec::new(),
            own_fire: None,
            known_guns,
            scouts_out: None,
            study: Vec::new(),
        }
    }
}

/// A gun with no arc of the seat's own that a complete view shows, finished
/// or going up, with the danger area the view tells it
/// (`ViewEntity.reach_voxels` and `blast_voxels`, decisions-log item 307):
/// read by Easy's traffic rule ([`crate::site`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GunArea {
    /// The machine it is, as a rote names it: `autocannon`, `mortar`, or
    /// `core` for a core's own gun, told on the core's beacon.
    pub(crate) machine: &'static str,
    /// Where it stands.
    pub(crate) at: [i32; 3],
    /// Its reach in voxels; `None` when the view tells none.
    pub(crate) reach: Option<u32>,
    /// How far its shell's blast reaches past where it lands, in voxels; 0
    /// where the view tells none.
    pub(crate) blast: u32,
}

impl GunArea {
    /// How far from the gun its danger reaches, its reach widened by its
    /// blast; `None` when the view told no reach.
    pub(crate) fn radius(&self) -> Option<i64> {
        self.reach
            .and_then(|reach| i64::from(reach).checked_add(i64::from(self.blast)))
    }
}

/// A gun's danger area as the view tells it on `entity`: its reach, if any,
/// and its blast, 0 where none.
///
/// # Errors
///
/// `MALFORMED` for a reach or a blast that is not a whole number fitting a
/// `u32`.
fn area_of(entity: &Json) -> Result<(Option<u32>, u32), Refused> {
    let voxels = |value: i64| {
        u32::try_from(value)
            .map_err(|_| malformed("get_view", "a gun's danger area is not whole voxels"))
    };
    // No reach is told, not a reach of zero: the view sends none on a gun
    // whose reach it does not tell (decisions-log item 307).
    let reach = match entity.get("reach_voxels") {
        None => None,
        Some(value) => Some(voxels(crate::wire::int(value).ok_or_else(|| {
            malformed("get_view", "a gun's reach is not a whole number")
        })?)?),
    };
    // An absent blast is proto3's zero: a shell that bursts over nothing.
    let blast = voxels(
        crate::wire::int_of(entity, "blast_voxels")
            .map_err(|misread| misread.refused("get_view"))?,
    )?;
    Ok((reach, blast))
}

/// An own beacon's holdfast as the view tells its seat (S4's slice 2;
/// `ViewEntity.grade`, `pressed` and `entered`): what a hand may still do
/// there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Hold {
    /// The pressed record holds a commission, and with it the vouch (S4's
    /// slice 3): the Stake is on the seat's roll, joined or set apart.
    Commissioned,
    /// The pressed record holds the vouch and no commission.
    Vouched,
    /// A ward (M4, surety; `holdfast.md`, section 7): Vouched in force
    /// through the guarantors the view names, with no hand vouch on its
    /// record, so a commission or an underwrite there needs a vouch by hand
    /// first, and a vouch may be pressed.
    Ward,
    /// The Ledger has entered it and no hand has vouched it yet: a vouch
    /// may be pressed.
    Entered,
    /// Not yet entered, and not vouched: a vouch would be refused (E0517).
    NotEntered,
}

/// The holdfast of an own beacon's view entity: its pressed record, the
/// `pressed` grade where the view sends one higher than the grade in force,
/// the grade in force otherwise.
///
/// # Errors
///
/// `MALFORMED` for a beacon with no grade, a grade the operator has no name
/// for, or an unvouched beacon whose entry is not told, which the gateway
/// tells its own seat on every such beacon.
fn hold_of(entity: &Json) -> Result<Hold, Refused> {
    const GRADE: &str = "gp.api.v1.ViewEntity.Grade";
    // The ladder's rungs, lowest first: Unkeyed, Vouched, Commissioned.
    let named = |key: &str| -> Result<Option<u8>, Refused> {
        match entity.get(key) {
            None => Ok(None),
            Some(value) => match Wire::enum_name(GRADE, Some(value)).as_deref() {
                Some("COMMISSIONED") => Ok(Some(2)),
                Some("VOUCHED") => Ok(Some(1)),
                Some("UNKEYED") => Ok(Some(0)),
                _ => Err(malformed(
                    "get_view",
                    "a beacon of the seat's with a grade the operator does not name",
                )),
            },
        }
    };
    let in_force = named("grade")?
        .ok_or_else(|| malformed("get_view", "a beacon of the seat's carries no grade"))?;
    // No `pressed` when the record and the grade in force agree, and one no
    // higher than the grade in force is no answer the gateway gives.
    let record = match named("pressed")? {
        Some(pressed) if pressed > in_force => pressed,
        Some(_) => {
            return Err(malformed(
                "get_view",
                "a beacon of the seat's whose pressed grade is no higher than its grade in force",
            ));
        }
        None => in_force,
    };
    // A ward is told its guarantors, and only a ward is: Vouched in force,
    // the record no higher, so no `pressed` (`ViewEntity.guarantors`).
    let warded = match entity.get("guarantors") {
        None => false,
        Some(Json::Array(guarantors))
            if guarantors
                .iter()
                .all(|guarantor| matches!(guarantor, Json::String(_))) =>
        {
            !guarantors.is_empty()
        }
        Some(_) => {
            return Err(malformed(
                "get_view",
                "a beacon of the seat's whose guarantors are not a list",
            ));
        }
    };
    if warded {
        return if in_force == 1 && record == 1 {
            Ok(Hold::Ward)
        } else {
            Err(malformed(
                "get_view",
                "a beacon of the seat's told guarantors whose grade is not a ward's",
            ))
        };
    }
    match record {
        2 => return Ok(Hold::Commissioned),
        1 => return Ok(Hold::Vouched),
        _ => {}
    }
    match entity.get("entered") {
        Some(Json::Bool(true)) => Ok(Hold::Entered),
        Some(Json::Bool(false)) => Ok(Hold::NotEntered),
        _ => Err(malformed(
            "get_view",
            "a beacon of the seat's, not vouched, whose entry is not told",
        )),
    }
}

/// A Sentry of the seat's own that a complete view shows standing or going
/// up, with the way it faces (`ViewEntity.heading`, which every living
/// Sentry carries; a ruin is nobody's, and a destroyed one is not shown).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct StandingSentry {
    /// Its voxel, as the view places it and an install row's turn names it.
    pub(crate) at: [i32; 3],
    /// Quarter turns clockwise from north.
    pub(crate) facing: u32,
}

/// The quarter a Sentry's heading names, in the sim's units (65 536 to the
/// full turn, 0 east, 16 384 north): `None` for a heading that is not one of
/// the four, which no Sentry carries.
const fn quarter_of_heading(heading: i64) -> Option<u32> {
    match heading {
        16_384 => Some(0),
        0 => Some(1),
        49_152 => Some(2),
        32_768 => Some(3),
        _ => None,
    }
}

/// Whether a beacon is told as a guarantor (M4, surety): absent or `false`
/// is not one, and any value but a boolean is refused, never read as none.
fn underwritten_of(entity: &Json) -> Result<bool, Refused> {
    match entity.get("underwritten") {
        None | Some(Json::Bool(false)) => Ok(false),
        Some(Json::Bool(true)) => Ok(true),
        Some(_) => Err(malformed(
            "get_view",
            "a beacon whose `underwritten` is not true or false",
        )),
    }
}

/// Read the view to its complete page, taking the entities of every page on
/// the way: a list past one page is paged (S3's `outcap`). Its chunks are
/// not decoded: the ground is the gateway's.
///
/// # Errors
///
/// The refusal, and `MALFORMED` for an entity that does not read.
fn read_view(wire: &mut Wire<'_, '_>, own: &str) -> Result<Option<Seen>, Refused> {
    let misread = |misread: Misread| misread.refused("get_view");
    let mut seen = Seen {
        commander: None,
        enemies: Vec::new(),
        own_spires: Vec::new(),
        standing_sentry: None,
        own_structures: Vec::new(),
        gun_areas: Vec::new(),
        holds: Vec::new(),
        underwritten: Vec::new(),
        houses: Vec::new(),
    };
    let mut cursor = String::new();
    for _ in 0..PAGES_MAX {
        let page = wire.call("get_view", object(vec![("cursor", string(&cursor))]))?;
        // Read by what each thing is and where it stands, and never by its
        // id, from every page: a list past one page goes on over several,
        // each cut from the one list its listing took (S3's `outcap`).
        for entity in array_of(&page, "entities").map_err(misread)? {
            let at = entity
                .get("at")
                .ok_or_else(|| malformed("get_view", "an entity with no position"))?;
            let at = location_voxel(at).map_err(misread)?;
            let kind = Wire::enum_name("gp.api.v1.ViewEntity.Kind", entity.get("kind"));
            let subtype = text_of(entity, "subtype").map_err(misread)?;
            let owner = text_of(entity, "owner").map_err(misread)?;
            if owner == own {
                read_own(&mut seen, entity, (kind.as_deref(), subtype), at)?;
            } else if !owner.is_empty()
                && let Some(asset) = Asset::of(kind.as_deref(), subtype)?
            {
                seen.enemies.push(Enemy {
                    at,
                    asset,
                    seat: seat_of("get_view", owner)?,
                });
            }
        }
        if bool_of(&page, "complete").map_err(misread)? {
            seen.enemies.sort_unstable();
            return Ok(Some(seen));
        }
        text_of(&page, "next_cursor")
            .map_err(misread)?
            .clone_into(&mut cursor);
        if cursor.is_empty() {
            // Not complete and no page after it: asking again from the empty
            // cursor would read the first page twice.
            break;
        }
    }
    // Not complete within `PAGES_MAX` pages: no view, and nothing of the part read.
    Ok(None)
}

/// One entity of the seat's own the view shows, read into `seen`: its
/// structures and each gun's area, its beacons' grades and pledges, its
/// Spires, its Houses' lines (M5's `study3`), its Sentry and its commander.
///
/// # Errors
///
/// `MALFORMED` for an entity that does not read.
fn read_own(
    seen: &mut Seen,
    entity: &Json,
    (kind, subtype): (Option<&str>, &str),
    at: [i32; 3],
) -> Result<(), Refused> {
    let misread = |misread: Misread| misread.refused("get_view");
    if kind == Some("STRUCTURE") {
        seen.own_structures.push(at);
        let gun = match subtype {
            "autocannon" => Some("autocannon"),
            "mortar" => Some("mortar"),
            _ => None,
        };
        if let Some(gun) = gun {
            let (reach, blast) = area_of(entity)?;
            seen.gun_areas.push(GunArea {
                machine: gun,
                at,
                reach,
                blast,
            });
        }
    }
    if kind == Some("BEACON") {
        let id = text_of(entity, "id").map_err(misread)?.to_owned();
        if underwritten_of(entity)? {
            seen.underwritten.push(id.clone());
        }
        seen.holds.push((id, hold_of(entity)?));
        // A core's gun is told on its beacon: the one beacon the
        // view tells a reach on (decisions-log item 307).
        if let (Some(reach), blast) = area_of(entity)? {
            seen.gun_areas.push(GunArea {
                machine: "core",
                at,
                reach: Some(reach),
                blast,
            });
        }
    }
    if kind == Some("STRUCTURE") {
        seen.own_spires.extend(
            SpireKind::ALL
                .into_iter()
                .filter(|spire| spire.blueprint() == subtype),
        );
    }
    // Every House is told its line (`ViewEntity.line`, M5's
    // `study4a`): one that is not is an answer refused, never
    // read as no House.
    if kind == Some("STRUCTURE") && subtype == "proving_house" {
        let line = line_of(entity.get("line")).ok_or_else(|| {
            malformed(
                "get_view",
                "a Proving House of the seat's told no line the schema names",
            )
        })?;
        if !seen.houses.contains(&line) {
            seen.houses.push(line);
        }
    }
    if kind == Some("STRUCTURE") && subtype == "sentry" {
        let facing = entity
            .get("heading")
            .and_then(crate::wire::int)
            .and_then(quarter_of_heading)
            .ok_or_else(|| malformed("get_view", "a Sentry of the seat's carries no quarter"))?;
        // The least position when the view shows two, so the
        // answer does not hang on the order of the list.
        let standing = StandingSentry { at, facing };
        seen.standing_sentry = Some(match seen.standing_sentry {
            Some(held) if held.at <= at => held,
            _ => standing,
        });
    }
    if kind == Some("UNIT") && subtype == "commander" {
        // The least position when the view shows two, so the
        // answer does not hang on the order of the list.
        seen.commander = Some(match seen.commander {
            Some(held) => held.min(at),
            None => at,
        });
    }
    Ok(())
}

/// Whether [`Situation::read`] reads the seat's own failed route steps from
/// the last Push's feed: a built-in seat does, to notice a stone that failed
/// ([`crate::easy`]); an advisor does not, since it composes no stone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Steps {
    /// Read them.
    Read,
    /// Do not ask: [`FailedSteps::NotRead`].
    Skip,
}

/// One seat's own step lines, read in the feed's order: the route step
/// running, and whether a rule's body is (its steps are numbered in its body).
#[derive(Clone, Copy, Default)]
struct Running {
    step: Option<usize>,
    in_rule: bool,
}

/// `Step N started.`, the gateway's own words: the step's index from 0.
///
/// # Errors
///
/// `MALFORMED` for a line that does not read so: a step the operator cannot
/// number is not taken for another one.
fn started_index(text: &str) -> Result<usize, Refused> {
    let unread = || {
        malformed(
            "get_segment_feed",
            "a `step_started` line that names no step",
        )
    };
    let number = text
        .strip_prefix("Step ")
        .and_then(|rest| rest.strip_suffix(" started."))
        .ok_or_else(unread)?;
    number
        .parse::<usize>()
        .map_err(|_| unread())?
        .checked_sub(1)
        .ok_or_else(unread)
}

/// Which of this seat's own route steps failed in the last Push, from the
/// segment feed the Lull still holds: the Push's own (the gateway starts a
/// new feed when the next Push begins). An advisor asks for none
/// ([`Steps::Skip`]) and the feed is then not read at all.
///
/// The feed's digests count every kind over the whole segment, so the first
/// page says whether it shows the last Push at all (its `segment_ended`,
/// which every seat is shown) and how many of the seat's own steps failed (a
/// step's lines are told to its seat alone); only then are the lines read,
/// at most [`PAGES_MAX`] pages. A failed step is the one whose
/// `step_started` line came last outside a rule's body (`rule_fired` to
/// `rule_ended`).
///
/// Whether the seat's commander died is not read: a seat whose Keybearer
/// dies is defeated on that tick (decisions-log item 235) and plans no
/// further round, so a seat that is planning lost none.
///
/// What is not known is said, never read as "nothing happened": in a Lull
/// after the first whose feed shows no Push (one resumed from a save made
/// before the save carried the last Push) the failed steps are
/// [`PushUnread::Resumed`]; failures past the pages read are
/// [`PushUnread::PastPages`], with the failed steps that were seen kept.
///
/// # Errors
///
/// The refusal, and `MALFORMED` for an answer that does not read.
fn read_last_push(
    wire: &mut Wire<'_, '_>,
    round: u32,
    steps: Steps,
) -> Result<FailedSteps, Refused> {
    if steps == Steps::Skip {
        return Ok(FailedSteps::NotRead);
    }
    let misread = |misread: Misread| misread.refused("get_segment_feed");
    // The fullest page the detail ladder serves (256 events), so the bound
    // reaches as far into a busy Push as the page count allows.
    let feed = |cursor: &str| object(vec![("cursor", string(cursor)), ("detail", string("full"))]);
    let mut page = wire.call("get_segment_feed", feed(""))?;
    if counted(&page, SEGMENT_ENDED).map_err(misread)? == 0 {
        // No Push is shown: before the first round's Push there was none,
        // and after it the feed was not kept (a Lull resumed from a save
        // made before the save carried it).
        return Ok(if round > 1 {
            FailedSteps::Unread {
                seen: Vec::new(),
                why: PushUnread::Resumed,
            }
        } else {
            FailedSteps::Known(Vec::new())
        });
    }
    let failures = counted(&page, STEP_FAILED).map_err(misread)?;
    let mut failed: Vec<usize> = Vec::new();
    let mut failures_seen = 0_u64;
    if failures > 0 {
        let mut running = Running::default();
        for read in 1..=PAGES_MAX {
            for event in array_of(&page, "events").map_err(misread)? {
                let kind = text_of(event, "kind").map_err(misread)?;
                let text = text_of(event, "text").map_err(misread)?;
                match kind {
                    "rule_fired" => running.in_rule = true,
                    "rule_ended" => running.in_rule = false,
                    "step_started" if !running.in_rule => {
                        running.step = Some(started_index(text)?);
                    }
                    STEP_FAILED => {
                        if !running.in_rule
                            && let Some(index) = running.step
                            && !failed.contains(&index)
                        {
                            failed.push(index);
                        }
                        failures_seen = failures_seen.checked_add(1).ok_or_else(|| {
                            malformed("get_segment_feed", "a count of lines that does not fit")
                        })?;
                    }
                    _ => {}
                }
            }
            if failures_seen >= failures {
                break;
            }
            let cursor = text_of(&page, "next_cursor").map_err(misread)?.to_owned();
            if cursor.is_empty() || read == PAGES_MAX {
                break;
            }
            page = wire.call("get_segment_feed", feed(&cursor))?;
        }
    }
    failed.sort_unstable();
    Ok(if failures_seen < failures {
        FailedSteps::Unread {
            seen: failed,
            why: PushUnread::PastPages,
        }
    } else {
        FailedSteps::Known(failed)
    })
}

/// The feed's kind for a segment's end, the gateway's `segment_ended`: a
/// line every seat is shown, so a feed that counts none shows no Push.
const SEGMENT_ENDED: &str = "segment_ended";

/// The feed's kind for a step's failure, the gateway's `step_failed`.
const STEP_FAILED: &str = "step_failed";

/// How many lines of `kind` the feed's digests count over the whole segment.
///
/// # Errors
///
/// [`Misread`] for a digest that does not read, or a sum that does not fit.
fn counted(page: &Json, kind: &str) -> Result<u64, Misread> {
    let mut total: u64 = 0;
    for digest in array_of(page, "digests")? {
        for count in array_of(digest, "counts")? {
            if text_of(count, "kind")? == kind {
                let counted = u64::try_from(int_of(count, "count")?).map_err(|_| Misread {
                    key: String::from("count"),
                    wanted: "a count of zero or more",
                })?;
                total = total.checked_add(counted).ok_or_else(|| Misread {
                    key: String::from("count"),
                    wanted: "a count whose sum fits",
                })?;
            }
        }
    }
    Ok(total)
}

/// The template ids the library lists, ascending.
///
/// # Errors
///
/// The refusal, and `MALFORMED` for a listing that does not read.
fn read_templates(wire: &mut Wire<'_, '_>) -> Result<Vec<String>, Refused> {
    let misread = |misread: Misread| misread.refused("list_templates");
    let mut templates: Vec<String> = Vec::new();
    let mut cursor = String::new();
    for _ in 0..PAGES_MAX {
        let page = wire.call("list_templates", object(vec![("cursor", string(&cursor))]))?;
        for row in array_of(&page, "templates").map_err(misread)? {
            templates.push(text_of(row, "template_id").map_err(misread)?.to_owned());
        }
        text_of(&page, "next_cursor")
            .map_err(misread)?
            .clone_into(&mut cursor);
        if cursor.is_empty() {
            break;
        }
    }
    templates.sort_unstable();
    templates.dedup();
    Ok(templates)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **Own fire is read whole or refused** (M5's `study3`): the two counts
    /// added; 0 in the first round when the briefing leaves it out, and
    /// untold after; a member that is no object, or a count below zero, is
    /// refused, never read as 0.
    #[test]
    fn own_fire_is_read_whole_or_refused() {
        let read = |member: &str, round: u32| {
            read_own_fire(
                &pharmakos_proto::json::read(&format!("{{{member}}}")).expect("a briefing"),
                round,
            )
            .map_err(|error| error.code)
        };
        assert_eq!(read("", 1), Ok(Some(0)));
        assert_eq!(read("", 2), Ok(None));
        assert_eq!(
            read(r#""own_fire":{"fire_opened":2,"blast_hits":3}"#, 2),
            Ok(Some(5))
        );
        assert_eq!(read(r#""own_fire":{}"#, 2), Ok(Some(0)));
        for refused in [
            r#""own_fire":7"#,
            r#""own_fire":[]"#,
            r#""own_fire":{"fire_opened":-1}"#,
            r#""own_fire":{"blast_hits":"many"}"#,
        ] {
            assert_eq!(
                read(refused, 2),
                Err(String::from("MALFORMED")),
                "{refused}"
            );
        }
    }

    /// **A look is read whole, by what is left out, or refused** (M7's
    /// `sense3-picture`), on a beacon row and on a known gun alike: with no
    /// told age it was told as it was seen, with no word it is trusted, and
    /// an age or a word of the wrong shape or out of range is never read as
    /// either.
    #[test]
    fn a_look_is_read_whole_absent_or_refused() {
        let beacon = |members: &str| {
            let row = pharmakos_proto::json::read(&format!("{{{members}}}")).expect("a row");
            look_of(&row, false)
                .map(|look| look.expect("another seat's beacon is told by a look"))
                .map_err(|error| (error.method, error.code))
        };
        let gun = |members: &str| {
            let briefing = pharmakos_proto::json::read(&format!(
                r#"{{"known_guns":[{{"owner":"seat.1","machine":"sentry","at":{{"x":1,"y":2,"z":3}},{members}}}]}}"#
            ))
            .expect("a briefing");
            read_known_guns(&briefing)
                .map(|guns| guns.first().expect("the one gun").look)
                .map_err(|error| (error.method, error.code))
        };
        let look = |seen_age_ms, told_age_ms, unconfirmed| Look {
            seen_age_ms,
            told_age_ms,
            unconfirmed,
        };
        for (members, want) in [
            (
                r#""sighting_age_ms":9000,"told_age_ms":2000,"unconfirmed":true"#,
                look(9_000, 2_000, true),
            ),
            // Told on the tick asked, of a look 9 s old.
            (
                r#""sighting_age_ms":9000,"told_age_ms":0"#,
                look(9_000, 0, false),
            ),
            (r#""sighting_age_ms":9000"#, look(9_000, 9_000, false)),
            (r#""sighting_age_ms":0"#, look(0, 0, false)),
            (
                r#""sighting_age_ms":0,"unconfirmed":true"#,
                look(0, 0, true),
            ),
            (
                r#""sighting_age_ms":2147483647,"unconfirmed":false"#,
                look(2_147_483_647, 2_147_483_647, false),
            ),
        ] {
            assert_eq!(beacon(members), Ok(want), "{members}");
            assert_eq!(gun(members), Ok(want), "{members}");
        }
        for refused in [
            // No seen age, which every such row carries.
            r#""in_sight":false"#,
            r#""told_age_ms":2000"#,
            // Ages of the wrong shape or out of range.
            r#""sighting_age_ms":-1"#,
            r#""sighting_age_ms":"long""#,
            r#""sighting_age_ms":null"#,
            r#""sighting_age_ms":2147483648"#,
            r#""sighting_age_ms":9000,"told_age_ms":-1"#,
            r#""sighting_age_ms":9000,"told_age_ms":1.5"#,
            r#""sighting_age_ms":9000,"told_age_ms":null"#,
            r#""sighting_age_ms":9000,"told_age_ms":[2000]"#,
            // Told as it was seen is left out, and told before it is no look.
            r#""sighting_age_ms":9000,"told_age_ms":9000"#,
            r#""sighting_age_ms":9000,"told_age_ms":9001"#,
            r#""sighting_age_ms":0,"told_age_ms":0"#,
            // A word that is no boolean.
            r#""sighting_age_ms":9000,"unconfirmed":"yes""#,
            r#""sighting_age_ms":9000,"unconfirmed":1"#,
            r#""sighting_age_ms":9000,"unconfirmed":null"#,
        ] {
            let malformed = |method: &str| Err((method.to_owned(), String::from("MALFORMED")));
            assert_eq!(beacon(refused), malformed("list_beacons"), "{refused}");
            assert_eq!(gun(refused), malformed("get_briefing"), "{refused}");
        }
    }

    /// The seat's own beacon is told as it stands: one with a look's age or
    /// word is an answer refused, never one whose members are passed over.
    #[test]
    fn an_own_beacon_told_as_a_look_is_refused() {
        let read = |members: &str| {
            look_of(
                &pharmakos_proto::json::read(&format!("{{{members}}}")).expect("a row"),
                true,
            )
            .map_err(|error| error.code)
        };
        assert_eq!(read(r#""core":true"#), Ok(None));
        for refused in [
            r#""sighting_age_ms":0"#,
            r#""told_age_ms":0"#,
            r#""unconfirmed":true"#,
        ] {
            assert_eq!(read(refused), Err(String::from("MALFORMED")), "{refused}");
        }
    }

    /// **The scouts out are counted whole, over their Stakes, or refused**
    /// (M7's `sense3-picture`): none where the briefing lists none, or only
    /// other kinds; and a row that does not read is refused whatever its
    /// kind, never passed over.
    #[test]
    fn the_scouts_out_are_read_whole_absent_or_refused() {
        let read = |rows: &str| {
            read_scouts_out(
                &pharmakos_proto::json::read(&format!("{{{rows}}}")).expect("a briefing"),
            )
            .map(|scouts| scouts.map(|out| (out.count.get(), out.longest_out_ms.get())))
            .map_err(|error| error.code)
        };
        let rows = |rows: &[(&str, &str, &str, &str)]| {
            let rows: Vec<String> = rows
                .iter()
                .map(|(stake, kind, count, out)| {
                    format!(
                        r#"{{"beacon_id":"{stake}","subtype":"{kind}","count":{count},"longest_out_ms":{out}}}"#
                    )
                })
                .collect();
            format!(r#""units_out":[{}]"#, rows.join(","))
        };
        assert_eq!(read(""), Ok(None), "left out while none is out");
        assert_eq!(read(r#""units_out":[]"#), Ok(None));
        assert_eq!(
            read(&rows(&[("b_01", "scout", "2", "61000")])),
            Ok(Some((2, 61_000)))
        );
        assert_eq!(
            read(&rows(&[
                ("b_01", "raider", "4", "90000"),
                ("b_01", "scout", "2", "61000"),
                ("b_02", "scout", "1", "75000"),
            ])),
            Ok(Some((3, 75_000))),
            "over every Stake, since the first of them left, and no raider"
        );
        assert_eq!(read(&rows(&[("b_01", "raider", "4", "90000")])), Ok(None));
        for refused in [
            String::from(r#""units_out":2"#),
            String::from(r#""units_out":null"#),
            String::from(r#""units_out":[7]"#),
            String::from(r#""units_out":[{}]"#),
            rows(&[("", "scout", "2", "61000")]),
            rows(&[("b_01", "balloon", "2", "61000")]),
            rows(&[("b_01", "commander", "1", "61000")]),
            rows(&[("b_01", "scout", "0", "61000")]),
            rows(&[("b_01", "scout", "-1", "61000")]),
            rows(&[("b_01", "scout", "4294967296", "61000")]),
            rows(&[("b_01", "scout", "\"two\"", "61000")]),
            rows(&[("b_01", "scout", "2", "0")]),
            rows(&[("b_01", "scout", "2", "-1")]),
            rows(&[("b_01", "scout", "2", "2147483648")]),
            rows(&[("b_01", "scout", "2", "true")]),
            // A row of another kind is held to the same shape.
            rows(&[("b_01", "raider", "0", "61000")]),
            // A Stake's scouts told twice, and more than a count holds.
            rows(&[
                ("b_01", "scout", "2", "61000"),
                ("b_01", "scout", "1", "5000"),
            ]),
            rows(&[
                ("b_01", "scout", "4294967295", "61000"),
                ("b_02", "scout", "1", "5000"),
            ]),
        ] {
            assert_eq!(read(&refused), Err(String::from("MALFORMED")), "{refused}");
        }
    }

    /// **A line of study is read whole or refused** (M5's `study2`): open
    /// while it holds fewer steps than its length; a line of no steps, or
    /// steps held below zero or past its length, is refused.
    #[test]
    fn a_line_of_study_is_read_whole_or_refused() {
        let read = |held: i64, steps: i64| {
            read_study(
                &pharmakos_proto::json::read(&format!(
                    r#"{{"study":[{{"line":"judgement","steps_held":{held},"steps":{steps},"benches":[{{"beacon_id":"b_03"}}]}}]}}"#
                ))
                .expect("a briefing"),
            )
            .map(|lines| lines.into_iter().map(|line| (line.open, line.benches)).collect::<Vec<_>>())
            .map_err(|error| error.code)
        };
        assert_eq!(read(1, 4), Ok(vec![(true, vec![String::from("b_03")])]));
        assert_eq!(read(4, 4), Ok(vec![(false, vec![String::from("b_03")])]));
        for (held, steps) in [(0, 0), (-1, 4), (5, 4)] {
            assert_eq!(
                read(held, steps),
                Err(String::from("MALFORMED")),
                "{held} of {steps}"
            );
        }
    }

    /// The view's `proving_house` (M5), `sensor_spire` (M7) and `radio_mast`
    /// (M8) are structures the operator reads, never an answer it refuses as malformed.
    #[test]
    fn the_later_structures_are_ones_the_operator_reads() {
        for (subtype, kind) in [
            ("proving_house", StructureKind::ProvingHouse),
            ("sensor_spire", StructureKind::SensorSpire),
            ("radio_mast", StructureKind::RadioMast),
        ] {
            assert_eq!(
                Asset::of(Some("STRUCTURE"), subtype).map_err(|error| error.code),
                Ok(Some(Asset::Structure(kind)))
            );
        }
    }

    /// **Every structure the rules table gives a row is one the operator
    /// reads.** The view spells a structure's subtype as its row's name, so a
    /// kind the schema adds and this crate does not know would refuse every
    /// Lull in which one is in view. The beacon's row is a Stake, an entity
    /// kind of its own.
    #[test]
    fn every_structure_row_of_the_rules_is_a_subtype_the_operator_reads() {
        let schema = pharmakos_proto::descriptor::schema();
        let rows = schema
            .message("gp.v1.RulesTable.Structures")
            .expect("the structures block");
        let mut read = 0_usize;
        for field in &rows.fields {
            if field.type_name.trim_start_matches('.') != "gp.v1.RulesTable.StructureKind"
                || field.name == "beacon"
            {
                continue;
            }
            assert!(
                matches!(
                    Asset::of(Some("STRUCTURE"), &field.name),
                    Ok(Some(Asset::Structure(_)))
                ),
                "{}",
                field.name
            );
            read = read.saturating_add(1);
        }
        assert_eq!(read, 9, "a row for each kind but the wall and the cable");
    }

    /// **A guarantor is told by a boolean** (M4's `sur3`): absent or `false`
    /// is none, `true` is one, and any other value is refused, never read as
    /// none.
    #[test]
    fn underwritten_is_true_false_or_refused() {
        let read = |fields: &str| {
            underwritten_of(
                &pharmakos_proto::json::read(&format!(r#"{{"id":"b_01"{fields}}}"#))
                    .expect("an entity"),
            )
        };
        assert_eq!(read(""), Ok(false));
        assert_eq!(read(r#","underwritten":false"#), Ok(false));
        assert_eq!(read(r#","underwritten":true"#), Ok(true));
        for refused in [
            r#","underwritten":"yes""#,
            r#","underwritten":1"#,
            r#","underwritten":null"#,
        ] {
            assert!(
                matches!(read(refused), Err(ref error) if error.code == "MALFORMED"),
                "{refused}: {:?}",
                read(refused)
            );
        }
    }

    /// **A ward is read as one** (M4's `sur3`): a Stake told guarantors is
    /// Vouched in force through them with no hand vouch on its record; a
    /// guarantor list beside any other grade, or one that is not a list, is
    /// no answer the gateway gives, and is refused rather than guessed.
    #[test]
    fn a_ward_is_read_by_its_guarantors() {
        let hold = |fields: &str| {
            hold_of(
                &pharmakos_proto::json::read(&format!(r#"{{"id":"b_01",{fields}}}"#))
                    .expect("an entity"),
            )
        };
        assert_eq!(
            hold(r#""grade":"vouched","guarantors":["b_00"]"#),
            Ok(Hold::Ward)
        );
        assert_eq!(
            hold(r#""grade":"vouched","guarantors":[]"#),
            Ok(Hold::Vouched)
        );
        for refused in [
            r#""grade":"commissioned","guarantors":["b_00"]"#,
            r#""grade":"unkeyed","pressed":"vouched","guarantors":["b_00"]"#,
            r#""grade":"unkeyed","entered":true,"guarantors":["b_00"]"#,
            r#""grade":"vouched","guarantors":"b_00""#,
            r#""grade":"vouched","guarantors":[7]"#,
        ] {
            assert!(
                matches!(hold(refused), Err(ref error) if error.code == "MALFORMED"),
                "{refused}: {:?}",
                hold(refused)
            );
        }
    }

    /// **A Stake's record is read up to Commissioned** (S4's slice 3): the
    /// record is the `pressed` grade where the view sends one, the grade in
    /// force otherwise; a Stake set apart (Vouched in force, Commissioned
    /// pressed) is on the roll, and a grade the operator has no name for is
    /// refused, not read as Unkeyed.
    #[test]
    fn a_stakes_record_is_read_up_to_commissioned() {
        let hold = |fields: &str| {
            hold_of(
                &pharmakos_proto::json::read(&format!(r#"{{"id":"b_01",{fields}}}"#))
                    .expect("an entity"),
            )
        };
        assert_eq!(hold(r#""grade":"commissioned""#), Ok(Hold::Commissioned));
        assert_eq!(
            hold(r#""grade":"vouched","pressed":"commissioned""#),
            Ok(Hold::Commissioned)
        );
        assert_eq!(hold(r#""grade":"vouched""#), Ok(Hold::Vouched));
        assert_eq!(
            hold(r#""grade":"unkeyed","pressed":"vouched""#),
            Ok(Hold::Vouched)
        );
        assert_eq!(
            hold(r#""grade":"unkeyed","entered":true"#),
            Ok(Hold::Entered)
        );
        assert_eq!(
            hold(r#""grade":"unkeyed","entered":false"#),
            Ok(Hold::NotEntered)
        );
        assert!(hold(r#""grade":"sworn""#).is_err());
        assert!(hold(r#""grade":"unkeyed""#).is_err(), "an entry untold");
    }

    /// **Entities from every page** (S3's `outcap`): a list the gateway
    /// pages is read whole, the commander on the first page and an enemy on
    /// the completing one.
    #[test]
    fn the_view_is_read_from_every_page() {
        let page = |entities: &str, cursor: &str, complete: bool| {
            pharmakos_proto::json::read(&format!(
                r#"{{"result":{{"at_ms":0,"chunks":[],"entities":[{entities}],"next_cursor":"{cursor}","complete":{complete}}}}}"#
            ))
            .expect("a page")
        };
        let mut asked: Vec<String> = Vec::new();
        let mut call = |method: &str, params: Json| -> Json {
            assert_eq!(method, "get_view");
            let cursor = match params.get("cursor") {
                Some(Json::String(cursor)) => cursor.clone(),
                _ => String::new(),
            };
            asked.push(cursor.clone());
            match cursor.as_str() {
                "" => page(
                    r#"{"id":"u_1","kind":"unit","subtype":"commander","owner":"seat.0","at":{"x":1,"y":2,"z":3}}"#,
                    "next",
                    false,
                ),
                _ => page(
                    r#"{"id":"u_2","kind":"unit","subtype":"raider","owner":"seat.1","at":{"x":4,"y":5,"z":6}}"#,
                    "done",
                    true,
                ),
            }
        };
        let mut wire = Wire::new(&mut call);
        let seen = read_view(&mut wire, "seat.0")
            .expect("read")
            .expect("a complete view");
        assert_eq!(seen.commander, Some([1, 2, 3]), "from the first page");
        assert_eq!(seen.enemies.len(), 1, "from the completing page");
        assert_eq!(asked, vec![String::new(), String::from("next")]);
    }

    /// **A view that does not complete is no view** (S3's `outcap`, fix pass
    /// 1, item H): pages that never complete within `PAGES_MAX` give no
    /// `Seen` at all, so nothing of the entities read reaches a reader.
    #[test]
    fn a_view_that_never_completes_is_none() {
        let mut call = |_: &str, _: Json| -> Json {
            pharmakos_proto::json::read(
                r#"{"result":{"at_ms":0,"chunks":[],"entities":[{"id":"u_1","kind":"unit","subtype":"commander","owner":"seat.0","at":{"x":1,"y":2,"z":3}}],"next_cursor":"more","complete":false}}"#,
            )
            .expect("a page")
        };
        let mut wire = Wire::new(&mut call);
        assert!(
            read_view(&mut wire, "seat.0").expect("read").is_none(),
            "a part is not a view"
        );
        assert_eq!(wire.calls(), crate::easy::PAGES_MAX);
    }

    #[test]
    fn an_owner_is_read_in_the_gateways_one_spelling_only() {
        assert_eq!(seat_of("get_view", "seat.0"), Ok(0));
        assert_eq!(seat_of("get_view", "seat.12"), Ok(12));
        for owner in [
            "seat.x", "seat.+1", "seat.01", "seat.300", "seat.", "seat 1", "",
        ] {
            assert_eq!(
                seat_of("list_beacons", owner).map_err(|refused| refused.code),
                Err(String::from("MALFORMED")),
                "{owner}"
            );
        }
    }
}
