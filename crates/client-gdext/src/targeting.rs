// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Targeting's surfaces as the editor draws them: the features the map lists, the chip a
//! description shows, and the Lull's "this round" sentence (S1's plan, task `ui`;
//! `docs/design/targeting.md`, "Surfaces"; decisions-log items 127 (12) and 133 (3) (i)).
//!
//! **Every answer is the gateway's.** What a description reads now, how far it is, what
//! comes next, why it reads nothing, and what the playbook does this round are
//! `resolve_refs`', `get_map_summary`'s and `get_briefing`'s; "nearest" is ranked in the sim
//! and the gateway and never here (AGENTS.md section 3 rule 2, "never ranks", and rule 4).
//! What is left for this module is marshalling:
//!
//! * reading each answer into rows the panel draws ([`features_of`], [`chips_of`]);
//! * spelling a feature's name `vent_<x>_<y>` back into its kind and column, so the panel
//!   can say "Heat vent (120, 88)" through the string table ([`FeatureName`]) — the digits
//!   are kept as the text they were, never read as numbers;
//! * reading, out of the player's own text, whether a reference is a name or a description,
//!   so the chip says which (a lax walk, like the route's: it decides nothing, and the
//!   verdict on the file stays the verifier's);
//! * finding the gateway's "This round: ..." sentence at the end of the briefing's prose,
//!   where it rides until v1.1 gives it a field (item 133 (3) (i)).

use pharmakos_proto::gp::api::v1::map_feature::Kind;
use pharmakos_proto::gp::api::v1::{
    GetMapSummaryResponse, KnownGun, KnownStake, ResolveRefsResponse,
};
use pharmakos_proto::json::{self, Json};

use crate::enums;
use crate::error::BridgeError;
use crate::view::{LookAge, look_age_of, split_footer};

/// The words the gateway's "this round" sentence starts with
/// (`crates/gateway/src/strings.rs`, `this_round`). The client finds the sentence by them;
/// `tests/targeting.rs` reads the gateway's source and fails if they move there.
pub const THIS_ROUND_LEAD: &str = "This round: ";

/// The words the gateway's sentence of the units still out starts with
/// (`crates/gateway/src/strings.rs`, `units_out`), found and held as [`THIS_ROUND_LEAD`] is.
pub const UNITS_OUT_LEAD: &str = "Still out, their news not in yet: ";

/// What kind of feature a name or an answer names.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum FeatureKind {
    /// A heat vent, `vent_<x>_<y>`.
    Vent,
    /// A scrap seam, `seam_<x>_<y>`.
    Seam,
}

impl FeatureKind {
    /// The name GDScript looks the kind's words up by, and the prefix of a feature's id.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Vent => "vent",
            Self::Seam => "seam",
        }
    }

    /// The kind a name or a wire value spells: `vent`, `seam`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "vent" => Some(Self::Vent),
            "seam" => Some(Self::Seam),
            _ => None,
        }
    }
}

/// A feature's name spelt back into its parts: `vent_120_88` is a vent at column
/// `(120, 88)`. The column stays the text the name carried; the panel puts it into a
/// sentence and computes nothing with it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FeatureName {
    /// The name as the gateway wrote it.
    pub id: String,
    /// Vent or seam.
    pub kind: FeatureKind,
    /// The anchor column's x, as the name spells it.
    pub x: String,
    /// The anchor column's y, as the name spells it.
    pub y: String,
}

impl FeatureName {
    /// The parts of `id`, `vent_<x>_<y>` or `seam_<x>_<y>`. `None` for anything else, which
    /// the panel shows as the raw id rather than a column it cannot read.
    #[must_use]
    pub fn parse(id: &str) -> Option<Self> {
        let mut parts = id.split('_');
        let kind = FeatureKind::from_name(parts.next()?)?;
        let x = parts.next()?;
        let y = parts.next()?;
        let digits = |part: &str| {
            // An optional leading `-`: one byte, so the split is on a boundary.
            let (_, unsigned) = part.split_at(usize::from(part.starts_with('-')));
            !unsigned.is_empty() && unsigned.bytes().all(|byte| byte.is_ascii_digit())
        };
        if parts.next().is_some() || !digits(x) || !digits(y) {
            return None;
        }
        Some(Self {
            id: id.to_owned(),
            kind,
            x: x.to_owned(),
            y: y.to_owned(),
        })
    }
}

/// One feature as `get_map_summary` lists it: what the editor's vent click needs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Feature {
    /// Its name, `vent_<x>_<y>`, as a playbook writes it.
    pub id: String,
    /// Vent or seam.
    pub kind: FeatureKind,
    /// The generation anchor column, sim axes (x east, y north).
    pub x: i32,
    /// The generation anchor column, sim axes (x east, y north).
    pub y: i32,
    /// Whether one of the seat's own living beacons covers it, as the gateway said.
    pub covered: bool,
    /// Whether the feature is still there, as the gateway said.
    pub live: bool,
}

/// The features a `get_map_summary` answer lists, in its order. A feature of a kind this
/// build has no name for is left out: the editor offers nothing it cannot write.
///
/// # Errors
///
/// [`BridgeError::Schema`] when the answer is not a `GetMapSummaryResponse`.
pub fn features_of(result: &Json) -> Result<Vec<Feature>, BridgeError> {
    let (body, _) = split_footer(result);
    let response: GetMapSummaryResponse =
        json::decode_json(&enums::canonical("gp.api.v1.GetMapSummaryResponse", &body))?;
    Ok(response
        .features
        .into_iter()
        .filter_map(|feature| {
            let kind = match Kind::try_from(feature.kind) {
                Ok(Kind::Vent) => FeatureKind::Vent,
                Ok(Kind::Seam) => FeatureKind::Seam,
                _ => return None,
            };
            Some(Feature {
                id: feature.feature_id,
                kind,
                x: feature.x,
                y: feature.y,
                covered: feature.covered,
                live: feature.live,
            })
        })
        .collect())
}

/// Which site arm a reference sits under, which says where "nearest" is measured from
/// (`gp.v1.FeatureRef.Rank`'s comment; `docs/design/targeting.md`, "Nearest").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChipArm {
    /// `covering`: from the commander's column when the step starts.
    Covering,
    /// `on`: from the target beacon's anchor, or the site `covering` chose.
    On,
    /// A pointer this build cannot place.
    Other,
}

impl ChipArm {
    /// The name GDScript looks the chip's closing words up by.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Covering => "covering",
            Self::On => "on",
            Self::Other => "other",
        }
    }
}

/// What the player wrote at a reference: a name, a description, or "the feature this
/// beacon was placed to cover".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChipForm {
    /// `feature_id`: a name, read when the step starts.
    Name,
    /// `vent` or `seam`: a description, ranked when the step starts.
    Description,
    /// `covered {}`: binds as a name at deploy.
    Covered,
    /// The text could not be read at the pointer.
    Unknown,
}

impl ChipForm {
    /// The name GDScript looks the chip's closing words up by.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Description => "description",
            Self::Covered => "covered",
            Self::Unknown => "unknown",
        }
    }
}

/// One candidate on a chip: a feature and the travel to it, as the gateway answered.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChipFeature {
    /// The feature's name.
    pub id: String,
    /// Its parts, when the name is one this build can spell.
    pub name: Option<FeatureName>,
    /// Travel from the origin in the player's words, the gateway's rendered figure
    /// (`travel_text`, "41 s", S3's `fixq`): drawn as sent, so the client does no time maths.
    pub travel_text: String,
}

/// One chip: what one reference in the file reads now (targeting.md, "Surfaces": "now: Heat
/// vent (120, 88) · 14 s · next (150, 20) · 16 s — nearest by travel from the commander,
/// read when the step starts").
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Chip {
    /// The reference's JSON Pointer, as the gateway wrote it.
    pub pointer: String,
    /// The route step it is in, numbered from 1 as `render_plan` numbers steps; `None` for
    /// a reference outside the route.
    pub step: Option<usize>,
    /// The site arm it sits under.
    pub arm: ChipArm,
    /// What the player wrote there.
    pub form: ChipForm,
    /// What it reads now; `None` when it reads nothing.
    pub now: Option<ChipFeature>,
    /// The candidate after it in the gateway's rank order, when there is one.
    pub next: Option<ChipFeature>,
    /// Why it reads nothing, spelt as the feed spells a step failure; empty when it reads.
    pub failure: String,
    /// How many features matched before reachability was asked.
    pub matched: u32,
    /// Whether a route reaches what it reads from its origin, as the gateway answered
    /// (`ResolvedRef.reachable`): false when it reads nothing, or reads a named feature the
    /// origin cannot reach, and then `now`'s travel time means nothing and is not drawn.
    pub reachable: bool,
}

/// The chips of one `resolve_refs` answer, in the file's order, for the playbook `text`
/// they were asked about.
///
/// "Next" is the candidate listed after the one the reference reads: the gateway lists the
/// candidates in rank order and the pick is the first with a legal site, so the pick need
/// not be first ([`pharmakos_proto::gp::api::v1::ResolvedRef`]); nothing here ranks.
///
/// # Errors
///
/// [`BridgeError::Schema`] when the answer is not a `ResolveRefsResponse`.
pub fn chips_of(result: &Json, text: &str) -> Result<Vec<Chip>, BridgeError> {
    let (body, _) = split_footer(result);
    let response: ResolveRefsResponse =
        json::decode_json(&enums::canonical("gp.api.v1.ResolveRefsResponse", &body))?;
    let document = crate::editor::lax_document(text);
    Ok(response
        .refs
        .into_iter()
        .map(|reference| {
            let now = (!reference.feature_id.is_empty()).then(|| ChipFeature {
                name: FeatureName::parse(&reference.feature_id),
                id: reference.feature_id.clone(),
                travel_text: reference.travel_text.clone(),
            });
            let pick = reference
                .candidates
                .iter()
                .position(|candidate| candidate.feature_id == reference.feature_id);
            let after = pick.map_or(0, |index| index.saturating_add(1));
            let next = reference
                .candidates
                .get(after..)
                .and_then(|rest| {
                    rest.iter()
                        .find(|candidate| candidate.feature_id != reference.feature_id)
                })
                .filter(|_| now.is_some())
                .map(|candidate| ChipFeature {
                    id: candidate.feature_id.clone(),
                    name: FeatureName::parse(&candidate.feature_id),
                    travel_text: candidate.travel_text.clone(),
                });
            let form = document
                .as_ref()
                .and_then(|document| at_pointer(document, &reference.pointer))
                .map_or(ChipForm::Unknown, form_of);
            Chip {
                step: step_of(&reference.pointer),
                arm: arm_of(&reference.pointer),
                form,
                now,
                next,
                failure: reference.failure,
                matched: reference.matched,
                reachable: reference.reachable,
                pointer: reference.pointer,
            }
        })
        .collect())
}

/// Whether the playbook `text` holds any feature reference (`covering` or `on`) anywhere,
/// so `resolve_refs` is worth asking. Read laxly: a text this walk cannot read holds none,
/// and the verifier still has the last word on it.
#[must_use]
pub fn has_feature_refs(text: &str) -> bool {
    fn walk(value: &Json) -> bool {
        match value {
            Json::Object(entries) => entries
                .iter()
                .any(|(key, value)| key == "covering" || key == "on" || walk(value)),
            Json::Array(items) => items.iter().any(walk),
            _ => false,
        }
    }
    crate::editor::lax_document(text).is_some_and(|document| walk(&document))
}

/// What an Attack beacon's `target` names, as the player wrote it (`gp.v1.AttackTarget`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum AttackAim {
    /// A fixed voxel, sim axes (x east, y north, z up).
    Voxel([i32; 3]),
    /// An enemy beacon by the name the player wrote (`e_NN`), which the map draws over the
    /// beacon the view shows under that id, if it shows one.
    Beacon(String),
    /// An enemy beacon chosen by a selector when the attack runs: the sim's ranking, so
    /// nothing is drawn on the map.
    Selector,
    /// "The enemy commander", from the seat's last sighting: the sim's reading, so nothing
    /// is drawn on the map.
    EnemyCommander,
    /// A target this lax walk cannot read; the verifier has the last word on it.
    Unknown,
}

impl AttackAim {
    /// The name GDScript looks the target's words up by.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Voxel(_) => "voxel",
            Self::Beacon(_) => "beacon",
            Self::Selector => "selector",
            Self::EnemyCommander => "enemy_commander",
            Self::Unknown => "unknown",
        }
    }
}

/// One Attack beacon's target, found in the player's text.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AttackMark {
    /// The `target`'s JSON Pointer in the file.
    pub pointer: String,
    /// The route step it is written in, numbered from 1 as `render_plan` numbers steps;
    /// `None` outside the route.
    pub step: Option<usize>,
    /// What it names.
    pub aim: AttackAim,
}

/// Every Attack beacon's target in the playbook `text`, in the file's order: an `attack`
/// object's `target`, wherever the text writes one (a placement's initial mandate, a
/// visit's settings row). So the editor can draw what an Attack beacon will go for (S2's
/// plan, task `view`).
///
/// Read laxly, like the route's targets ([`crate::editor::route_waypoints`]): it decides
/// nothing, a target this walk cannot read is [`AttackAim::Unknown`] and is not drawn, and
/// the verdict on the file is the verifier's. A selector and "the enemy commander" are
/// drawn as words only, because where they point is the sim's to read when the attack runs
/// (AGENTS.md section 3 rule 2, "never ranks"). A text that is not JSON once its comments
/// are gone names none.
#[must_use]
pub fn attack_targets(text: &str) -> Vec<AttackMark> {
    fn walk(value: &Json, pointer: &mut String, out: &mut Vec<AttackMark>) {
        match value {
            Json::Object(entries) => {
                for (key, child) in entries {
                    let mark = pointer.len();
                    pointer.push('/');
                    pointer.push_str(&key.replace('~', "~0").replace('/', "~1"));
                    if key == "attack"
                        && let Some(target) = child.get("target")
                    {
                        let at = format!("{pointer}/target");
                        out.push(AttackMark {
                            step: step_of(&at),
                            aim: aim_of(target),
                            pointer: at,
                        });
                    } else {
                        walk(child, pointer, out);
                    }
                    pointer.truncate(mark);
                }
            }
            Json::Array(items) => {
                for (index, child) in items.iter().enumerate() {
                    let mark = pointer.len();
                    pointer.push('/');
                    pointer.push_str(&index.to_string());
                    walk(child, pointer, out);
                    pointer.truncate(mark);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Some(document) = crate::editor::lax_document(text) {
        walk(&document, &mut String::new(), &mut out);
    }
    out
}

/// `gp.v1.BeaconRef`'s selector arms, in both of proto JSON's spellings: a `beacon` that
/// writes one of these is a selector, and one that writes neither a name nor a selector
/// is a target this walk cannot read.
const SELECTOR_ARMS: &[&str] = &[
    "safest",
    "nearest",
    "weakest",
    "most_threatened",
    "mostThreatened",
];

/// What one `gp.v1.AttackTarget` object names, in either of proto JSON's spellings.
fn aim_of(target: &Json) -> AttackAim {
    if let Some(voxel) = target.get("voxel") {
        return voxel_aim(voxel);
    }
    if target.get("enemy_commander").is_some() || target.get("enemyCommander").is_some() {
        return AttackAim::EnemyCommander;
    }
    let Some(beacon) = target.get("beacon") else {
        return AttackAim::Unknown;
    };
    match beacon.get("beacon_id").or_else(|| beacon.get("beaconId")) {
        Some(Json::String(id)) => AttackAim::Beacon(id.clone()),
        None if SELECTOR_ARMS.iter().any(|arm| beacon.get(arm).is_some()) => AttackAim::Selector,
        Some(_) | None => AttackAim::Unknown,
    }
}

/// A `gp.v1.Voxel` object as an aim. An absent axis is zero, which is proto3 JSON's own
/// rule for an unwritten integer; an axis that is not a whole number reads as
/// [`AttackAim::Unknown`], not as zero.
fn voxel_aim(voxel: &Json) -> AttackAim {
    match voxel_axes(voxel) {
        Some(at) => AttackAim::Voxel(at),
        None => AttackAim::Unknown,
    }
}

/// Where one Build target in the player's text goes, as the text writes it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum BuildAnchor {
    /// A fixed voxel, sim axes.
    Voxel([i32; 3]),
    /// `on` a feature by its name, as written.
    On(String),
    /// A cable between two beacons, by the ids written as its anchor's `beacon_anchor` and its
    /// `cable_to` (S4's slice 3).
    Cable([String; 2]),
    /// An anchor this lax walk cannot read (a description, a shape it does not know): not drawn.
    Unknown,
}

impl BuildAnchor {
    /// The name GDScript reads.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Voxel(_) => "voxel",
            Self::On(_) => "on",
            Self::Cable(_) => "cable",
            Self::Unknown => "unknown",
        }
    }
}

/// One `gp.v1.BuildTarget` found in the player's text (S3's `fixp`, P6b finding 7).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BuildMark {
    /// The target's JSON Pointer in the file.
    pub pointer: String,
    /// The route step it is written in, numbered from 1; `None` outside the route.
    pub step: Option<usize>,
    /// Its blueprint id as written, never checked against a catalogue here.
    pub blueprint: String,
    /// Where it goes.
    pub anchor: BuildAnchor,
    /// A wall's box as written, its two corners, sim axes; `None` when the target writes none or
    /// this walk cannot read it.
    pub wall_box: Option<[[i32; 3]; 2]>,
    /// Its rotation's quarter turns as written, for the arc the editor draws at a planned Sentry
    /// (decisions-log item 256): 0, proto3's north, when unwritten, and `None` when what is
    /// written is no whole number in a `u32`, so no arc is drawn for it. Drawn, never judged: a
    /// rotation past 3 is the verifier's to refuse.
    pub facing: Option<u32>,
}

/// Every Build target in the playbook `text`, in the file's order: an `add_build_target` row's
/// `target`, and each of a Build mandate's `targets[]` (a placement's initial mandate, a visit's
/// `set_mandate`), read by the shape and not by the mandate's name, in either of proto JSON's spellings. So the editor can mark where each
/// will go in the Lull (S3's `fixp`, P6b finding 7: nothing drew them).
///
/// Read laxly, like [`attack_targets`]: it decides nothing, an anchor this walk cannot read is
/// [`BuildAnchor::Unknown`] and is not drawn, the blueprint is as written, and the verdict on the
/// file is the verifier's. A text that is not JSON once its comments are gone names none.
#[must_use]
pub fn build_targets(text: &str) -> Vec<BuildMark> {
    fn walk(value: &Json, pointer: &mut String, out: &mut Vec<BuildMark>) {
        match value {
            Json::Object(entries) => {
                for (key, child) in entries {
                    let mark = pointer.len();
                    pointer.push('/');
                    pointer.push_str(&key.replace('~', "~0").replace('/', "~1"));
                    let row = key == "add_build_target" || key == "addBuildTarget";
                    if row && let Some(target) = child.get("target") {
                        out.push(build_mark(format!("{pointer}/target"), target));
                    } else if key == "targets"
                        && let Json::Array(targets) = child
                    {
                        // `gp.v1.BuildSettings.targets`, the one `targets` the schema has: read by
                        // its shape, so no mandate is named here.
                        for (index, target) in targets.iter().enumerate() {
                            out.push(build_mark(format!("{pointer}/{index}"), target));
                        }
                    } else {
                        walk(child, pointer, out);
                    }
                    pointer.truncate(mark);
                }
            }
            Json::Array(items) => {
                for (index, child) in items.iter().enumerate() {
                    let mark = pointer.len();
                    pointer.push('/');
                    pointer.push_str(&index.to_string());
                    walk(child, pointer, out);
                    pointer.truncate(mark);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Some(document) = crate::editor::lax_document(text) {
        walk(&document, &mut String::new(), &mut out);
    }
    out
}

/// One `gp.v1.BuildTarget` object at `pointer`, read laxly.
fn build_mark(pointer: String, target: &Json) -> BuildMark {
    let blueprint = match target
        .get("blueprint_id")
        .or_else(|| target.get("blueprintId"))
    {
        Some(Json::String(id)) => id.clone(),
        Some(_) | None => String::new(),
    };
    let beacon_id = |reference: Option<&Json>| match reference.and_then(|reference| {
        reference
            .get("beacon_id")
            .or_else(|| reference.get("beaconId"))
    }) {
        Some(Json::String(id)) => Some(id.clone()),
        Some(_) | None => None,
    };
    let near = beacon_id(target.get("anchor").and_then(|anchor| {
        anchor
            .get("beacon_anchor")
            .or_else(|| anchor.get("beaconAnchor"))
    }));
    let far = beacon_id(target.get("cable_to").or_else(|| target.get("cableTo")));
    let anchor = match (near, far, target.get("anchor")) {
        (Some(near), Some(far), _) => BuildAnchor::Cable([near, far]),
        (_, _, Some(anchor)) => match anchor.get("voxel") {
            Some(voxel) => match voxel_axes(voxel) {
                Some(at) => BuildAnchor::Voxel(at),
                None => BuildAnchor::Unknown,
            },
            None => match anchor
                .get("on")
                .and_then(|on| on.get("feature_id").or_else(|| on.get("featureId")))
            {
                Some(Json::String(id)) => BuildAnchor::On(id.clone()),
                Some(_) | None => BuildAnchor::Unknown,
            },
        },
        (_, _, None) => BuildAnchor::Unknown,
    };
    let wall_box = target
        .get("wall_box")
        .or_else(|| target.get("wallBox"))
        .and_then(|area| Some([voxel_axes(area.get("min")?)?, voxel_axes(area.get("max")?)?]));
    let facing = match target
        .get("rotation_quarter_turns")
        .or_else(|| target.get("rotationQuarterTurns"))
    {
        None => Some(0),
        // A number that is no `u32` names no facing to draw: no arc.
        Some(Json::Number(text)) => text.parse::<u32>().ok(),
        Some(_) => None,
    };
    BuildMark {
        facing,
        step: step_of(&pointer),
        pointer,
        blueprint,
        anchor,
        wall_box,
    }
}

/// One `install_rote` row's turn the playbook writes: the tower it names and the facing asked,
/// so the editor draws the arc a planned turn leaves (decisions-log item 256).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TurnMark {
    /// The turn's JSON Pointer in the file.
    pub pointer: String,
    /// The tower's voxel as written, sim axes.
    pub tower: [i32; 3],
    /// The facing's quarter turns as written: 0, proto3's north, when unwritten, and `None`
    /// when what is written is no whole number in a `u32`, so no arc is drawn for it.
    pub facing: Option<u32>,
}

/// Every turn the playbook `text` writes, in the file's order: an `install_rote` row's `turn`,
/// in either of proto JSON's spellings. Read laxly, like [`build_targets`]: a turn whose tower
/// this walk cannot read is not listed, and whether the turn names a Sentry, and which way it
/// may face, is the verifier's and the gateway's. A text that is not JSON once its comments
/// are gone names none.
#[must_use]
pub fn planned_turns(text: &str) -> Vec<TurnMark> {
    fn walk(value: &Json, pointer: &mut String, out: &mut Vec<TurnMark>) {
        match value {
            Json::Object(entries) => {
                for (key, child) in entries {
                    let mark = pointer.len();
                    pointer.push('/');
                    pointer.push_str(&key.replace('~', "~0").replace('/', "~1"));
                    let row = key == "install_rote" || key == "installRote";
                    if row
                        && let Some(turn) = child.get("turn")
                        && let Some(tower) = turn.get("tower").and_then(voxel_axes)
                    {
                        let facing = match turn
                            .get("rotation_quarter_turns")
                            .or_else(|| turn.get("rotationQuarterTurns"))
                        {
                            None => Some(0),
                            // A number that is no `u32` names no facing to draw: no arc.
                            Some(Json::Number(text)) => text.parse::<u32>().ok(),
                            Some(_) => None,
                        };
                        out.push(TurnMark {
                            pointer: format!("{pointer}/turn"),
                            tower,
                            facing,
                        });
                    } else {
                        walk(child, pointer, out);
                    }
                    pointer.truncate(mark);
                }
            }
            Json::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    let mark = pointer.len();
                    pointer.push('/');
                    pointer.push_str(&index.to_string());
                    walk(item, pointer, out);
                    pointer.truncate(mark);
                }
            }
            _ => {}
        }
    }
    let Some(document) = crate::editor::lax_document(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    walk(&document, &mut String::new(), &mut out);
    out
}

/// Every beacon the playbook `text` vouches for by hand, by its `b_NN`, in the file's order and
/// once each: the beacon an interface names (`beacon.beacon_id`, in either of proto JSON's
/// spellings) whose rows hold a `press` of kind `VOUCH` (by name or by its number, 1). Read
/// laxly, like [`planned_turns`], so the visit menu offers no second vouch where the text
/// already holds one (S4's slice 2): whether the vouch can work is the verifier's. A text that
/// is not JSON once its comments are gone names none.
#[must_use]
pub fn planned_vouches(text: &str) -> Vec<String> {
    planned_presses(text, PressKind::Vouch)
}

/// A press row's kind, as `gp.v1.PressRow.Kind` names it (S4's slices 2 and 3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PressKind {
    /// `VOUCH`, 1.
    Vouch,
    /// `COMMISSION`, 2: on the roll by hand.
    Commission,
    /// `STRIKE`, 3: struck from the roll by hand.
    Strike,
    /// `UNDERWRITE`, 4: a pledge by hand that makes the Stake a guarantor (M4's surety).
    Underwrite,
    /// `SCAN`, 5: a scan by hand, which mends what was stripped and ends a doubt (M6's
    /// `tamp1`).
    Scan,
}

impl PressKind {
    /// Its name in proto JSON.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Vouch => "VOUCH",
            Self::Commission => "COMMISSION",
            Self::Strike => "STRIKE",
            Self::Underwrite => "UNDERWRITE",
            Self::Scan => "SCAN",
        }
    }

    /// Its number in proto JSON.
    const fn number(self) -> &'static str {
        match self {
            Self::Vouch => "1",
            Self::Commission => "2",
            Self::Strike => "3",
            Self::Underwrite => "4",
            Self::Scan => "5",
        }
    }
}

/// Every beacon the playbook `text` presses `kind` at, by its `b_NN`, in the file's order and
/// once each: the beacon an interface names (`beacon.beacon_id`, in either of proto JSON's
/// spellings) whose rows hold a `press` of that kind (by name or by its number). Read laxly,
/// like [`planned_turns`], so the visit menu offers no second press of a kind where the text
/// already holds one (S4's slices 2 and 3): whether the press can work is the verifier's. A text
/// that is not JSON once its comments are gone names none.
#[must_use]
pub fn planned_presses(text: &str, kind: PressKind) -> Vec<String> {
    fn presses(rows: &Json, kind: PressKind) -> bool {
        let Json::Array(rows) = rows else {
            return false;
        };
        rows.iter().any(
            |row| match row.get("press").and_then(|press| press.get("kind")) {
                Some(Json::String(named)) => named == kind.name(),
                Some(Json::Number(number)) => number == kind.number(),
                _ => false,
            },
        )
    }
    fn walk(value: &Json, kind: PressKind, out: &mut Vec<String>) {
        match value {
            Json::Object(entries) => {
                let beacon = value
                    .get("beacon")
                    .and_then(|beacon| beacon.get("beacon_id").or_else(|| beacon.get("beaconId")));
                if let (Some(Json::String(id)), Some(rows)) = (beacon, value.get("rows"))
                    && presses(rows, kind)
                    && !out.contains(id)
                {
                    out.push(id.clone());
                }
                for (_, child) in entries {
                    walk(child, kind, out);
                }
            }
            Json::Array(items) => {
                for item in items {
                    walk(item, kind, out);
                }
            }
            _ => {}
        }
    }
    let Some(document) = crate::editor::lax_document(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    walk(&document, kind, &mut out);
    out
}

/// A `gp.v1.Voxel` object's axes. An absent axis is zero, proto3 JSON's own rule for an
/// unwritten integer; an axis that is not a whole number in an `i32` reads as none.
fn voxel_axes(voxel: &Json) -> Option<[i32; 3]> {
    let axis = |name: &str| -> Option<i32> {
        match voxel.get(name) {
            None => Some(0),
            Some(Json::Number(lexeme) | Json::String(lexeme)) => lexeme.parse::<i32>().ok(),
            Some(_) => None,
        }
    };
    Some([axis("x")?, axis("y")?, axis("z")?])
}

/// The gateway's "This round: ..." sentence, found at the end of a Lull briefing's prose
/// (decisions-log item 133 (3) (i): it rides `get_briefing`'s prose, for the seat's own
/// token, until v1.1 publishes a field for it). `None` when the prose carries none, which
/// is what the gateway sends when the playbook reads the map nowhere on its route.
#[must_use]
pub fn this_round_of(prose: &str) -> Option<String> {
    prose
        .rfind(THIS_ROUND_LEAD)
        .and_then(|at| prose.get(at..))
        .map(str::to_owned)
}

/// The gateway's sentence of the seat's units still out, found in a Lull briefing's prose, up to
/// the round's own after it ([`this_round_of`]; M7's `sense4-own`). `rows` is whether the answer
/// carries `units_out`, which the gateway sends exactly with the sentence; `None` without them.
///
/// # Errors
///
/// [`BridgeError::View`] for the rows without the sentence.
pub fn units_out_of(prose: &str, rows: bool) -> Result<Option<String>, BridgeError> {
    if !rows {
        return Ok(None);
    }
    let from = prose
        .find(UNITS_OUT_LEAD)
        .and_then(|at| prose.get(at..))
        .ok_or_else(|| {
            BridgeError::View("the briefing counts units still out and does not say so".to_owned())
        })?;
    let said = match from.split_once(THIS_ROUND_LEAD) {
        Some((said, _)) => said,
        None => from,
    };
    Ok(Some(said.trim_end().to_owned()))
}

/// An enemy gun the seat remembers and does not see now, as the Lull's briefing tells it
/// (`GetBriefingResponse.known_guns`; M6's `tamp4b`): drawn as a memory, and a click on it can
/// ask for the visit that strips it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RememberedGun {
    /// Whose it was when it was seen.
    pub owner: String,
    /// What it is, as the gateway names a machine: `sentry`, `core`.
    pub machine: String,
    /// Where it stood, in the sim's axes.
    pub at: [i32; 3],
    /// How old the seat's look at it is, and whether it is trusted, as sent.
    pub look: LookAge,
}

/// The guns the briefing tells that the seat does not see now, in the order sent: one the
/// gateway says is in sight (`in_sight`) is on the view already.
///
/// # Errors
///
/// [`BridgeError::Rpc`] for a gun with no owner, no machine or no place, or of an age
/// [`look_age_of`] refuses: it could be drawn nowhere the gateway said.
pub fn remembered_guns(guns: &[KnownGun]) -> Result<Vec<RememberedGun>, BridgeError> {
    let refused = |why: &str| BridgeError::Rpc(format!("get_briefing told a known gun {why}"));
    let mut out = Vec::new();
    for gun in guns {
        let look = look_age_of(
            gun.sighting_age_ms,
            gun.told_age_ms,
            gun.age_step,
            gun.unconfirmed,
        )
        .map_err(refused)?;
        let at = gun.at.as_ref().ok_or_else(|| refused("with no place"))?;
        if gun.owner.is_empty() || gun.machine.is_empty() {
            return Err(refused("with no owner or no machine"));
        }
        if !gun.in_sight {
            out.push(RememberedGun {
                owner: gun.owner.clone(),
                machine: gun.machine.clone(),
                at: [at.x, at.y, at.z],
                look,
            });
        }
    }
    Ok(out)
}

/// An enemy Stake, not a core, the seat remembers and does not see now, as the Lull's briefing
/// tells it (`GetBriefingResponse.known_stakes`; `known2`, decisions-log item 350): drawn as a
/// memory, and a click on it can ask for the visit that strips it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RememberedStake {
    /// Whose it was when it was seen.
    pub owner: String,
    /// The seat's own handle for it, as the gateway sent it: `e_03`.
    pub name: String,
    /// Where it stood, in the sim's axes.
    pub at: [i32; 3],
    /// How old the seat's look at it is, and whether it is trusted, as sent.
    pub look: LookAge,
}

/// The Stakes the briefing tells that the seat does not see now, in the order sent: one the
/// gateway says is in sight (`in_sight`) is on the view already.
///
/// # Errors
///
/// [`BridgeError::Rpc`] for a Stake with no owner, no name or no place, or of an age
/// [`look_age_of`] refuses: it could be drawn nowhere the gateway said.
pub fn remembered_stakes(stakes: &[KnownStake]) -> Result<Vec<RememberedStake>, BridgeError> {
    let refused = |why: &str| BridgeError::Rpc(format!("get_briefing told a known Stake {why}"));
    let mut out = Vec::new();
    for stake in stakes {
        let look = look_age_of(
            stake.sighting_age_ms,
            stake.told_age_ms,
            stake.age_step,
            stake.unconfirmed,
        )
        .map_err(refused)?;
        let at = stake.at.as_ref().ok_or_else(|| refused("with no place"))?;
        if stake.owner.is_empty() || stake.name.is_empty() {
            return Err(refused("with no owner or no name"));
        }
        if !stake.in_sight {
            out.push(RememberedStake {
                owner: stake.owner.clone(),
                name: stake.name.clone(),
                at: [at.x, at.y, at.z],
                look,
            });
        }
    }
    Ok(out)
}

/// The route step a pointer is in, numbered from 1.
fn step_of(pointer: &str) -> Option<usize> {
    let token = pointer
        .strip_prefix("/declarative/route/")?
        .split('/')
        .next()?;
    token.parse::<usize>().ok()?.checked_add(1)
}

/// The site arm a pointer ends in.
fn arm_of(pointer: &str) -> ChipArm {
    match pointer.rsplit('/').next() {
        Some("covering") => ChipArm::Covering,
        Some("on") => ChipArm::On,
        _ => ChipArm::Other,
    }
}

/// What a `FeatureRef` object holds.
fn form_of(reference: &Json) -> ChipForm {
    if reference.get("feature_id").is_some() || reference.get("featureId").is_some() {
        ChipForm::Name
    } else if reference.get("covered").is_some() {
        ChipForm::Covered
    } else if reference.get("vent").is_some() || reference.get("seam").is_some() {
        ChipForm::Description
    } else {
        ChipForm::Unknown
    }
}

/// The value at an RFC 6901 JSON Pointer.
pub(crate) fn at_pointer<'a>(document: &'a Json, pointer: &str) -> Option<&'a Json> {
    if pointer.is_empty() {
        return Some(document);
    }
    let mut here = document;
    for token in pointer.strip_prefix('/')?.split('/') {
        let token = token.replace("~1", "/").replace("~0", "~");
        here = match here {
            Json::Object(_) => here.get(&token)?,
            Json::Array(items) => items.get(token.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(here)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::AgeStep;
    use pharmakos_proto::gp::api::v1::remembered_contact;

    /// **A planned cable is read by its two Stakes** (S4's slice 3): a Build target whose anchor
    /// is a `beacon_anchor` and which names a `cable_to` is a cable between the two, and a
    /// commission press names its beacon.
    #[test]
    fn a_planned_cable_is_read_by_its_two_stakes() {
        let text = r#"{"route":[{"interface":{"beacon":{"beacon_id":"b_00"},"rows":[
            {"add_build_target":{"target":{"blueprint_id":"cable",
              "anchor":{"beacon_anchor":{"beacon_id":"b_00"}},"cable_to":{"beacon_id":"b_02"}}}},
            {"press":{"kind":"COMMISSION"}}]}}]}"#;
        let marks = build_targets(text);
        assert_eq!(marks.len(), 1, "{marks:?}");
        assert_eq!(
            marks.first().map(|mark| &mark.anchor),
            Some(&BuildAnchor::Cable(["b_00".to_owned(), "b_02".to_owned()]))
        );
        assert_eq!(planned_presses(text, PressKind::Commission), ["b_00"]);
        // Each kind by name and by number, and no kind read as another.
        let pressed = r#"{"route":[
            {"interface":{"beacon":{"beacon_id":"b_01"},"rows":[{"press":{"kind":"VOUCH"}}]}},
            {"interface":{"beacon":{"beacon_id":"b_02"},"rows":[{"press":{"kind":2}}]}},
            {"interface":{"beacon":{"beacon_id":"b_03"},"rows":[{"press":{"kind":"STRIKE"}}]}},
            {"interface":{"beacon":{"beacon_id":"b_04"},"rows":[{"press":{"kind":3}}]}},
            {"interface":{"beacon":{"beacon_id":"b_05"},"rows":[{"press":{"kind":"COMMISSION"}}]}},
            {"interface":{"beacon":{"beacon_id":"b_06"},"rows":[{"press":{"kind":"UNDERWRITE"}}]}},
            {"interface":{"beacon":{"beacon_id":"b_07"},"rows":[{"press":{"kind":4}}]}}]}"#;
        assert_eq!(planned_presses(pressed, PressKind::Vouch), ["b_01"]);
        assert_eq!(
            planned_presses(pressed, PressKind::Commission),
            ["b_02", "b_05"]
        );
        assert_eq!(
            planned_presses(pressed, PressKind::Strike),
            ["b_03", "b_04"]
        );
        assert_eq!(
            planned_presses(pressed, PressKind::Underwrite),
            ["b_06", "b_07"]
        );
    }

    /// The look the two tests below tell each row by: its step is the one sent, whatever its age.
    fn a_minute_old(seen_ms: u32) -> LookAge {
        LookAge {
            seen_ms,
            told_ms: Some(30_000),
            step: AgeStep::AMinute,
            unconfirmed: true,
        }
    }

    /// The remembered guns (M6's `tamp4b`): each as told but one in live vision, which the view
    /// draws; and a gun the briefing never tells is refused.
    #[test]
    fn the_remembered_guns_are_the_ones_out_of_sight() {
        let gun = |age: i32, in_sight: bool| KnownGun {
            owner: "seat.1".to_owned(),
            machine: "sentry".to_owned(),
            at: Some(pharmakos_proto::gp::v1::Voxel { x: 4, y: 5, z: 6 }),
            sighting_age_ms: age,
            in_sight,
            told_age_ms: Some(30_000),
            unconfirmed: true,
            age_step: remembered_contact::AgeStep::AMinute.into(),
        };
        // One in sight is the view's; one remembered is drawn, even at an age of 0, which a
        // sighting made on the tick the Lull began has out of sight too.
        let told = |age_ms| RememberedGun {
            owner: "seat.1".to_owned(),
            machine: "sentry".to_owned(),
            at: [4, 5, 6],
            look: a_minute_old(age_ms),
        };
        assert_eq!(
            remembered_guns(&[gun(0, true), gun(0, false), gun(45_000, false)]),
            Ok(vec![told(0), told(45_000)])
        );
        let damages: [fn(&mut KnownGun); 6] = [
            |one| one.owner.clear(),
            |one| one.machine.clear(),
            |one| one.at = None,
            |one| one.sighting_age_ms = -1,
            |one| one.told_age_ms = Some(-1),
            |one| one.age_step = 0,
        ];
        for damage in damages {
            let mut one = gun(0, true);
            damage(&mut one);
            assert!(
                matches!(
                    remembered_guns(std::slice::from_ref(&one)),
                    Err(BridgeError::Rpc(_))
                ),
                "{one:?}"
            );
        }
    }

    /// The remembered Stakes (`known2`): each as told but one in live vision, which the view
    /// draws; and a Stake the briefing never tells is refused.
    #[test]
    fn the_remembered_stakes_are_the_ones_out_of_sight() {
        let stake = |age: i32, in_sight: bool| KnownStake {
            owner: "seat.1".to_owned(),
            name: "e_03".to_owned(),
            at: Some(pharmakos_proto::gp::v1::Voxel { x: 4, y: 5, z: 6 }),
            sighting_age_ms: age,
            in_sight,
            told_age_ms: Some(30_000),
            unconfirmed: true,
            age_step: remembered_contact::AgeStep::AMinute.into(),
        };
        // One in sight is the view's; one remembered is drawn, even at an age of 0, which a
        // sighting made on the tick the Lull began has out of sight too.
        let told = |age_ms| RememberedStake {
            owner: "seat.1".to_owned(),
            name: "e_03".to_owned(),
            at: [4, 5, 6],
            look: a_minute_old(age_ms),
        };
        assert_eq!(
            remembered_stakes(&[stake(0, true), stake(0, false), stake(45_000, false)]),
            Ok(vec![told(0), told(45_000)])
        );
        let damages: [fn(&mut KnownStake); 6] = [
            |one| one.owner.clear(),
            |one| one.name.clear(),
            |one| one.at = None,
            |one| one.sighting_age_ms = -1,
            |one| one.told_age_ms = Some(-1),
            |one| one.age_step = 0,
        ];
        for damage in damages {
            let mut one = stake(0, true);
            damage(&mut one);
            assert!(
                matches!(
                    remembered_stakes(std::slice::from_ref(&one)),
                    Err(BridgeError::Rpc(_))
                ),
                "{one:?}"
            );
        }
    }

    /// **The planned vouches are read as written** (S4's slice 2): a vouch press by name or by
    /// number, once per beacon, in the file's order; no strike where none is written.
    #[test]
    fn the_planned_vouches_are_read_as_written() {
        let text = r#"// a vouch, a number-spelt vouch, a turn and a repeat
            {"declarative": {"route": [
              {"interface": {"beacon": {"beacon_id": "b_00"}, "rows": [{"press": {"kind": "VOUCH"}}]}},
              {"interface": {"beacon": {"beaconId": "b_02"}, "rows": [{"press": {"kind": 1}}]}},
              {"interface": {"beacon": {"beacon_id": "b_03"}, "rows": [{"install_rote": {"turn": {}}}]}},
              {"interface": {"beacon": {"beacon_id": "b_00"}, "rows": [{"press": {"kind": "VOUCH"}}]}}
            ]}}"#;
        assert_eq!(planned_vouches(text), ["b_00", "b_02"]);
        assert!(planned_vouches("not json").is_empty());
        assert!(planned_presses(text, PressKind::Strike).is_empty());
    }

    /// **The planned turns are read as written** (decisions-log item 256): each `install_rote`
    /// row's turn, in either spelling, with its tower and facing; north when the facing is left
    /// out; a facing that is no `u32` names none; a turn with no readable tower and a row with no
    /// turn are not listed.
    #[test]
    fn the_planned_turns_are_read_as_written() {
        let text = r#"{"declarative":{"route":[{"interface":{"rows":[
            {"install_rote":{"turn":{"tower":{"x":20,"y":20,"z":12},"rotation_quarter_turns":2}}},
            {"installRote":{"turn":{"tower":{"x":22,"y":20,"z":12}}}},
            {"install_rote":{"turn":{"tower":{"x":24,"y":20,"z":12},"rotation_quarter_turns":-1}}},
            {"install_rote":{"turn":{"rotation_quarter_turns":1}}},
            {"install_rote":{"rote":{"id":"r"}}}
        ]}}]}}"#;
        let turns = planned_turns(text);
        assert_eq!(
            turns
                .iter()
                .map(|turn| (turn.tower, turn.facing))
                .collect::<Vec<_>>(),
            [
                ([20, 20, 12], Some(2)),
                ([22, 20, 12], Some(0)),
                ([24, 20, 12], None),
            ]
        );
        assert_eq!(
            turns.first().map(|turn| turn.pointer.as_str()),
            Some("/declarative/route/0/interface/rows/0/install_rote/turn")
        );
        assert!(planned_turns("not json").is_empty());
    }

    /// **Every Build target in the text is read for its mark** (S3's `fixp`, P6b finding 7): an
    /// `add_build_target` row's voxel, a placement's mandate's targets with an `on` anchor and a
    /// wall's box, and an anchor this walk cannot read, kept and not drawn.
    #[test]
    fn every_build_target_is_read_for_its_mark() {
        type Seen<'a> = (
            Option<usize>,
            &'a str,
            &'a BuildAnchor,
            Option<[[i32; 3]; 2]>,
        );
        let text = r#"{"declarative":{"route":[
            {"label":"p","place_beacon":{"at":{"voxel":{"x":1,"y":2,"z":3}},"initial":{"build":{"targets":[
                {"blueprint_id":"generator","anchor":{"on":{"feature_id":"vent_120_88"}}},
                {"blueprintId":"wall","anchor":{"voxel":{"x":10,"y":11,"z":4}},"wallBox":{"min":{"x":10,"y":11,"z":3},"max":{"x":14,"y":11,"z":7}}}
            ]}}}},
            {"label":"v","interface":{"beacon":{"beacon_id":"b_00"},"rows":[
                {"add_build_target":{"target":{"blueprint_id":"autocannon","anchor":{"voxel":{"x":40,"y":41}}}}},
                {"add_build_target":{"target":{"blueprint_id":"mortar","anchor":{"on":{"vent":{}}}}}}
            ]}}
        ]}}"#;
        let marks = build_targets(text);
        let seen: Vec<Seen<'_>> = marks
            .iter()
            .map(|mark| {
                (
                    mark.step,
                    mark.blueprint.as_str(),
                    &mark.anchor,
                    mark.wall_box,
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                (
                    Some(1),
                    "generator",
                    &BuildAnchor::On("vent_120_88".to_owned()),
                    None
                ),
                (
                    Some(1),
                    "wall",
                    &BuildAnchor::Voxel([10, 11, 4]),
                    Some([[10, 11, 3], [14, 11, 7]])
                ),
                (
                    Some(2),
                    "autocannon",
                    &BuildAnchor::Voxel([40, 41, 0]),
                    None
                ),
                (Some(2), "mortar", &BuildAnchor::Unknown, None),
            ]
        );
        assert_eq!(
            marks.first().map(|mark| mark.pointer.as_str()),
            Some("/declarative/route/0/place_beacon/initial/build/targets/0")
        );
        assert!(build_targets("not json").is_empty());
        assert_eq!(
            build_targets(
                r#"{"a":{"add_build_target":{"target":{"anchor":{"voxel":{"x":"half"}}}}}}"#
            )
            .first()
            .map(|mark| (mark.step, mark.anchor.clone())),
            Some((None, BuildAnchor::Unknown))
        );
    }

    #[test]
    fn a_feature_name_is_spelt_back_into_its_kind_and_column() {
        let name = FeatureName::parse("vent_120_88").expect("a vent");
        assert_eq!(name.kind, FeatureKind::Vent);
        assert_eq!((name.x.as_str(), name.y.as_str()), ("120", "88"));
        assert_eq!(
            FeatureName::parse("seam_3_400").map(|name| name.kind),
            Some(FeatureKind::Seam)
        );
        for not_a_name in ["vent_1", "vent_1_2_3", "pit_1_2", "vent_a_2", "vent__2", ""] {
            assert_eq!(FeatureName::parse(not_a_name), None, "{not_a_name}");
        }
    }

    const COVERING: &str = r#"{
  // a comment the walk ignores
  "declarative": {"route": [
    {"label": "a", "place_beacon": {"at": {"covering": {"vent": {"rank": "NEAREST", "coverage": "UNCOVERED"}}},
      "initial": {"mandate": {"build": {"targets": [{"anchor": {"on": {"covered": {}}}}]}}}}},
    {"label": "b", "place_beacon": {"at": {"covering": {"feature_id": "vent_150_20"}}}}
  ]}
}"#;

    #[test]
    fn a_chip_is_the_gateways_pick_with_the_next_candidate_after_it() {
        let answer = json::read(
            r#"{"refs":[
              {"pointer":"/declarative/route/0/place_beacon/at/covering","feature_id":"vent_120_88","travel_ms":14000,"travel_text":"14 s",
               "candidates":[{"feature_id":"vent_9_9","travel_ms":9000,"travel_text":"9 s"},{"feature_id":"vent_120_88","travel_ms":14000,"travel_text":"14 s"},{"feature_id":"vent_150_20","travel_ms":16000,"travel_text":"16 s"}],
               "matched":3,"failure":"","reachable":true},
              {"pointer":"/declarative/route/0/place_beacon/initial/mandate/build/targets/0/anchor/on","feature_id":"vent_120_88","travel_ms":13000,
               "candidates":[{"feature_id":"vent_120_88","travel_ms":13000}],"matched":1,"failure":"","reachable":true},
              {"pointer":"/declarative/route/1/place_beacon/at/covering","feature_id":"","travel_ms":0,
               "candidates":[],"matched":3,"failure":"no_target"}
            ],"_status":{"phase":"lull","round":1}}"#,
        )
        .expect("json");
        let chips = chips_of(&answer, COVERING).expect("a ResolveRefsResponse");
        assert_eq!(chips.len(), 3);
        let first = chips.first().expect("one");
        assert_eq!(first.step, Some(1));
        assert!(first.reachable, "the gateway said the pick is reached");
        assert_eq!(first.arm, ChipArm::Covering);
        assert_eq!(first.form, ChipForm::Description);
        assert_eq!(
            first
                .now
                .as_ref()
                .map(|now| (now.id.as_str(), now.travel_text.as_str())),
            Some(("vent_120_88", "14 s"))
        );
        assert_eq!(
            first
                .next
                .as_ref()
                .map(|next| (next.id.as_str(), next.travel_text.as_str())),
            Some(("vent_150_20", "16 s")),
            "next is the one listed after the pick, not the first listed"
        );
        let second = chips.get(1).expect("two");
        assert_eq!((second.arm, second.form), (ChipArm::On, ChipForm::Covered));
        assert_eq!(second.next, None, "one candidate has no next");
        let third = chips.get(2).expect("three");
        assert_eq!(third.step, Some(2));
        assert_eq!(third.form, ChipForm::Name);
        assert_eq!(third.now, None);
        assert_eq!(third.next, None);
        assert_eq!((third.failure.as_str(), third.matched), ("no_target", 3));
        assert!(
            !third.reachable,
            "a reference that reads nothing reaches nothing"
        );
    }

    #[test]
    fn only_a_text_with_a_covering_or_an_on_is_worth_resolving() {
        assert!(has_feature_refs(COVERING));
        assert!(!has_feature_refs(
            r#"{"declarative":{"route":[{"label":"go_1","move":{"to":{"voxel":{"x":1,"y":2,"z":3}}}}]}}"#
        ));
        assert!(!has_feature_refs("not json at all"));
        assert!(
            !has_feature_refs(r#"{"declarative":{"route":[{"label":"on","on_fail":{}}]}}"#),
            "a key that starts with `on` is not `on`"
        );
    }

    /// Every Attack beacon's target is found where the text writes it, named, fixed,
    /// described or the enemy commander, in either spelling, and nothing is ranked.
    #[test]
    fn an_attack_beacons_target_is_read_where_the_text_writes_it() {
        let text = r#"{
  // the targets the editor draws
  "declarative": {"route": [
    {"label": "a", "place_beacon": {"at": {"voxel": {"x": 1, "y": 2, "z": 3}},
      "initial": {"mandate": {"attack": {"target": {"beacon": {"beacon_id": "e_03"}}}}}}},
    {"label": "b", "place_beacon": {"at": {"voxel": {"x": 4, "y": 5, "z": 6}},
      "initial": {"mandate": {"attack": {"target": {"voxel": {"x": 200, "y": 40}}}}}}},
    {"label": "c", "place_beacon": {"at": {"voxel": {"x": 7, "y": 8, "z": 9}},
      "initial": {"mandate": {"attack": {"target": {"enemyCommander": {}}}}}}},
    {"label": "d", "place_beacon": {"at": {"voxel": {"x": 7, "y": 8, "z": 9}},
      "initial": {"mandate": {"attack": {"target": {"beacon": {"nearest": {}}}}}}}},
    {"label": "e", "place_beacon": {"at": {"voxel": {"x": 7, "y": 8, "z": 9}},
      "initial": {"mandate": {"attack": {"target": {"voxel": {"x": "east"}}}}}}},
    {"label": "f", "place_beacon": {"at": {"voxel": {"x": 7, "y": 8, "z": 9}},
      "initial": {"mandate": {"attack": {"target": {"beacon": {}}}}}}}
  ]}
}"#;
        let marks = attack_targets(text);
        let aims: Vec<&AttackAim> = marks.iter().map(|mark| &mark.aim).collect();
        assert_eq!(
            aims,
            [
                &AttackAim::Beacon("e_03".to_owned()),
                &AttackAim::Voxel([200, 40, 0]),
                &AttackAim::EnemyCommander,
                &AttackAim::Selector,
                &AttackAim::Unknown,
                &AttackAim::Unknown,
            ]
        );
        let first = marks.first().expect("one");
        assert_eq!(
            first.pointer,
            "/declarative/route/0/place_beacon/initial/mandate/attack/target"
        );
        assert_eq!(first.step, Some(1));
        assert!(attack_targets("not json").is_empty());
        assert!(
            attack_targets(COVERING).is_empty(),
            "no Attack beacon, no target"
        );
    }

    #[test]
    fn this_round_is_the_briefings_last_sentence_when_it_has_one() {
        let prose = "Round 1 of 3, the Lull. Your score is $ 320. This round: step 2 places a \
                     new beacon near (150, 20), $ 60.";
        assert_eq!(
            this_round_of(prose).as_deref(),
            Some("This round: step 2 places a new beacon near (150, 20), $ 60.")
        );
        assert_eq!(this_round_of("Round 1 of 3, the Lull."), None);
    }

    #[test]
    fn the_units_still_out_are_the_gateways_sentence_of_them() {
        let out = "Still out, their news not in yet: 2 scouts of b_02, the first gone 41 s ago.";
        let before = "Round 2 of 3, the Lull. You stand first of 3.";
        for after in ["", " This round: step 2 places a new beacon."] {
            let prose = format!("{before} {out}{after}");
            assert_eq!(
                units_out_of(&prose, true).expect("told"),
                Some(out.to_owned())
            );
        }
        assert_eq!(units_out_of(before, false).expect("none out"), None);
        let error = units_out_of(before, true).expect_err("rows and no sentence");
        assert!(matches!(error, BridgeError::View(_)), "{error}");
    }
}
