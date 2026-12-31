// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The view feed, decoded: a `get_view` result in, chunks on the drain queue out.
//!
//! Terrain and entities reach the client from ONE gateway method, `get_view` (skeleton
//! plan T16a; decisions-log item 107 (5)). An empty cursor asks for a keyframe, which is the
//! whole generated map (item 107 (1), confirmed as item 108 (1)); any other cursor asks what
//! changed for this viewer since the view the cursor came from. This module is the client's
//! half of that contract, and it is **marshalling**:
//!
//! 1. the result text is read against the schema (`gp.api.v1.GetViewResponse`), with the
//!    `_status` footer split off first because the footer is an envelope concern and not a
//!    field of the message;
//! 2. each chunk's `voxels_rle` is decoded by `pharmakos_proto::chunk_rle` — the one codec,
//!    shared with the producer — and refused whole if its runs do not sum to a chunk;
//! 3. each material byte is looked up in the wire's table ([`palette_of`]) and a value the
//!    table does not know is drawn as **nothing**, which is what `ViewChunk`'s comment
//!    requires of every decoder;
//! 4. the chunk is transposed from the sim's voxel order into the mesher's by
//!    [`crate::chunks`], and stored under its **origin**, which is its key;
//! 5. the light is baked from the materials ([`LightField`], the mesher's own bake), and the
//!    chunks whose surfaces changed go on item 54's [`DrainQueue`].
//!
//! # What the client does not do
//!
//! **No fog logic.** A chunk the seat may not see change is simply never re-sent, and the
//! client keeps its copy; a chunk that is re-sent replaces the copy. There is no reveal
//! toggle here, because the server decides what each viewer is entitled to (item 107 (5)) and
//! the full-map unlock at elimination or match end is the server's policy change, arriving as
//! ordinary deltas under the same token. An own thing out of touch is an entity the gateway
//! sends at its last report, and the test switch is asked for and drawn as the view says it
//! stands ([`News`] and [`TestSwitch`], M7's `sense4-own`): neither is worked out here. Nor is
//! what the seat remembers of a contact it does not see: each is a row the gateway sends, drawn
//! where and as old as the row says ([`Remembered`], M7's `sense4-seen`).
//!
//! **No entity bookkeeping.** A listing's entities, joined over its pages (a list past one page
//! is paged, S3's `outcap`), are the complete visible list once its completing page arrives, so
//! an id absent from it is gone; the model replaces its list rather than merging.
//!
//! # The chunk set and the dirty set
//!
//! `bridge.rs` promised (T12) that "the chunk set arrives with the watch rig". It is exactly
//! `GetViewResponse.chunks`: the keyframe establishes the grid and every chunk in it, and a
//! delta's chunks are the dirty set — rebaked where the light changed and queued for the
//! drain. The six neighbour borders T12 wrote and did not wire are wired here, through the
//! mesher's own [`ChunkBorders`], because a whole map is now resident.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use pharmakos_mesher::{
    AIR, CHUNK_EDGE, CHUNK_VOLUME, ChunkBorders, ChunkGrid, DrainBudget, DrainQueue, LightField,
    LightParams, MeshBuffers, Mesher, chunk_view, gpu_surface_bytes,
};
use pharmakos_proto::chunk_rle;
use pharmakos_proto::gp::api::v1::{
    GetViewResponse, RememberedContact, Status, ViewEntity, remembered_contact, stake_study,
    view_entity,
};
use pharmakos_proto::gp::v1::{build_target, tamper_row};
use pharmakos_proto::json::{self, Json};

use crate::chunks;
use crate::enums;
use crate::error::BridgeError;
use crate::heard::{self, ALONG, HeardPatch, check_listing};
use crate::rig::Phase;

/// How many columns of the map one cell of [`SeenCells`] is wide, on both axes (`gateway.proto`'s
/// `SeenCells`: the map's width in columns over 16).
pub const CELL_COLUMNS: u32 = 16;

/// The key of the envelope footer every gateway result carries (spec section 12,
/// "Budgets"). A leading underscore is not a legal Protobuf identifier, which is exactly why
/// the footer is split off before the result is read against its message.
pub const STATUS_KEY: &str = "_status";

/// [`CHUNK_EDGE`] as an `i32`, for the sim-axes voxel arithmetic of an origin.
const CHUNK_EDGE_I32: i32 = 32;

// The two spellings of the chunk edge cannot drift apart.
const _: () = assert!(CHUNK_EDGE_I32 as usize == CHUNK_EDGE);

/// [`CHUNK_EDGE`] as an `f32`, for the camera's chunk and a chunk's bounding box.
pub(crate) const CHUNK_EDGE_F32: f32 = 32.0;

// The float spelling is the same edge.
const _: () = assert!(CHUNK_EDGE_F32 as usize == CHUNK_EDGE);

/// A mesher chunk index as a slot in a per-chunk table.
///
/// Lossless: a `usize` holds every `u32` on every target the client builds for, which the
/// assertion below proves at compile time, so the widening cannot fail.
#[must_use]
pub(crate) const fn chunk_slot(chunk: u32) -> usize {
    chunk as usize
}

const _: () = assert!(usize::BITS >= u32::BITS);

/// The mesher's palette id for a wire material byte.
///
/// The wire's table is `ViewChunk`'s comment in `gateway.proto`: 0 air, 1 dirt, 2 stone,
/// 3 to 5 the scrap seam lean, standard and rich, 6 to 8 the heat vent lean, standard and
/// rich; and S2's 9 to 33 (S2's plan, E14 and decisions 10 and 42): 9 to 16 a wall by the
/// seat that built it, whole then cracked, for seats 0 to 3; 17 to 32 each terrain
/// material cracked once and twice, ore and vent keeping their grade; and 33 bedrock. The
/// mesher's palette is its own art table (`pharmakos_mesher::PALETTE`, its ids named in
/// `pharmakos_mesher::palette`), so the two disagree about what 1 and 2 mean, and the
/// palette has no row for a seam's or a vent's grade at all: this lookup is where the
/// wire's meaning meets the art's colours, and it decides nothing about the world.
///
/// **A wall is drawn by the seat its material names, which is who built it.** Whose the
/// wall is now, a seat's or neutral, is the sim's reading of the spheres and is written into
/// no voxel (E14, decision 42), so the client may not make it (AGENTS.md section 3 rule 4)
/// and draws the builder's row. A cracked voxel is solid, so it draws as ground in a darker
/// row of its base, never as a hole.
///
/// **A value this table does not know draws nothing** ([`AIR`]), which is what
/// `ViewChunk`'s comment requires of every decoder and what lets a material be added to
/// the wire without breaking this client. `every_wire_material_draws` walks the wire's
/// table in `gateway.proto` and fails on any value it names that maps to air but air.
///
/// PLACEHOLDER: the seam and vent colours — OWNER, at S6's art pass. Art, like the
/// mesher's palette itself, and whether richness is visible at all; the palette grows the
/// rows these three share today then.
#[must_use]
pub const fn palette_of(wire: u8) -> u8 {
    use pharmakos_mesher::palette;
    match wire {
        1 => palette::DIRT,
        2 => palette::STONE,
        3..=5 => palette::ORE_A, // scrap seam, lean to rich
        6..=8 => palette::ORE_B, // heat vent, lean to rich
        9 => palette::WALL_0,
        10 => palette::WALL_0_CRACKED,
        11 => palette::WALL_1,
        12 => palette::WALL_1_CRACKED,
        13 => palette::WALL_2,
        14 => palette::WALL_2_CRACKED,
        15 => palette::WALL_3,
        16 => palette::WALL_3_CRACKED,
        17 => palette::DIRT_CRACKED_ONCE,
        18 => palette::DIRT_CRACKED_TWICE,
        19 => palette::STONE_CRACKED_ONCE,
        20 => palette::STONE_CRACKED_TWICE,
        21 | 23 | 25 => palette::ORE_A_CRACKED_ONCE, // a scrap seam of any grade
        22 | 24 | 26 => palette::ORE_A_CRACKED_TWICE,
        27 | 29 | 31 => palette::ORE_B_CRACKED_ONCE, // a heat vent of any grade
        28 | 30 | 32 => palette::ORE_B_CRACKED_TWICE,
        33 => palette::BEDROCK,
        34..=37 => palette::CABLE, // a buried cable, seats 0 to 3
        _ => AIR,                  // air, and every value the wire's table does not name
    }
}

/// What kind of thing an entity is, as `ViewEntity.Kind` names it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum EntityKind {
    /// A unit; the commander is a unit whose subtype is `commander`.
    Unit,
    /// A beacon. A seat's own is `b_NN`, which `get_beacon` takes; another seat's carries
    /// the handle the gateway gave this viewer (`e_NN`, or `v_N` for one first seen in a
    /// Push until the next Lull names it), which the client never parses.
    Beacon,
    /// A structure.
    Structure,
    /// A mortar shell in flight (S2). Its owner is the seat that fired it.
    Shell,
    /// What a dead unit or structure leaves (S2). Owned by nobody.
    Wreck,
    /// A structure on a destroyed beacon, turned neutral (S2). Owned by nobody: the wire
    /// spells its owner `""`.
    Ruin,
    /// A buried cable between two of this seat's Stakes (S4's slice 3): this seat's own, or
    /// any for a no-fog spectator. Drawn as a line between the two beacons it names.
    Cable,
    /// A kind the schema declares and this build has no marker for (today only
    /// `KIND_UNSPECIFIED`, or a number with no name). Drawn as a generic marker rather than
    /// dropped: the server decided the viewer may see it.
    ///
    /// A kind spelt as a string the schema does NOT declare never reaches here: the strict
    /// codec refuses the page, as it refuses any field it does not know, the watch rig asks
    /// for a keyframe again ([`crate::rig::Rig::view_refused`]) and the refusal is counted.
    /// A new kind is a `gateway.proto` change, and it ships with a client that knows it.
    Unknown,
}

impl EntityKind {
    /// The lower-case name GDScript reads.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unit => "unit",
            Self::Beacon => "beacon",
            Self::Structure => "structure",
            Self::Shell => "shell",
            Self::Wreck => "wreck",
            Self::Ruin => "ruin",
            Self::Cable => "cable",
            Self::Unknown => "unknown",
        }
    }

    /// The kind a wire value names; [`EntityKind::Unknown`] for `KIND_UNSPECIFIED` and for
    /// a number the schema has no name for, which is still drawn.
    #[must_use]
    pub fn of_wire(kind: i32) -> Self {
        match view_entity::Kind::try_from(kind) {
            Ok(view_entity::Kind::Unit) => Self::Unit,
            Ok(view_entity::Kind::Beacon) => Self::Beacon,
            Ok(view_entity::Kind::Structure) => Self::Structure,
            Ok(view_entity::Kind::Shell) => Self::Shell,
            Ok(view_entity::Kind::Wreck) => Self::Wreck,
            Ok(view_entity::Kind::Ruin) => Self::Ruin,
            Ok(view_entity::Kind::Cable) => Self::Cable,
            Ok(view_entity::Kind::Unspecified) | Err(_) => Self::Unknown,
        }
    }
}

/// One thing standing on the terrain, as the viewer may see it.
///
/// Every field is the gateway's, carried as it came: what a seat sees of another seat's
/// asset is the gateway's fog filter's (S2's plan, decision 5), so a field the gateway
/// left unset stays unset here and is not drawn, rather than drawn as a zero.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entity {
    /// Opaque and viewer-scoped. Never parsed here.
    pub id: String,
    /// Unit, beacon, structure, shell, wreck or ruin.
    pub kind: EntityKind,
    /// `commander`, `build_drone`, `generator`; empty when the build has no name for it.
    pub subtype: String,
    /// `seat.0`, or empty for nobody (a wreck, a ruin).
    pub owner: String,
    /// Whole voxels, in the SIM's axes: x east, y north, z up.
    pub at: [i32; 3],
    /// Its hit points and their maximum, whole HP, when the view carries them: on a unit,
    /// a structure or a beacon the viewer sees live, its own or another seat's. `None` on a
    /// shell, a wreck and a ruin, which have none. The schema sends the two together.
    pub hp: Option<Health>,
    /// Its heading in the sim's units, 65 536 to the full turn, 0 east (+x) and 16 384
    /// north (+y), when the view carries one: a unit's. `None` for anything without a
    /// heading of its own.
    pub heading: Option<u16>,
    /// A beacon's sphere of authority, whole voxels, when the view carries it: on this
    /// seat's own beacons (and every beacon for a no-fog spectator), the rules table's base
    /// grown by a standing Resonance Spire, as the gateway answered it (`probw`). `None` on
    /// another seat's beacon, whose radius would show whether its Spire stands (S2's plan,
    /// decision 5), so no ring is drawn for it and none is guessed.
    pub ring: Option<NonZeroU32>,
    /// A Sentry's reach, whole voxels, when the view carries it beside its facing
    /// (`ViewEntity.arc_reach_voxels`; decisions-log item 256): the depth of the arc drawn
    /// ahead of it, as sent. `None` on everything else.
    pub arc: Option<NonZeroU32>,
    /// A gun with no arc's danger area, when the view carries it: its reach and, for a gun whose
    /// shell bursts, its blast, whole voxels, as sent (`ViewEntity.reach_voxels` and
    /// `blast_voxels`; decisions-log items 299 and 307), on an autocannon, a mortar and a seat's
    /// core. `None` on everything else.
    pub danger: Option<Danger>,
    /// How far a Sensor Spire's pulse reaches, whole voxels, as sent
    /// (`ViewEntity.pulse_reach_voxels`): how wide its pulse is drawn. `None` on everything else.
    pub pulse_reach: Option<NonZeroU32>,
    /// How a structure, a wall or a ruin is drawn (`ViewEntity.Look`, S3's `probw`): the
    /// primitive the gateway's one table names and its size in whole voxels, as sent. `None` on
    /// everything else, which the schema sends no look for.
    pub look: Option<Look>,
    /// Its name in the player's words, the gateway's (`ViewEntity.title`): "Autocannon",
    /// "Mortar, going up", "Wall". Drawn as sent; the client names nothing from `subtype`.
    pub title: String,
    /// Whether the gateway says it is going up (`ViewEntity.building`): set on this seat's own
    /// structures only (decisions-log item 168 (11)). Drawn as sent, never derived from its hit
    /// points: another seat's structure at half its hit points is drawn as standing.
    pub building: bool,
    /// A beacon's holdfast, as sent (S4's slice 2); `None` on everything else.
    pub holdfast: Option<Holdfast>,
    /// A cable's line, as sent (S4's slice 3); `None` on everything else.
    pub cable: Option<CableLine>,
    /// On a unit, a structure or a beacon, the Stakes whose marks name it, by this viewer's
    /// names, as sent (S4's slice 3, and M7's `sense2-seen`; `ViewEntity.marked_by`). Empty on one
    /// no mark names, and on everything else.
    pub marked_by: Vec<String>,
    /// On a ward, its guarantors, by this viewer's names, as sent (M4's surety;
    /// `ViewEntity.guarantors`), so a badge and a line to each are drawn and never worked out.
    /// Empty on every other entity.
    pub guarantors: Vec<String>,
    /// On a Stake of this viewer's own that studies, its study as sent (M5's `study4`;
    /// `ViewEntity.study`): told only to its own seat and to a spectator with no fog. `None`
    /// on every other entity.
    pub study: Option<Study>,
    /// On a Proving House of this viewer's own, the line it studies, as sent
    /// (`ViewEntity.line`). `None` on every other entity.
    pub line: Option<StudyLine>,
    /// What the view says of tampering here, as sent (M6's `tamp4a`); nothing on most entities.
    pub tampering: Tampering,
    /// On an armed unit, structure or beacon in a Push, whether its weapon fired since this
    /// viewer's last listing, in which it was listed too, as sent (`ViewEntity.fired`; the watch
    /// pass's W3b): the gateway's word, never worked out here.
    pub fired: bool,
    /// What the view says of the seat's news of it, as sent (M7's `sense4-own`).
    pub news: News,
}

/// What the view says of a seat's news of one entity, as sent (M7's `sense4-own`;
/// `docs/design/sensing.md`, section 7): one state, since the gateway never sends two of them on
/// one entity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum News {
    /// Nothing said: the entity is drawn as it stands.
    #[default]
    Told,
    /// An own unit, structure or Stake out of touch, drawn at its last report
    /// (`ViewEntity.last_report_age_ms` and `age_step`).
    LastReport(LastReport),
    /// Drawn by the test switch and not told to the seat (`ViewEntity.unreported`).
    Unreported,
    /// An own unit still out in a Lull, drawn as it stands: how long, game milliseconds
    /// (`ViewEntity.out_ms`).
    StillOut(NonZeroU32),
}

/// How old an own thing's last report is, as sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LastReport {
    /// Its age, game milliseconds.
    pub age_ms: NonZeroU32,
    /// The step of that age the gateway draws it by: never worked out from the age here.
    pub step: AgeStep,
}

/// How old a report is, as a client draws it (`RememberedContact.AgeStep`), youngest first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AgeStep {
    /// `FRESH`.
    Fresh,
    /// `A_MINUTE`.
    AMinute,
    /// `THREE_MINUTES`.
    ThreeMinutes,
    /// `OLDER`.
    Older,
}

impl AgeStep {
    /// The wire's step, or `None` for one this build has no name for, the unset value among
    /// them.
    #[must_use]
    pub fn of_wire(step: i32) -> Option<Self> {
        match remembered_contact::AgeStep::try_from(step) {
            Ok(remembered_contact::AgeStep::Fresh) => Some(Self::Fresh),
            Ok(remembered_contact::AgeStep::AMinute) => Some(Self::AMinute),
            Ok(remembered_contact::AgeStep::ThreeMinutes) => Some(Self::ThreeMinutes),
            Ok(remembered_contact::AgeStep::Older) => Some(Self::Older),
            Ok(remembered_contact::AgeStep::Unspecified) | Err(_) => None,
        }
    }

    /// Its name as the bridge hands it to GDScript, the wire's own lower-case spelling.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::AMinute => "a_minute",
            Self::ThreeMinutes => "three_minutes",
            Self::Older => "older",
        }
    }
}

/// How old a look the seat holds is and whether it is trusted, as sent, on a remembered contact
/// and on a known gun or Stake of a briefing (`seen_age_ms` or `sighting_age_ms`, `told_age_ms`,
/// `age_step` and `unconfirmed`; M7's `sense4-seen`). The ages are only ever said; what is drawn
/// goes by the step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LookAge {
    /// How long ago it was seen, game milliseconds; 0 for one seen on the tick it is told.
    pub seen_ms: u32,
    /// How long ago the seat was told, where the gateway sends that as well.
    pub told_ms: Option<u32>,
    /// The step of its age the gateway draws it by: never worked out from the age here.
    pub step: AgeStep,
    /// Whether the look is unconfirmed.
    pub unconfirmed: bool,
}

/// A look's age from its wire fields: the one reader of them.
///
/// # Errors
///
/// The refusal's words, for the caller to name the row with: an age below zero, or a step this
/// build has no name for, the unset value among them.
pub fn look_age_of(
    seen: i32,
    told: Option<i32>,
    step: i32,
    unconfirmed: bool,
) -> Result<LookAge, &'static str> {
    Ok(LookAge {
        seen_ms: u32::try_from(seen).map_err(|_| "seen a negative time ago")?,
        told_ms: told
            .map(|told| u32::try_from(told).map_err(|_| "told a negative time ago"))
            .transpose()?,
        step: AgeStep::of_wire(step).ok_or("with no age step this build names")?,
        unconfirmed,
    })
}

/// What a remembered contact is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RememberedKind {
    /// A unit, by its subtype as sent; empty where the gateway tells no kind.
    Unit(String),
    /// A Stake.
    Stake,
    /// A structure, by its subtype, and how it is drawn.
    Structure(String, Look),
}

/// One contact the seat remembers and does not see now, as sent
/// (`GetViewResponse.remembered`; M7's `sense4-seen`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Remembered {
    /// The handle [`Entity::id`] gives the same thing while it is seen.
    pub id: String,
    /// What it is.
    pub kind: RememberedKind,
    /// Whose it was when it was seen.
    pub owner: String,
    /// Where it was seen, in the sim's axes.
    pub at: [i32; 3],
    /// Its name in the player's words, the gateway's.
    pub title: String,
    /// How old the look is, and whether it is trusted.
    pub look: LookAge,
    /// The Stakes whose marks name it, by this viewer's names, as sent.
    pub marked_by: Vec<String>,
}

/// The Push view's test switch as the view says it stands
/// (`GetViewResponse.unreported_view_available` and `unreported_view_on`; M7's `sense4-own`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TestSwitch {
    /// The match has none for this viewer.
    #[default]
    None,
    /// It has one, off.
    Off,
    /// It has one, on.
    On,
}

/// What the view says of tampering on one entity, as sent (M6's `tamp4a`; `study.md`, sections
/// 3.4, 3.5 and 3.7). Each is told to the one seat whose it is, and to a spectator with no fog,
/// so an absent word is "not told", never "not so".
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Tampering {
    /// On a Stake: something marked it, and its own commander has not scanned it since.
    pub in_doubt: bool,
    /// On a gun, or a core for its own gun: a commander's work left it stripped of the rote its
    /// Stake installed.
    pub stripped: bool,
    /// On a marked unit, structure or beacon: every Stake that marked it is in doubt.
    pub unconfirmed: bool,
    /// On a commander at work on another seat's gun or key-core: that work.
    pub hand_work: Option<HandWork>,
}

/// A commander's work by hand at another seat's gun or key-core, as sent
/// (`gp.api.v1.HandWork`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HandWork {
    /// The enemy Stake, by this viewer's name for it.
    pub stake: String,
    /// Where the work is, in the sim's axes.
    pub at: [i32; 3],
    /// Whether the work has started: false while the visit's handshake runs.
    pub working: bool,
    /// Game milliseconds left of the handshake, or of the work.
    pub left_ms: u32,
    /// What the commander is doing, in the gateway's words.
    pub title: String,
}

/// A gun with no arc's danger area as the gateway sends it, on a view entity or a blueprint
/// (`reach_voxels` and `blast_voxels`; decisions-log items 299 and 307): a reach about the gun,
/// a distance in three dimensions (the sim's range test), and for a gun whose shell bursts, the
/// blast that widens it. Both are the rules table's numbers, drawn as sent and never computed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Danger {
    /// How far the gun reaches, whole voxels.
    pub reach: NonZeroU32,
    /// How far its shell's splash reaches from where it lands, whole voxels, as sent; `None` for
    /// a gun whose shot does not burst. A blast of 0 is a shell that bursts only where it lands,
    /// which the rules table may say: it widens the area by nothing, and no band is drawn.
    pub blast: Option<u32>,
}

/// A danger area from its two wire fields: none from neither, and a refusal of a reach of
/// zero and of a blast with no reach, each a danger area drawn nowhere the gateway said. The
/// view's and the vocabulary's one reader of the pair.
///
/// # Errors
///
/// The refusal's words, for the caller to name the entity or the entry with.
pub fn danger_of(reach: Option<u32>, blast: Option<u32>) -> Result<Option<Danger>, &'static str> {
    let Some(reach) = reach else {
        return match blast {
            None => Ok(None),
            Some(_) => Err("carries a blast and no reach"),
        };
    };
    Ok(Some(Danger {
        reach: NonZeroU32::new(reach).ok_or("has a reach of zero")?,
        blast,
    }))
}

/// A cable as the view sends it (`ViewEntity.cable_ends`, `whole`, `cut_at`; S4's slice 3):
/// what is drawn, never what it carries.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CableLine {
    /// Its two Stakes, by this viewer's names, in the order the sim walks its run.
    pub ends: [String; 2],
    /// Whether it is whole now, as the sim's network read it.
    pub whole: bool,
    /// Where it is first missing, in the SIM's axes, on a cable that is not whole, where the
    /// gateway tells it: only where the seat sees that column (decisions-log item 288).
    pub cut_at: Option<[i32; 3]>,
}

/// A look's primitive, as `ViewEntity.Look.Shape` names it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LookShape {
    /// A plain block.
    Block,
    /// A narrow upright.
    Tower,
    /// A low bowl.
    Dish,
    /// A flat box filling its size: a wall.
    Slab,
}

impl LookShape {
    /// The lower-case name GDScript reads.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Tower => "tower",
            Self::Dish => "dish",
            Self::Slab => "slab",
        }
    }

    /// The shape a wire value names; `None` for `SHAPE_UNSPECIFIED` or a number this build has
    /// no name for, which refuses the entity (S3's `fixq-c`, fix pass 1: a shape drawn as a
    /// block it is not would be a guess; this supersedes `fixq-brief.md` item 1's "drawn as a
    /// block").
    #[must_use]
    pub fn of_wire(shape: i32) -> Option<Self> {
        match view_entity::look::Shape::try_from(shape) {
            Ok(view_entity::look::Shape::Block) => Some(Self::Block),
            Ok(view_entity::look::Shape::Tower) => Some(Self::Tower),
            Ok(view_entity::look::Shape::Dish) => Some(Self::Dish),
            Ok(view_entity::look::Shape::Slab) => Some(Self::Slab),
            Ok(view_entity::look::Shape::Unspecified) | Err(_) => None,
        }
    }
}

/// A grade of holdfast as the view names it (`ViewEntity.Grade`; S4's slice 2, decisions-log
/// item 259), lowest first. Drawn as sent: the client never works out a grade.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Grade {
    /// `UNKEYED`.
    Unkeyed,
    /// `VOUCHED`.
    Vouched,
    /// `COMMISSIONED` (S4's slice 3).
    Commissioned,
}

impl Grade {
    /// The wire's grade, or `None` for one this build has no name for, the unset value among
    /// them.
    #[must_use]
    pub fn of_wire(grade: i32) -> Option<Self> {
        match view_entity::Grade::try_from(grade) {
            Ok(view_entity::Grade::Unkeyed) => Some(Self::Unkeyed),
            Ok(view_entity::Grade::Vouched) => Some(Self::Vouched),
            Ok(view_entity::Grade::Commissioned) => Some(Self::Commissioned),
            Ok(view_entity::Grade::Unspecified) | Err(_) => None,
        }
    }

    /// Its name as the bridge hands it to GDScript, the wire's own lower-case spelling.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unkeyed => "unkeyed",
            Self::Vouched => "vouched",
            Self::Commissioned => "commissioned",
        }
    }
}

/// A beacon's holdfast as the view sent it (`ViewEntity.grade`, `pressed` and `entered`;
/// `holdfast.md`, section 13): the grade in force, the lit mark every viewer that sees the
/// beacon is told; the pressed record's grade when it is higher, the hollow mark; and the entry
/// pip. The last two are told only to the beacon's own seat and to a spectator with no fog.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Holdfast {
    /// The grade in force.
    pub grade: Grade,
    /// The pressed record's grade, when the view says it is higher than the grade in force.
    pub pressed: Option<Grade>,
    /// Whether the Ledger has entered the beacon, so a vouch may be pressed there: told only
    /// while no hand has vouched it, and only to its own seat.
    pub entered: Option<bool>,
    /// Whether the beacon is a guarantor (M4's surety; `ViewEntity.underwritten`): told only
    /// to its own seat, and only true.
    pub underwritten: bool,
}

/// A line of study, as `gp.v1.BuildTarget.Line` names it (M5's research; `study.md`, section
/// 3.2). Named as sent: the client keeps no table of what a line grants.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum StudyLine {
    /// `JUDGEMENT`.
    Judgement,
    /// `KIN`.
    Kin,
}

impl StudyLine {
    /// The wire's line, or `None` for one this build has no name for, the unset value among
    /// them.
    #[must_use]
    pub fn of_wire(line: i32) -> Option<Self> {
        match build_target::Line::try_from(line) {
            Ok(build_target::Line::Judgement) => Some(Self::Judgement),
            Ok(build_target::Line::Kin) => Some(Self::Kin),
            Ok(build_target::Line::Unspecified) | Err(_) => None,
        }
    }

    /// Its name as the bridge hands it to GDScript, the wire's own lower-case spelling.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Judgement => "judgement",
            Self::Kin => "kin",
        }
    }
}

/// Where a Stake stands for its study now, as sent (`StakeStudy.online` and `witnessed`): one
/// state, never two flags that could disagree, since a witnessed Stake is online.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Standing {
    /// Not online: its log runs no proof.
    Offline,
    /// Online, and not witnessed by the network.
    Online,
    /// Online and witnessed by the network.
    Witnessed,
}

impl Standing {
    /// Its name as the bridge hands it to GDScript.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Offline => "offline",
            Self::Online => "online",
            Self::Witnessed => "witnessed",
        }
    }
}

/// The Ledger's book on a Stake this Push, as sent (`StakeStudy.Book`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Book {
    /// No clean book is due yet.
    NotYet,
    /// A clean book is due at the settlement, if nothing marks it first.
    Due,
    /// Marked (M6's).
    Marked,
}

impl Book {
    /// The wire's book, or `None` for one this build has no name for, the unset value among
    /// them.
    #[must_use]
    pub fn of_wire(book: i32) -> Option<Self> {
        match stake_study::Book::try_from(book) {
            Ok(stake_study::Book::NotYet) => Some(Self::NotYet),
            Ok(stake_study::Book::Due) => Some(Self::Due),
            Ok(stake_study::Book::Marked) => Some(Self::Marked),
            Ok(stake_study::Book::Unspecified) | Err(_) => None,
        }
    }

    /// Its name as the bridge hands it to GDScript, the wire's own lower-case spelling.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::NotYet => "not_yet",
            Self::Due => "due",
            Self::Marked => "marked",
        }
    }
}

/// What the view tells of a Stake's study in a Push only, as sent: the gateway sends the three
/// together, and none of them in any other phase.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PushStudy {
    /// Whether the commander countersigned it this Push.
    pub countersigned: bool,
    /// The Ledger's book as it stands.
    pub book: Book,
    /// How many challenges its machines passed this Push, the gateway's count.
    pub challenges_passed: u32,
}

/// The proof on one of a Stake's benches, as sent (`LineProof`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BenchProof {
    /// The bench's line.
    pub line: StudyLine,
    /// Kept proof: witnessed, so a mark cannot void it.
    pub kept: u64,
    /// Loose proof.
    pub loose: u64,
}

/// A Stake's study as the view sent it (`ViewEntity.study`; `study.md`, sections 3.3 and 4):
/// what the House panel draws, each witness on its own line, and never works out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Study {
    /// Its run, game milliseconds, as sent; `None` where the Stake has not been online since its run last started.
    pub run_ms: Option<u32>,
    /// Offline, online, or online and witnessed.
    pub standing: Standing,
    /// The Push's facts, in a Push only.
    pub push: Option<PushStudy>,
    /// Its benches, as sent, each line once.
    pub proof: Vec<BenchProof>,
}

/// A look as the view sent it: its primitive and its size, whole voxels in the SIM's axes
/// (x east, y north, z up), each at least one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Look {
    /// The primitive.
    pub shape: LookShape,
    /// Its size, x east, y north, z up, measured from the entity's `at`.
    pub size: [NonZeroU32; 3],
}

/// An entity's hit points as the view gave them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Health {
    /// Hit points now.
    pub hp: u32,
    /// Its maximum hit points, never zero.
    pub max_hp: NonZeroU32,
}
/// One chunk of a page, decoded and ready to store.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PageChunk {
    /// The chunk's lowest voxel, in the sim's axes — the chunk's key.
    pub origin: [i32; 3],
    /// The chunk's materials as palette ids, in the MESHER's voxel order.
    pub materials: Vec<u8>,
}

/// Which of the map's cells the viewer has seen, as sent (`GetViewResponse.seen_cells`; M7's
/// `sense4-ground`): the gateway's word, drawn as the veil's ([`crate::veil`]) and read by nothing
/// else.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SeenCells {
    width: usize,
    seen: Vec<bool>,
}

impl SeenCells {
    /// The cells a page carries: rows of `width`, a byte a cell, 1 for seen and 0 for not.
    ///
    /// # Errors
    ///
    /// [`BridgeError::View`] for no width, for cells that are not whole rows of it, one at least,
    /// and for any other byte. Whether they are the map's is [`ViewModel::apply`]'s to say.
    pub fn of_wire(width: u32, cells: &[u8]) -> Result<Self, BridgeError> {
        let refused = |why: String| BridgeError::View(format!("the cells seen {why}"));
        let width = chunk_slot(width);
        if width == 0 || cells.is_empty() || cells.chunks(width).any(|row| row.len() != width) {
            return Err(refused(format!(
                "are {} bytes, which are not rows of {width}",
                cells.len()
            )));
        }
        let seen = cells
            .iter()
            .map(|cell| match cell {
                0 => Ok(false),
                1 => Ok(true),
                other => Err(refused(format!("hold the byte {other}, neither 0 nor 1"))),
            })
            .collect::<Result<Vec<bool>, BridgeError>>()?;
        Ok(Self { width, seen })
    }

    /// The cells in one row, along x.
    #[must_use]
    pub const fn width(&self) -> usize {
        self.width
    }

    /// Whether each cell is seen, row by row from the lowest y, each row from the lowest x.
    #[must_use]
    pub fn seen(&self) -> &[bool] {
        &self.seen
    }

    /// Whether these are the cells of a map of `extent` voxels, one for one.
    fn are_of(&self, extent: [u32; 3]) -> bool {
        let [x, y, _] = extent.map(|axis| chunk_slot(axis.div_ceil(CELL_COLUMNS)));
        self.width == x && x.checked_mul(y) == Some(self.seen.len())
    }
}

/// One `get_view` page, decoded.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Page {
    /// Game milliseconds since the start of the segment; zero in a Lull.
    pub at_ms: i32,
    /// The page's chunks, in the order the gateway sent them.
    pub chunks: Vec<PageChunk>,
    /// This page's part of the listing's entity list: a list past one page goes on over the
    /// listing's later pages, each cut from the one list the gateway took when the chunks
    /// ended (S3's `outcap`); [`ViewModel`] joins them and takes the whole on the completing
    /// page.
    pub entities: Vec<Entity>,
    /// This page's part of the listing's remembered contacts, which the gateway pages after the
    /// entities and the model joins as it joins them.
    pub remembered: Vec<Remembered>,
    /// This page's part of the listing's rows of what was heard, paged after the remembered
    /// contacts and joined as they are.
    pub heard: Vec<HeardPatch>,
    /// Which of the map's cells the viewer has seen, which a completing page alone says.
    pub seen_cells: Option<SeenCells>,
    /// Where to read from next.
    pub next_cursor: String,
    /// Whether this is the last page of the view.
    pub complete: bool,
    /// The test switch, which every page says.
    pub test_switch: TestSwitch,
    /// The match's phase, as the page's footer says it.
    pub phase: Phase,
}

/// Splits the `_status` footer off a result object.
///
/// Returns the result without its footer, and the footer when there was one. A value that
/// is not an object comes back unchanged with no footer, and the schema read that follows
/// refuses it with a pointer.
#[must_use]
pub fn split_footer(result: &Json) -> (Json, Option<Json>) {
    match result {
        Json::Object(entries) => {
            let mut body: Vec<(String, Json)> = Vec::with_capacity(entries.len());
            let mut footer = None;
            for (key, value) in entries {
                if key == STATUS_KEY {
                    footer = Some(value.clone());
                } else {
                    body.push((key.clone(), value.clone()));
                }
            }
            (Json::Object(body), footer)
        }
        other => (other.clone(), None),
    }
}

/// The `_status` footer, read against `gp.api.v1.Status`.
///
/// # Errors
///
/// [`BridgeError::Schema`] when the footer is not a `Status`.
pub fn read_status(footer: &Json) -> Result<Status, BridgeError> {
    Ok(json::decode_json::<Status>(&enums::canonical(
        "gp.api.v1.Status",
        footer,
    ))?)
}

/// Decodes one `get_view` result: the object the JSON-RPC `result` member holds, footer
/// and all.
///
/// # Errors
///
/// [`BridgeError::Schema`] when the result is not a `GetViewResponse`, and
/// [`BridgeError::View`] when a chunk has no origin, an origin that is not on the chunk
/// grid, a run list `chunk_rle` refuses, an entity [`entity_of`] refuses, a remembered contact
/// [`remembered_of`] refuses, cells seen [`SeenCells::of_wire`] refuses or on a page that does not
/// complete its view, or a test switch said to be on where there is none. A refused chunk refuses
/// the page: a page drawn with a hole in it is indistinguishable from a map with one. An entity
/// said to be unreported outside a Push, or in a view whose switch is not on, refuses it too: the
/// lobby draws its banner for exactly the views of a Push whose switch is on, so nothing untold is
/// drawn without it. Such a view draws everything as it stands, so a last report in one refuses the
/// page as well.
pub fn decode_page(result: &Json) -> Result<Page, BridgeError> {
    decode_page_of(result, None)
}

/// [`decode_page`], of a page of a listing that began in the phase `began`, or of its first page:
/// what a listing may hold goes by the phase it is of, not the one a later page is served in.
fn decode_page_of(result: &Json, began: Option<Phase>) -> Result<Page, BridgeError> {
    let (body, footer) = split_footer(result);
    let served = footer.map(|footer| read_status(&footer)).transpose()?;
    let phase = match (began, served) {
        (Some(began), _) => began,
        (None, Some(status)) => Phase::of(status.phase),
        (None, None) => Phase::Unknown,
    };
    let in_push = phase == Phase::Push;
    let response: GetViewResponse =
        json::decode_json(&enums::canonical("gp.api.v1.GetViewResponse", &body))?;
    let mut decoded: Vec<PageChunk> = Vec::with_capacity(response.chunks.len());
    let mut sim_order: Vec<u8> = Vec::with_capacity(CHUNK_VOLUME);
    for chunk in &response.chunks {
        let origin = chunk
            .origin
            .as_ref()
            .map(|voxel| [voxel.x, voxel.y, voxel.z])
            .ok_or_else(|| BridgeError::View("a chunk arrived with no origin".to_owned()))?;
        if chunk_coords_of(origin).is_none() {
            return Err(BridgeError::View(format!(
                "a chunk's origin {origin:?} is not a corner of the 32-voxel chunk grid"
            )));
        }
        let wire = chunk_rle::decode(&chunk.voxels_rle).map_err(|error| {
            BridgeError::View(format!("the chunk at {origin:?} did not decode: {error}"))
        })?;
        sim_order.clear();
        sim_order.extend(wire.iter().map(|byte| palette_of(*byte)));
        let mut materials = Vec::with_capacity(CHUNK_VOLUME);
        chunks::sim_to_mesher_chunk("chunk materials", &sim_order, &mut materials)?;
        decoded.push(PageChunk { origin, materials });
    }
    let entities = response
        .entities
        .iter()
        .map(entity_of)
        .collect::<Result<Vec<Entity>, BridgeError>>()?;
    let remembered = response
        .remembered
        .iter()
        .map(remembered_of)
        .collect::<Result<Vec<Remembered>, BridgeError>>()?;
    let test_switch = match (
        response.unreported_view_available,
        response.unreported_view_on,
    ) {
        (false, false) => TestSwitch::None,
        (true, false) => TestSwitch::Off,
        (true, true) => TestSwitch::On,
        (false, true) => {
            return Err(BridgeError::View(
                "the view says its test switch is on and that it has none".to_owned(),
            ));
        }
    };
    if (test_switch != TestSwitch::On || !in_push)
        && let Some(entity) = entities
            .iter()
            .find(|entity| entity.news == News::Unreported)
    {
        return Err(BridgeError::View(format!(
            "the entity {:?} is said to be unreported and this is no Push whose test switch is on",
            entity.id
        )));
    }
    if test_switch == TestSwitch::On
        && in_push
        && let Some(entity) = entities
            .iter()
            .find(|entity| matches!(entity.news, News::LastReport(_)))
    {
        return Err(BridgeError::View(format!(
            "the entity {:?} is drawn at its last report in a Push whose test switch is on",
            entity.id
        )));
    }
    let heard = heard::read(&response.heard, in_push, test_switch == TestSwitch::On)
        .map_err(BridgeError::Heard)?;
    let seen_cells = match &response.seen_cells {
        Some(_) if !response.complete => {
            return Err(BridgeError::View(
                "the cells seen came on a page that does not complete its view".to_owned(),
            ));
        }
        Some(cells) => Some(SeenCells::of_wire(cells.width, &cells.cells)?),
        None => None,
    };
    Ok(Page {
        at_ms: response.at_ms,
        chunks: decoded,
        entities,
        remembered,
        heard,
        seen_cells,
        next_cursor: response.next_cursor,
        complete: response.complete,
        test_switch,
        phase,
    })
}

/// One `ViewEntity`, read as it came.
///
/// # Errors
///
/// [`BridgeError::View`] for an entity with no position, a hit-point count without its
/// maximum or the other way round, a maximum of zero, or a heading past the full turn.
/// A refused entity refuses its page, as a refused chunk does: an entity drawn somewhere
/// the gateway never said, or with a bar it never sent, is a guess.
fn entity_of(entity: &ViewEntity) -> Result<Entity, BridgeError> {
    let refused = |why: &str| BridgeError::View(format!("the entity {:?} {why}", entity.id));
    let at = entity
        .at
        .as_ref()
        .map(|voxel| [voxel.x, voxel.y, voxel.z])
        .ok_or_else(|| refused("arrived with no position"))?;
    let hp = match (entity.hp, entity.max_hp) {
        (None, None) => None,
        (Some(hp), Some(max_hp)) if hp > max_hp => {
            return Err(refused("has more hit points than its maximum"));
        }
        (Some(hp), Some(max_hp)) => Some(Health {
            hp,
            max_hp: NonZeroU32::new(max_hp)
                .ok_or_else(|| refused("has a maximum of zero hit points"))?,
        }),
        (Some(_), None) | (None, Some(_)) => {
            return Err(refused("carries its hit points or their maximum alone"));
        }
    };
    let heading = entity
        .heading
        .map(|heading| {
            u16::try_from(heading).map_err(|_| refused("has a heading past the full turn"))
        })
        .transpose()?;
    let kind = EntityKind::of_wire(entity.kind);
    let ring = match entity.sphere_radius_voxels {
        None => None,
        Some(_) if kind != EntityKind::Beacon => {
            return Err(refused("carries a sphere's radius and is no beacon"));
        }
        Some(radius) => {
            Some(NonZeroU32::new(radius).ok_or_else(|| refused("has a sphere of radius zero"))?)
        }
    };
    let (arc, danger) = reaches_of(entity, kind, heading).map_err(refused)?;
    let pulse_reach = pulse_reach_of(entity, kind).map_err(refused)?;
    // A look is a structure's, a wall's (a structure entity) or a ruin's, and has a size: one
    // anywhere else, or with an edge of nothing, is drawn nowhere the gateway said.
    let look = match entity.look.as_ref() {
        // The schema sets a look on every structure, wall and ruin: one without is drawn
        // nowhere the gateway said how.
        None if matches!(kind, EntityKind::Structure | EntityKind::Ruin) => {
            return Err(refused("is a structure or a ruin with no look"));
        }
        None => None,
        Some(_) if !matches!(kind, EntityKind::Structure | EntityKind::Ruin) => {
            return Err(refused("carries a look and is no structure or ruin"));
        }
        Some(look) => Some(look_of(look).map_err(|why| refused(&why))?),
    };
    let building = match entity.building {
        None => false,
        Some(_) if kind != EntityKind::Structure => {
            return Err(refused("is said to be going up and is no structure"));
        }
        Some(building) => building,
    };
    let holdfast = holdfast_of(entity, kind).map_err(refused)?;
    let cable = cable_of(entity, kind).map_err(refused)?;
    let study = study_of(entity, kind).map_err(refused)?;
    let line = line_of(entity, kind).map_err(refused)?;
    marks_and_weapon_fit(entity, kind).map_err(refused)?;
    let tampering = tampering_of(entity, kind).map_err(refused)?;
    let news = news_of(entity, kind).map_err(refused)?;
    Ok(Entity {
        id: entity.id.clone(),
        kind,
        subtype: entity.subtype.clone(),
        owner: entity.owner.clone(),
        at,
        hp,
        heading,
        ring,
        arc,
        danger,
        pulse_reach,
        look,
        title: entity.title.clone(),
        building,
        holdfast,
        cable,
        marked_by: entity.marked_by.clone(),
        guarantors: entity.guarantors.clone(),
        study,
        line,
        tampering,
        fired: entity.fired == Some(true),
        news,
    })
}

/// A look, on an entity or a remembered structure.
///
/// # Errors
///
/// The refusal's words: a shape this build has no name for, or an edge of nothing.
fn look_of(look: &view_entity::Look) -> Result<Look, String> {
    let edge = |value: u32| {
        NonZeroU32::new(value).ok_or_else(|| "has a look with an edge of zero".to_owned())
    };
    Ok(Look {
        shape: LookShape::of_wire(look.shape).ok_or_else(|| {
            format!(
                "has a look whose shape this build has no name for ({})",
                look.shape
            )
        })?,
        size: [edge(look.x)?, edge(look.y)?, edge(look.z)?],
    })
}

/// One `RememberedContact`, read as it came (M7's `sense4-seen`).
///
/// # Errors
///
/// [`BridgeError::View`] for a contact drawn nowhere the gateway said: one with no id, owner,
/// title or place; of a kind that is not a unit, a Stake or a structure; a structure with no look
/// or a look on anything else; a Stake with a subtype, or a structure with none; and ages
/// [`look_age_of`] refuses. The two ages are never compared.
fn remembered_of(row: &RememberedContact) -> Result<Remembered, BridgeError> {
    let refused =
        |why: &str| BridgeError::View(format!("the remembered contact {:?} {why}", row.id));
    if row.id.is_empty() || row.owner.is_empty() || row.title.is_empty() {
        return Err(refused("arrived with no id, no owner or no title"));
    }
    let at = row
        .at
        .as_ref()
        .map(|voxel| [voxel.x, voxel.y, voxel.z])
        .ok_or_else(|| refused("arrived with no place"))?;
    let kind = match (EntityKind::of_wire(row.kind), row.look.as_ref()) {
        (EntityKind::Unit, None) => RememberedKind::Unit(row.subtype.clone()),
        (EntityKind::Beacon, None) if row.subtype.is_empty() => RememberedKind::Stake,
        (EntityKind::Structure, Some(look)) if !row.subtype.is_empty() => {
            RememberedKind::Structure(
                row.subtype.clone(),
                look_of(look).map_err(|why| refused(&why))?,
            )
        }
        _ => {
            return Err(refused(
                "is no unit, Stake or structure with the subtype and look of one",
            ));
        }
    };
    Ok(Remembered {
        id: row.id.clone(),
        kind,
        owner: row.owner.clone(),
        at,
        title: row.title.clone(),
        look: look_age_of(
            row.seen_age_ms,
            row.told_age_ms,
            row.age_step,
            row.unconfirmed,
        )
        .map_err(|why| refused(&format!("was {why}")))?,
        marked_by: row.marked_by.clone(),
    })
}

/// What a view entity says of the seat's news of it (M7's `sense4-own`): the schema sends a
/// last report on a unit, a structure or a Stake, with its age and the step of it together and
/// nothing of how the thing is now; time out on a unit; neither on a commander; and never two of
/// the three words on one entity, nor `unreported` false.
///
/// # Errors
///
/// Why the news is drawn nowhere the gateway said: an age or a time out of zero or less; an age
/// without its step, a step without its age, or one this build has no name for; either on
/// another kind or a commander, or on a thing with no owner; a last report beside anything of
/// how the thing is now; two words at once; `unreported` false.
fn news_of(entity: &ViewEntity, kind: EntityKind) -> Result<News, &'static str> {
    let above_zero = |ms: i32, why: &'static str| {
        u32::try_from(ms)
            .map_err(|_| why)
            .and_then(|ms| NonZeroU32::new(ms).ok_or(why))
    };
    let commander = kind == EntityKind::Unit && entity.subtype == "commander";
    let last_report = match (entity.last_report_age_ms, entity.age_step) {
        (None, 0) => None,
        (None, _) => return Err("has a last report's step and no age"),
        (Some(age), step) => Some(LastReport {
            age_ms: above_zero(age, "has a last report of no age")?,
            step: AgeStep::of_wire(step)
                .ok_or("has a last report with no step this build names")?,
        }),
    };
    let still_out = entity
        .out_ms
        .map(|out| above_zero(out, "is said to be out for no time"))
        .transpose()?;
    match (last_report, entity.unreported, still_out) {
        (None, None, None) => Ok(News::Told),
        (Some(report), None, None) => {
            if commander
                || !matches!(
                    kind,
                    EntityKind::Unit | EntityKind::Structure | EntityKind::Beacon
                )
            {
                return Err("is drawn at a last report and is no unit, structure or Stake");
            }
            if entity.owner.is_empty() {
                return Err("is drawn at a last report and is nobody's");
            }
            if says_how_it_is_now(entity, kind) {
                return Err("is drawn at its last report and says how it is now");
            }
            Ok(News::LastReport(report))
        }
        (None, Some(true), None) => Ok(News::Unreported),
        (None, Some(false), None) => Err("is told unreported false, which the view never sends"),
        (None, None, Some(out)) => {
            if kind != EntityKind::Unit || commander {
                return Err("is said to be still out and is no unit that reports");
            }
            if entity.owner.is_empty() {
                return Err("is said to be still out and is nobody's");
            }
            Ok(News::StillOut(out))
        }
        _ => Err("carries two words of the seat's news of it"),
    }
}

/// Whether a view entity carries any field the gateway leaves unset on a thing drawn at its last
/// report (`ViewEntity.last_report_age_ms`), its marks and a Proving House's line among them. A
/// Sentry's heading is not one: it never turns.
fn says_how_it_is_now(entity: &ViewEntity, kind: EntityKind) -> bool {
    entity.hp.is_some()
        || (kind == EntityKind::Unit && entity.heading.is_some())
        || entity.sphere_radius_voxels.is_some()
        || entity.study.is_some()
        || entity.pressed != 0
        || entity.entered.is_some()
        || entity.underwritten.is_some()
        || !entity.guarantors.is_empty()
        || entity.building.is_some()
        || entity.stripped.is_some()
        || entity.in_doubt.is_some()
        || entity.fired.is_some()
        || entity.line != 0
        || !entity.marked_by.is_empty()
        || entity.unconfirmed.is_some()
}

/// What a view entity says of tampering (M6's `tamp4a`): the schema sends a doubt on a Stake
/// only, a strip on a gun (a structure or a core told with its reach), an unconfirmed contact only beside the Stakes that marked
/// it, and work by hand on a commander, and writes none of the three flags false.
///
/// # Errors
///
/// Why the word is drawn nowhere the gateway said: a flag on another kind, or false; an
/// unconfirmed contact no Stake marked; work on anything but a commander, at no Stake or no
/// place, of an act this build has no name for, with no title, or with negative time left.
fn tampering_of(entity: &ViewEntity, kind: EntityKind) -> Result<Tampering, &'static str> {
    let flag = |sent: Option<bool>, fits: bool, why: &'static str| match sent {
        None => Ok(false),
        Some(true) if fits => Ok(true),
        Some(_) => Err(why),
    };
    let hand_work = match entity.hand_work.as_ref() {
        None => None,
        Some(_) if kind != EntityKind::Unit || entity.subtype != "commander" => {
            return Err("is said to work by hand and is no commander");
        }
        Some(work) => {
            if !matches!(
                tamper_row::Act::try_from(work.act),
                Ok(tamper_row::Act::StripMachine | tamper_row::Act::StripStake)
            ) {
                return Err("works by hand at an act this build has no name for");
            }
            if work.beacon_id.is_empty() || work.title.is_empty() {
                return Err("works by hand at no Stake, or with no words for it");
            }
            let at = work
                .at
                .as_ref()
                .ok_or("works by hand and says nothing of where")?;
            Some(HandWork {
                stake: work.beacon_id.clone(),
                at: [at.x, at.y, at.z],
                working: work.working,
                left_ms: u32::try_from(work.left_ms)
                    .map_err(|_| "works by hand with negative time left")?,
                title: work.title.clone(),
            })
        }
    };
    Ok(Tampering {
        in_doubt: flag(
            entity.in_doubt,
            kind == EntityKind::Beacon,
            "is said to be in doubt and is no Stake, or is said not to be",
        )?,
        stripped: flag(
            entity.stripped,
            matches!(kind, EntityKind::Structure | EntityKind::Beacon)
                && (entity.arc_reach_voxels.is_some() || entity.reach_voxels.is_some()),
            "is said to be stripped and is no gun, or is said not to be",
        )?,
        unconfirmed: flag(
            entity.unconfirmed,
            !entity.marked_by.is_empty(),
            "is said to be unconfirmed and no Stake marked it, or is said not to be",
        )?,
        hand_work,
    })
}

/// A view entity's study (M5's `study4`): the schema sends one on a Stake only, its run never
/// negative, witnessed only while online, the Push's three facts together or none, and each
/// bench's line one this build names, once.
///
/// # Errors
///
/// Why the study is drawn nowhere the gateway said: a study on anything but a beacon; a run of
/// negative time; witnessed and not online; some of the Push's facts without the rest, or a book
/// this build has no name for; a bench on a line this build has no name for, or a line twice.
fn study_of(entity: &ViewEntity, kind: EntityKind) -> Result<Option<Study>, &'static str> {
    let Some(study) = entity.study.as_ref() else {
        return Ok(None);
    };
    if kind != EntityKind::Beacon {
        return Err("carries a Stake's study and is no beacon");
    }
    let run_ms = study
        .run_ms
        .map(|run| u32::try_from(run).map_err(|_| "has a study run of negative time"))
        .transpose()?;
    let standing = match (study.online, study.witnessed) {
        (false, false) => Standing::Offline,
        (true, false) => Standing::Online,
        (true, true) => Standing::Witnessed,
        (false, true) => return Err("is said witnessed by the network and not online"),
    };
    let push = match (study.countersigned, study.book, study.challenges_passed) {
        (None, 0, None) => None,
        (Some(countersigned), book, Some(challenges_passed)) => Some(PushStudy {
            countersigned,
            book: Book::of_wire(book).ok_or("has a Push's study with no book this build names")?,
            challenges_passed,
        }),
        _ => return Err("carries some of a Push's study without the rest"),
    };
    let mut proof: Vec<BenchProof> = Vec::with_capacity(study.proof.len());
    for bench in &study.proof {
        let line = StudyLine::of_wire(bench.line)
            .ok_or("has a bench on a line this build has no name for")?;
        if proof.iter().any(|held| held.line == line) {
            return Err("has two benches on one line");
        }
        proof.push(BenchProof {
            line,
            kept: bench.kept,
            loose: bench.loose,
        });
    }
    Ok(Some(Study {
        run_ms,
        standing,
        push,
        proof,
    }))
}

/// A view entity's line of study: the schema names one on a Proving House only, a structure.
///
/// # Errors
///
/// Why the line is drawn nowhere the gateway said: a line on anything but a structure, or one
/// this build has no name for.
fn line_of(entity: &ViewEntity, kind: EntityKind) -> Result<Option<StudyLine>, &'static str> {
    if entity.line == 0 {
        return Ok(None);
    }
    if kind != EntityKind::Structure {
        return Err("names a line of study and is no structure");
    }
    StudyLine::of_wire(entity.line)
        .map(Some)
        .ok_or("names a line of study this build has no name for")
}

/// A view entity's two reaches, as sent: a Sentry's arc's beside its facing (decisions-log item
/// 256) and a gun with no arc's danger area (decisions-log item 307).
///
/// # Errors
///
/// The refusal's words: an arc's reach with no facing or of zero; a danger area [`danger_of`]
/// refuses; a gun's reach on anything but a structure or a beacon (an autocannon, a mortar, a
/// core), or beside an arc, which is a Sentry's. Each is drawn nowhere the gateway said.
fn reaches_of(
    entity: &ViewEntity,
    kind: EntityKind,
    heading: Option<u16>,
) -> Result<(Option<NonZeroU32>, Option<Danger>), &'static str> {
    let arc = match entity.arc_reach_voxels {
        None => None,
        Some(_) if heading.is_none() => return Err("carries an arc's reach and no facing"),
        Some(reach) => Some(NonZeroU32::new(reach).ok_or("has an arc of reach zero")?),
    };
    let danger = danger_of(entity.reach_voxels, entity.blast_voxels)?;
    if danger.is_some() {
        if !matches!(kind, EntityKind::Structure | EntityKind::Beacon) {
            return Err("carries a gun's reach and is no structure or beacon");
        }
        if arc.is_some() {
            return Err("carries an arc's reach and a gun's reach both");
        }
    }
    Ok((arc, danger))
}

/// How far a view entity's pulse reaches, as sent: a Sensor Spire's, which is a structure and
/// no gun.
///
/// # Errors
///
/// Why the pulse is drawn nowhere the gateway said: a reach on anything but a structure, beside a
/// gun's own reach, or of zero.
fn pulse_reach_of(
    entity: &ViewEntity,
    kind: EntityKind,
) -> Result<Option<NonZeroU32>, &'static str> {
    let Some(reach) = entity.pulse_reach_voxels else {
        return Ok(None);
    };
    if kind != EntityKind::Structure {
        return Err("carries a pulse's reach and is no structure");
    }
    if entity.arc_reach_voxels.is_some() || entity.reach_voxels.is_some() {
        return Err("carries a pulse's reach and a gun's reach both");
    }
    NonZeroU32::new(reach)
        .map(Some)
        .ok_or("has a pulse of reach zero")
}

/// Whether a view entity's marks and weapon fit its kind: a mark names a unit, a structure or a
/// beacon, and a shot is a unit's, a structure's or a core's; either on anything else is drawn
/// nowhere the gateway said.
fn marks_and_weapon_fit(entity: &ViewEntity, kind: EntityKind) -> Result<(), &'static str> {
    let stands = matches!(
        kind,
        EntityKind::Unit | EntityKind::Structure | EntityKind::Beacon
    );
    if !entity.marked_by.is_empty() && !stands {
        return Err("is said to be marked and is no unit, structure or beacon");
    }
    if entity.fired.is_some() && !stands {
        return Err("is said to have fired and is no unit, structure or beacon");
    }
    Ok(())
}

/// A view entity's cable (S4's slice 3): the schema sets two ends and whether it is whole on
/// every cable and on nothing else, and a cut only on a cable that is not whole.
///
/// # Errors
///
/// Why the cable is drawn nowhere the gateway said: a cable's fields on anything but a cable;
/// a cable without its two ends, or with one end twice, or without whether it is whole; a cut
/// on a whole cable.
fn cable_of(entity: &ViewEntity, kind: EntityKind) -> Result<Option<CableLine>, &'static str> {
    if kind != EntityKind::Cable {
        return if entity.cable_ends.is_empty() && entity.whole.is_none() && entity.cut_at.is_none()
        {
            Ok(None)
        } else {
            Err("carries a cable's line and is no cable")
        };
    }
    let [from, to] = entity.cable_ends.as_slice() else {
        return Err("is a cable without its two ends");
    };
    if from == to {
        return Err("is a cable with one Stake at both ends");
    }
    let whole = entity
        .whole
        .ok_or("is a cable that says nothing of being whole")?;
    let cut_at = entity
        .cut_at
        .as_ref()
        .map(|voxel| [voxel.x, voxel.y, voxel.z]);
    if whole && cut_at.is_some() {
        return Err("is a whole cable with a cut");
    }
    Ok(Some(CableLine {
        ends: [from.clone(), to.clone()],
        whole,
        cut_at,
    }))
}

/// A view entity's holdfast (S4's slice 2): the schema sets a grade on every beacon and on
/// nothing else, a pressed grade only above the grade in force, and the entry pip only while
/// the record holds no vouch. The record is told only where it is higher than the grade in
/// force (`pressed`); where none is sent the record may lie below the grade in force (a grade
/// a link holds up, from S4's slice 3), so only a pressed grade the view names vouched rules
/// the pip out.
///
/// # Errors
///
/// Why the entity's holdfast is drawn nowhere the gateway said: a grade, a pressed grade or a
/// pip on anything but a beacon; a beacon with no grade, or one this build cannot name; a
/// pressed grade no higher than the grade in force; a pip beside a pressed grade of Vouched or
/// higher; a surety the view never sends ([`surety_fits`]).
fn holdfast_of(entity: &ViewEntity, kind: EntityKind) -> Result<Option<Holdfast>, &'static str> {
    if kind != EntityKind::Beacon {
        return if entity.grade == 0
            && entity.pressed == 0
            && entity.entered.is_none()
            && entity.underwritten.is_none()
            && entity.guarantors.is_empty()
        {
            Ok(None)
        } else {
            Err("carries a holdfast and is no beacon")
        };
    }
    let grade = Grade::of_wire(entity.grade).ok_or("is a beacon with no grade this build names")?;
    let pressed = match entity.pressed {
        0 => None,
        pressed => {
            Some(Grade::of_wire(pressed).ok_or("has a pressed grade this build has no name for")?)
        }
    };
    if pressed.is_some_and(|pressed| pressed <= grade) {
        return Err("has a pressed grade no higher than its grade in force");
    }
    if entity.entered.is_some() && pressed.is_some_and(|pressed| pressed >= Grade::Vouched) {
        return Err("is said to be entered and its pressed record holds a vouch");
    }
    let underwritten = surety_fits(entity, grade, pressed)?;
    Ok(Some(Holdfast {
        grade,
        pressed,
        entered: entity.entered,
        underwritten,
    }))
}

/// Whether a beacon is told as a guarantor, once its surety is checked for the shape the view
/// sends (M4's surety; `holdfast.md`, section 7): `underwritten` only ever true, and never on a
/// Stake told entered (a guarantor's record holds a hand vouch, and the pip is told only while
/// none does) nor on a ward; a ward's guarantors only beside a grade in force of Vouched and no
/// pressed grade (Vouched rests on them, and its record holds no vouch), each named once, and
/// never the ward itself.
///
/// # Errors
///
/// The refusal's words, for a surety drawn nowhere the gateway said.
fn surety_fits(
    entity: &ViewEntity,
    grade: Grade,
    pressed: Option<Grade>,
) -> Result<bool, &'static str> {
    let underwritten = match entity.underwritten {
        None => false,
        Some(false) => return Err("is told underwritten false, which the view never sends"),
        Some(true) => true,
    };
    if underwritten && entity.entered.is_some() {
        return Err("is said to be a guarantor and entered with no hand vouch");
    }
    if entity.guarantors.is_empty() {
        return Ok(underwritten);
    }
    if underwritten {
        return Err("is said to be a guarantor and a ward");
    }
    if grade != Grade::Vouched || pressed.is_some() {
        return Err("is said to be a ward and is not Vouched through its guarantors alone");
    }
    if entity.guarantors.contains(&entity.id) {
        return Err("is said to be its own guarantor");
    }
    let mut named: Vec<&String> = entity.guarantors.iter().collect();
    named.sort_unstable();
    named.dedup();
    if named.len() != entity.guarantors.len() {
        return Err("names a guarantor twice");
    }
    Ok(false)
}

/// Decodes one `get_view` result from its text.
///
/// # Errors
///
/// As [`decode_page`], plus [`BridgeError::Schema`] when the text is not JSON.
pub fn decode_page_text(text: &str) -> Result<Page, BridgeError> {
    decode_page(&json::read(text)?)
}

/// A sim-axes chunk origin as the mesher's chunk coordinates.
///
/// The sim's y is north and its z is up; the mesher's y is up and its z is north
/// ([`crate::chunks`]). `None` for an origin that is negative or not a multiple of the chunk
/// edge.
#[must_use]
pub fn chunk_coords_of(origin: [i32; 3]) -> Option<[i32; 3]> {
    let edge = CHUNK_EDGE_I32;
    let mut out = [0_i32; 3];
    for (slot, value) in out.iter_mut().zip(origin) {
        if value < 0 || value.checked_rem(edge)? != 0 {
            return None;
        }
        *slot = value.checked_div(edge)?;
    }
    let [east, north, up] = out;
    Some([east, up, north])
}

/// How many voxel boundaries a pick ray crosses before it gives up: longer than the
/// camera's farthest reach across the whole map.
///
/// PLACEHOLDER: the pick reach — OWNER, ruled at the demo to stand for now.
/// It is a presentation bound with no rule behind it, ruled with the camera's other numbers
/// (decisions-log item 126 (2) (b); register D-23).
pub const PICK_REACH: usize = 4096;

/// The whole map as this client holds it, once a keyframe has established it.
#[derive(Debug)]
struct MapState {
    grid: ChunkGrid,
    /// Chunk-major, mesher order, palette ids — the layout [`LightField`] and
    /// [`chunk_view`] borrow.
    materials: Vec<u8>,
    light: LightField,
    queue: DrainQueue,
    borders: ChunkBorders,
    /// The last surface byte size per chunk, for the drain's byte budget.
    sizes: Vec<usize>,
}

/// What one page did to the model.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Applied {
    /// Whether the view is complete; `false` while more pages are waiting.
    pub complete: bool,
    /// The cursor to read from next.
    pub next_cursor: String,
    /// The page's `at_ms`.
    pub at_ms: i32,
    /// How many chunks the page carried.
    pub chunks: usize,
    /// How many chunks went onto the drain queue because of it.
    pub queued: usize,
    /// Whether the chunk grid was established or re-established by it — the renderer is
    /// rebuilt when it is.
    pub grid_changed: bool,
    /// The test switch as the page said it stands.
    pub test_switch: TestSwitch,
    /// The match's phase, as the page's own footer says it.
    pub phase: Phase,
    /// The cells seen, where the page says them.
    pub seen_cells: Option<SeenCells>,
}

/// The columns of a cable's run from `from` to `to`, both ends included, as the sim walks one
/// (`pharmakos_sim::cable::Run`): one axis a step, so each column touches the last by a face; an
/// axis already at its end never steps, and otherwise the error term picks the axis the
/// straight line is further behind on. The client never links the sim (`CLIENT_WALL`), so the
/// walk is written twice and held equal by the sim's committed vectors
/// (`crates/sim/tests/vectors/cable_runs.txt`, which `tests/cable_runs.rs` walks).
///
/// # Errors
///
/// [`BridgeError::View`] for a step past `i32`, which a walk between two `i32` columns never
/// takes.
pub fn run_columns(from: [i32; 2], to: [i32; 2]) -> Result<Vec<[i32; 2]>, BridgeError> {
    let [x0, y0] = from;
    let [x1, y1] = to;
    let dx = (i64::from(x1) - i64::from(x0)).abs();
    let dy = (i64::from(y1) - i64::from(y0)).abs();
    let step = [if x1 >= x0 { 1 } else { -1 }, if y1 >= y0 { 1 } else { -1 }];
    let mut error = dx - dy;
    let mut here = from;
    let mut out = Vec::new();
    loop {
        out.push(here);
        if here == to {
            return Ok(out);
        }
        let step_x = if here[0] == x1 {
            false
        } else if here[1] == y1 {
            true
        } else {
            error * 2 > -dy
        };
        let past = || BridgeError::View(format!("a run from {from:?} to {to:?} left i32"));
        if step_x {
            error -= dy;
            here[0] = here[0].checked_add(step[0]).ok_or_else(past)?;
        } else {
            error += dx;
            here[1] = here[1].checked_add(step[1]).ok_or_else(past)?;
        }
    }
}

/// The client's copy of the view: every chunk it was sent, the light baked from them, the
/// drain queue, and the latest entity list.
#[derive(Debug)]
pub struct ViewModel {
    params: LightParams,
    budget: DrainBudget,
    /// The map's extent in voxels, sim axes, from the rules table's `map` row: no chunk
    /// origin at or beyond it is taken.
    extent: [u32; 3],
    /// The map's height in voxels, the extent's third axis, checked once to fit the
    /// sim-axes `i32` a column search counts in.
    height: i32,
    /// Every chunk ever received, keyed by its sim-axes origin, in mesher order.
    held: BTreeMap<[i32; 3], Vec<u8>>,
    /// Origins whose bytes changed since the last completing page.
    changed: BTreeSet<[i32; 3]>,
    map: Option<MapState>,
    entities: Vec<Entity>,
    /// The entities of the listing being paged, joined page by page until its completing page
    /// (S3's `outcap`), and dropped when another listing begins ([`ViewModel::begin_listing`]).
    paging: Vec<Entity>,
    /// The remembered contacts of the latest complete listing, and of the one being paged, held
    /// as the entities are.
    remembered: Vec<Remembered>,
    paging_remembered: Vec<Remembered>,
    /// What the seat was told was heard, likewise.
    heard: Vec<HeardPatch>,
    paging_heard: Vec<HeardPatch>,
    /// The phase the listing being paged began in: the gateway holds a listing as it stood then, and
    /// its later pages' footers say the phase each was served in.
    paging_phase: Option<Phase>,
    /// Drain calls so far: the drain queue's frame counter.
    drains: u64,
}

impl ViewModel {
    /// An empty model that will bake with `params`, drain under `budget` and take chunks
    /// inside `extent` (voxels, sim axes) — all three read from the rules table by
    /// [`crate::rules`].
    ///
    /// # Errors
    ///
    /// [`BridgeError::View`] when an axis of `extent` does not fit the `i32` the sim's
    /// voxel coordinates are counted in: no chunk origin past it could ever be sent.
    pub fn new(
        params: LightParams,
        budget: DrainBudget,
        extent: [u32; 3],
    ) -> Result<Self, BridgeError> {
        for axis in extent {
            if i32::try_from(axis).is_err() {
                return Err(BridgeError::View(format!(
                    "the map's extent {extent:?} does not fit the sim's voxel coordinates"
                )));
            }
        }
        let [_, _, top] = extent;
        let height = i32::try_from(top).map_err(|_| {
            BridgeError::View(format!("the map's height {top} does not fit an i32"))
        })?;
        Ok(Self {
            params,
            budget,
            extent,
            height,
            held: BTreeMap::new(),
            changed: BTreeSet::new(),
            map: None,
            entities: Vec::new(),
            paging: Vec::new(),
            remembered: Vec::new(),
            paging_remembered: Vec::new(),
            heard: Vec::new(),
            paging_heard: Vec::new(),
            paging_phase: None,
            drains: 0,
        })
    }

    /// The chunk grid, once a keyframe has established it.
    #[must_use]
    pub fn grid(&self) -> Option<ChunkGrid> {
        self.map.as_ref().map(|map| map.grid)
    }

    /// How many chunks are waiting on the drain queue.
    #[must_use]
    pub fn pending(&self) -> usize {
        self.map.as_ref().map_or(0, |map| map.queue.len())
    }

    /// The latest complete entity list.
    #[must_use]
    pub fn entities(&self) -> &[Entity] {
        &self.entities
    }

    /// The latest complete list of contacts the seat remembers and does not see.
    #[must_use]
    pub fn remembered(&self) -> &[Remembered] {
        &self.remembered
    }

    /// What the seat was told was heard, in the last complete view, in the order sent.
    #[must_use]
    pub fn heard(&self) -> &[HeardPatch] {
        &self.heard
    }

    /// The square of the map ([`crate::heard::Patch`]) the column `at` is in, along x and up y, or
    /// `None` off the map.
    #[must_use]
    pub fn heard_square(&self, at: [i64; 2]) -> Option<[usize; 2]> {
        let [x, y] = at;
        let [across, down] = self.columns().map(i64::from);
        // The first square that ends past the column, each a sixteenth of the side.
        let along = |at: i64, side: i64| {
            (0..ALONG)
                .zip(1_i64..)
                .find(|(_, end)| (0..side).contains(&at) && at * 16 < end * side)
                .map(|(square, _)| square)
        };
        Some([along(x, across)?, along(y, down)?])
    }

    /// The map's columns along x and along y.
    #[must_use]
    pub const fn columns(&self) -> [u32; 2] {
        let [x, y, _] = self.extent;
        [x, y]
    }

    /// A new listing begins (a keyframe, or the first page after a completing one): the
    /// entities joined from a listing that did not complete are dropped, so no page of it is
    /// mistaken for this one's. The rig, which asks every page, says when ([`crate::rig::Answer`]'s
    /// `view_starts`); the model does not read the gateway's cursor, which is opaque.
    pub fn begin_listing(&mut self) {
        self.paging.clear();
        self.paging_remembered.clear();
        self.paging_heard.clear();
        self.paging_phase = None;
    }

    /// Reads one `get_view` result, the footer included, as the next page of the listing being
    /// paged, or as the first of another.
    ///
    /// # Errors
    ///
    /// As [`decode_page`].
    pub fn decode(&self, result: &Json) -> Result<Page, BridgeError> {
        decode_page_of(result, self.paging_phase)
    }

    /// How many chunks this client holds.
    #[must_use]
    pub fn held(&self) -> usize {
        self.held.len()
    }

    /// The voxel of ground a ray from the camera points at: the empty voxel in front of the
    /// first solid face the ray meets, in the SIM's axes (x east, y north, z up), which is
    /// where a commander would stand. `None` when the ray meets nothing within
    /// [`PICK_REACH`] voxels, or starts inside the ground.
    ///
    /// `origin` and `direction` are in the WORLD's axes (x east, y up, z north). This is
    /// picking — which voxel is under the cursor — and a presentation question: the walk
    /// reads only the chunks this client was sent, and whether the voxel is somewhere a
    /// beacon may go is the verifier's answer, asked for by the editor (T19's ghost).
    #[must_use]
    pub fn pick(&self, origin: [f32; 3], direction: [f32; 3]) -> Option<[i32; 3]> {
        let length = direction
            .iter()
            .map(|value| value * value)
            .sum::<f32>()
            .sqrt();
        if length.is_nan() || length <= 0.0 {
            return None;
        }
        let direction = direction.map(|value| value / length);
        let mut cell = origin.map(|value| value.floor() as i32);
        if self.solid_world(cell) {
            return None;
        }
        let setup = |d: f32, o: f32, c: i32| -> (i32, f32, f32) {
            if d > 0.0 {
                (1, ((c as f32) + 1.0 - o) / d, 1.0 / d)
            } else if d < 0.0 {
                (-1, (o - (c as f32)) / -d, 1.0 / -d)
            } else {
                (0, f32::INFINITY, f32::INFINITY)
            }
        };
        let [dx, dy, dz] = direction;
        let [ox, oy, oz] = origin;
        let [cx, cy, cz] = cell;
        let setups = [setup(dx, ox, cx), setup(dy, oy, cy), setup(dz, oz, cz)];
        let step = setups.map(|one| one.0);
        let mut next = setups.map(|one| one.1);
        let delta = setups.map(|one| one.2);
        for _ in 0..PICK_REACH {
            let previous = cell;
            let [east, up, north] = next;
            let axis = if east <= up && east <= north {
                0
            } else if up <= north {
                1
            } else {
                2
            };
            if let (Some(position), Some(time), Some(by), Some(stride)) = (
                cell.get_mut(axis),
                next.get_mut(axis),
                step.get(axis),
                delta.get(axis),
            ) {
                *position = position.saturating_add(*by);
                *time += stride;
            }
            if self.solid_world(cell) {
                let [x, up, north] = previous;
                return Some([x, north, up]);
            }
        }
        None
    }

    /// The ground at column `(x, y)` (sim axes): the empty voxel above the highest solid one
    /// the chunks held show there, as a sim-axes `z`, which is where a marker or a pick point
    /// for that column stands. `None` when this client holds no solid voxel in the column.
    ///
    /// Presentation, like [`ViewModel::pick`]: it reads only what this client was sent, and
    /// says where to draw, never whether anything may stand there.
    #[must_use]
    pub fn ground_at(&self, x: i32, y: i32) -> Option<i32> {
        (0..self.height)
            .rev()
            .find(|up| self.solid_world([x, *up, y]))
            .and_then(|up| up.checked_add(1))
    }

    /// The ground under a cable's run from the column `from` to the column `to` (sim axes, x and
    /// y), both ends included, walked as the sim walks a run ([`run_columns`]): each column with
    /// the ground this client holds there ([`ViewModel::ground_at`]). `None` when it holds no
    /// ground in some column of the run, so a ribbon is drawn only where every column of it is
    /// known (the watch pass's W5c, decisions-log item 284). It says where to draw, never
    /// whether the sim has laid the cable there.
    ///
    /// # Errors
    ///
    /// [`BridgeError::View`] for an end off the map, which bounds the walk by the map's size.
    pub fn ground_run(
        &self,
        from: [i32; 2],
        to: [i32; 2],
    ) -> Result<Option<Vec<[i32; 3]>>, BridgeError> {
        let [width, depth, _] = self.extent;
        for [x, y] in [from, to] {
            let on = |value: i32, size: u32| u32::try_from(value).is_ok_and(|value| value < size);
            if !on(x, width) || !on(y, depth) {
                return Err(BridgeError::View(format!(
                    "a cable's run ends at ({x}, {y}), off the map"
                )));
            }
        }
        let mut out = Vec::new();
        for [x, y] in run_columns(from, to)? {
            let Some(ground) = self.ground_at(x, y) else {
                return Ok(None);
            };
            out.push([x, y, ground]);
        }
        Ok(Some(out))
    }

    /// Whether the voxel at `world` (x east, y up, z north) is solid in the chunks held.
    fn solid_world(&self, world: [i32; 3]) -> bool {
        let edge = CHUNK_EDGE_I32;
        let [x, up, north] = world;
        if x < 0 || up < 0 || north < 0 {
            return false;
        }
        let local = |value: i32| value.rem_euclid(edge);
        let origin = [
            x.saturating_sub(local(x)),
            north.saturating_sub(local(north)),
            up.saturating_sub(local(up)),
        ];
        let Some(bytes) = self.held.get(&origin) else {
            return false;
        };
        let (Ok(mx), Ok(my), Ok(mz)) = (
            usize::try_from(local(x)),
            usize::try_from(local(up)),
            usize::try_from(local(north)),
        ) else {
            return false;
        };
        bytes
            .get(pharmakos_mesher::voxel_index(mx, my, mz))
            .is_some_and(|material| *material != AIR)
    }

    /// Stores one page, and on a completing page bakes and queues what changed.
    ///
    /// # Errors
    ///
    /// [`BridgeError::View`] when a chunk's origin lies outside the map's extent, when the cells
    /// seen are not the map's, when the grid cannot be built from the chunks held, or when the light
    /// bake refuses the map.
    /// A page with a chunk outside the map is refused whole, before anything is stored; so is a
    /// completing page whose listing remembers a contact twice, or one it lists as an entity.
    pub fn apply(&mut self, page: Page) -> Result<Applied, BridgeError> {
        if let Some(outside) = page.chunks.iter().find(|chunk| !self.inside(chunk.origin)) {
            return Err(BridgeError::View(format!(
                "a chunk's origin {:?} is outside the map's extent {:?}",
                outside.origin, self.extent
            )));
        }
        if let Some(cells) = &page.seen_cells
            && !cells.are_of(self.extent)
        {
            return Err(BridgeError::View(format!(
                "the cells seen are {} in rows of {}, not those of a map of {:?} voxels",
                cells.seen.len(),
                cells.width,
                self.extent
            )));
        }
        // A look larger than the map on any axis is drawn nowhere the gateway could have meant
        // (fix pass 1): the page is refused, as an entity's other impossible fields refuse it.
        let drawn = page.entities.iter().map(|one| (&one.id, one.look));
        let seen = page.remembered.iter().map(|one| match one.kind {
            RememberedKind::Structure(_, look) => (&one.id, Some(look)),
            RememberedKind::Unit(_) | RememberedKind::Stake => (&one.id, None),
        });
        if let Some((id, look)) = drawn.chain(seen).find_map(|(id, look)| {
            look.filter(|look| {
                look.size
                    .iter()
                    .zip(self.extent)
                    .any(|(edge, axis)| edge.get() > axis)
            })
            .map(|look| (id, look))
        }) {
            return Err(BridgeError::View(format!(
                "the entity {id:?} has a look of {:?} voxels, past the map's extent {:?}",
                look.size.map(NonZeroU32::get),
                self.extent
            )));
        }
        if page.complete {
            self.each_contact_once(&page)?;
        }
        check_listing(self.paging_heard.iter().chain(&page.heard)).map_err(BridgeError::Heard)?;
        let chunks = page.chunks.len();
        for chunk in page.chunks {
            if self.held.get(&chunk.origin) != Some(&chunk.materials) {
                self.changed.insert(chunk.origin);
                self.held.insert(chunk.origin, chunk.materials);
            }
        }
        let mut queued = 0;
        let mut grid_changed = false;
        self.paging.extend(page.entities);
        self.paging_remembered.extend(page.remembered);
        self.paging_heard.extend(page.heard);
        self.paging_phase = (!page.complete).then_some(page.phase);
        if page.complete {
            self.entities = std::mem::take(&mut self.paging);
            self.remembered = std::mem::take(&mut self.paging_remembered);
            self.heard = std::mem::take(&mut self.paging_heard);
            let outside = self.map.as_ref().is_some_and(|map| {
                self.changed
                    .iter()
                    .any(|origin| index_of(map.grid, *origin).is_none())
            });
            if self.map.is_none() || outside {
                self.build()?;
                grid_changed = true;
                queued = self.pending();
            } else {
                queued = self.rebake_changed()?;
            }
            self.changed.clear();
        }
        Ok(Applied {
            complete: page.complete,
            next_cursor: page.next_cursor,
            at_ms: page.at_ms,
            chunks,
            queued,
            grid_changed,
            test_switch: page.test_switch,
            phase: page.phase,
            seen_cells: page.seen_cells,
        })
    }

    /// Refuses the completing `page` of a listing that remembers one contact twice, or one its
    /// entities hold, which the gateway never sends: drawn, it would stand in two places.
    fn each_contact_once(&self, page: &Page) -> Result<(), BridgeError> {
        let mut told: BTreeSet<&str> = self
            .paging
            .iter()
            .chain(&page.entities)
            .map(|one| one.id.as_str())
            .collect();
        for one in self.paging_remembered.iter().chain(&page.remembered) {
            if !told.insert(&one.id) {
                return Err(BridgeError::View(format!(
                    "the contact {:?} is remembered and listed already",
                    one.id
                )));
            }
        }
        Ok(())
    }

    /// Whether a chunk at `origin` lies inside the map: every axis non-negative and below
    /// the extent. [`decode_page`] has already refused a negative or off-grid origin.
    fn inside(&self, origin: [i32; 3]) -> bool {
        origin
            .iter()
            .zip(self.extent)
            .all(|(value, limit)| u32::try_from(*value).is_ok_and(|value| value < limit))
    }

    /// Builds the grid from every chunk held, bakes the whole map and queues every chunk.
    fn build(&mut self) -> Result<(), BridgeError> {
        let mut extent = [0_i32; 3];
        for origin in self.held.keys() {
            let coords = chunk_coords_of(*origin)
                .ok_or_else(|| BridgeError::View(format!("{origin:?} is not a chunk origin")))?;
            for (slot, value) in extent.iter_mut().zip(coords) {
                *slot = (*slot).max(value.saturating_add(1));
            }
        }
        let [x, y, z] = extent.map(u32::try_from);
        let (Ok(x), Ok(y), Ok(z)) = (x, y, z) else {
            return Err(BridgeError::View(format!(
                "the chunks held span {extent:?} chunks, which is not a grid"
            )));
        };
        let grid = ChunkGrid::new(x, y, z)
            .map_err(|error| BridgeError::View(format!("no chunk grid: {error}")))?;
        let mut materials = vec![AIR; grid.voxel_count()];
        for (origin, bytes) in &self.held {
            if let Some(slot) = slice_of(grid, &mut materials, *origin) {
                slot.copy_from_slice(bytes);
            }
        }
        let mut light = LightField::new(grid, self.params);
        light
            .bake_all(&materials)
            .map_err(|error| BridgeError::View(format!("the light bake refused: {error}")))?;
        let mut queue = DrainQueue::new(grid, self.budget);
        for chunk in 0..grid.chunk_count() {
            queue.push(chunk, self.drains);
        }
        let count = chunk_slot(grid.chunk_count());
        self.map = Some(MapState {
            grid,
            materials,
            light,
            queue,
            borders: ChunkBorders::new(),
            sizes: vec![0; count],
        });
        Ok(())
    }

    /// Writes the changed chunks into the map, relights what they changed and queues the
    /// chunks whose mesh moved.
    ///
    /// Each changed chunk is compared with the copy the map holds, voxel by voxel, and only
    /// the box of voxels that differ is handed to the mesher's bounded relight
    /// ([`LightField::relight`]), which re-bakes box by box, or in one whole bake when the
    /// boxes together are larger than the map, and names exactly the chunks whose mesh the
    /// edits changed. Before S2 a changed chunk re-baked and queued its whole padded box,
    /// and more than 16 changed chunks re-baked the whole map and queued every chunk of it,
    /// so a crater stream at speed queued the map (S2's plan, task `view`). A diff of two
    /// copies of what the gateway sent decides nothing: it is where to redraw.
    fn rebake_changed(&mut self) -> Result<usize, BridgeError> {
        let Some(map) = self.map.as_mut() else {
            return Ok(0);
        };
        if self.changed.is_empty() {
            return Ok(0);
        }
        let before = map.queue.len();
        let mut edits: Vec<([i32; 3], [i32; 3])> = Vec::with_capacity(self.changed.len());
        for origin in &self.changed {
            let bytes = self.held.get(origin).ok_or_else(|| {
                BridgeError::View(format!("the changed chunk at {origin:?} is not held"))
            })?;
            let corner = mesher_corner(*origin)
                .ok_or_else(|| BridgeError::View(format!("{origin:?} is not a chunk origin")))?;
            let slot = slice_of(map.grid, &mut map.materials, *origin).ok_or_else(|| {
                BridgeError::View(format!("the chunk at {origin:?} is outside the grid"))
            })?;
            if let Some(edit) = edited_box(slot, bytes, corner) {
                edits.push(edit);
            }
            slot.copy_from_slice(bytes);
        }
        let mut dirty: Vec<u32> = Vec::new();
        map.light
            .relight(&map.materials, &edits, &mut dirty)
            .map_err(|error| BridgeError::View(format!("the light bake refused: {error}")))?;
        for chunk in dirty {
            map.queue.push(chunk, self.drains);
        }
        Ok(map.queue.len().saturating_sub(before))
    }

    /// This drain's chunks, in item 54's order, under the rules table's K and B.
    ///
    /// `camera_chunk` is the camera's chunk in the MESHER's axes. Each call is one drain
    /// "frame" to the queue, so a chunk's age counts drains, which is what the ageing term
    /// was defined over.
    pub fn next_uploads(&mut self, camera_chunk: [i32; 3]) -> Vec<u32> {
        self.drains = self.drains.saturating_add(1);
        let drains = self.drains;
        let Some(map) = self.map.as_mut() else {
            return Vec::new();
        };
        let sizes = &map.sizes;
        map.queue.drain(drains, camera_chunk, |chunk| {
            sizes.get(chunk_slot(chunk)).copied().unwrap_or(0)
        })
    }

    /// Meshes one chunk of the map with its six real neighbours and its baked light.
    ///
    /// Returns the chunk's corner in the MESHER's axes, in voxels, which is where its
    /// instance is placed.
    ///
    /// # Errors
    ///
    /// [`BridgeError::View`] before a keyframe, [`BridgeError::Chunk`] for an index outside
    /// the grid, and whatever the mesher refuses.
    pub fn mesh(
        &mut self,
        chunk: u32,
        mesher: &mut Mesher,
        buffers: &mut MeshBuffers,
    ) -> Result<[i32; 3], BridgeError> {
        let Some(map) = self.map.as_mut() else {
            return Err(BridgeError::View("no keyframe has arrived yet".to_owned()));
        };
        let coords = map
            .grid
            .chunk_coords(chunk)
            .ok_or_else(|| BridgeError::View(format!("chunk {chunk} is outside the map")))?;
        map.borders.gather(
            map.grid,
            &map.materials,
            map.light.all(),
            self.params,
            chunk,
        )?;
        let view = chunk_view(&map.materials, &map.light, &map.borders, chunk)?;
        mesher.mesh_chunk_into(&view, buffers)?;
        if let Some(size) = map.sizes.get_mut(chunk_slot(chunk)) {
            *size = gpu_surface_bytes(buffers);
        }
        let edge = CHUNK_EDGE_I32;
        Ok(coords.map(|value| value.saturating_mul(edge)))
    }
}

/// A sim-axes chunk origin as the chunk's lowest voxel in the MESHER's axes.
fn mesher_corner(origin: [i32; 3]) -> Option<[i32; 3]> {
    let coords = chunk_coords_of(origin)?;
    Some(coords.map(|value| value.saturating_mul(CHUNK_EDGE_I32)))
}

/// The inclusive box, in map voxels and the mesher's axes, of the voxels whose material
/// differs between two copies of one chunk whose lowest voxel is `corner`; `None` when the
/// copies agree. Both are in the mesher's order, `x + 32 z + 1024 y`, which the loops
/// below walk in.
fn edited_box(old: &[u8], new: &[u8], corner: [i32; 3]) -> Option<([i32; 3], [i32; 3])> {
    let mut pairs = old.iter().zip(new);
    let mut bounds: Option<([i32; 3], [i32; 3])> = None;
    for y in 0..CHUNK_EDGE_I32 {
        for z in 0..CHUNK_EDGE_I32 {
            for x in 0..CHUNK_EDGE_I32 {
                if pairs.next().is_some_and(|(was, now)| was != now) {
                    let at = [
                        corner[0].saturating_add(x),
                        corner[1].saturating_add(y),
                        corner[2].saturating_add(z),
                    ];
                    bounds = Some(match bounds {
                        None => (at, at),
                        Some((lo, hi)) => (
                            [lo[0].min(at[0]), lo[1].min(at[1]), lo[2].min(at[2])],
                            [hi[0].max(at[0]), hi[1].max(at[1]), hi[2].max(at[2])],
                        ),
                    });
                }
            }
        }
    }
    bounds
}

/// The mesher chunk index of a sim-axes origin, when it is inside `grid`.
fn index_of(grid: ChunkGrid, origin: [i32; 3]) -> Option<u32> {
    grid.chunk_index(chunk_coords_of(origin)?)
}

/// The slice of a chunk-major map that holds the chunk at `origin`.
fn slice_of(grid: ChunkGrid, materials: &mut [u8], origin: [i32; 3]) -> Option<&mut [u8]> {
    let index = chunk_slot(index_of(grid, origin)?);
    let from = index.checked_mul(CHUNK_VOLUME)?;
    materials.get_mut(from..from.checked_add(CHUNK_VOLUME)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pharmakos_proto::gp::api::v1::{ViewChunk, ViewEntity};
    use pharmakos_proto::gp::v1::Voxel;

    /// The committed map's extent, `map.size_*` in rules/rules.v1.json.
    const EXTENT: [u32; 3] = [384, 384, 64];

    fn params() -> LightParams {
        LightParams::new(15, 1).expect("the committed pair")
    }

    fn budget() -> DrainBudget {
        DrainBudget {
            surfaces_per_frame: 4,
            bytes_per_frame: 512 * 1024,
            age_frames: 2,
        }
    }

    /// A chunk in SIM order: a floor `depth` voxels deep of `material`.
    fn floor(depth: usize, material: u8) -> Vec<u8> {
        let mut out = vec![0_u8; CHUNK_VOLUME];
        for (index, slot) in out.iter_mut().enumerate() {
            if index.checked_div(1024).unwrap_or(0) < depth {
                *slot = material;
            }
        }
        out
    }

    fn result(chunks: &[([i32; 3], Vec<u8>)], complete: bool) -> Json {
        let response = GetViewResponse {
            at_ms: 0,
            chunks: chunks
                .iter()
                .map(|(origin, sim)| ViewChunk {
                    origin: Some(Voxel {
                        x: origin[0],
                        y: origin[1],
                        z: origin[2],
                    }),
                    voxels_rle: chunk_rle::encode(sim),
                })
                .collect(),
            // The entities follow the chunks: here, on the completing page.
            entities: if complete {
                vec![ViewEntity {
                    id: "u_1".to_owned(),
                    kind: view_entity::Kind::Unit.into(),
                    subtype: "commander".to_owned(),
                    owner: "seat.0".to_owned(),
                    at: Some(Voxel { x: 3, y: 4, z: 5 }),
                    hp: None,
                    max_hp: None,
                    heading: None,
                    ..ViewEntity::default()
                }]
            } else {
                Vec::new()
            },
            next_cursor: "c".to_owned(),
            complete,
            ..GetViewResponse::default()
        };
        let mut value = json::encode_json(&response).expect("encodes");
        if let Json::Object(entries) = &mut value {
            entries.push((
                STATUS_KEY.to_owned(),
                json::read(r#"{"phase":"lull","round":1}"#).expect("json"),
            ));
        }
        value
    }

    /// The wire's material table, read out of `ViewChunk`'s comment in `gateway.proto`:
    /// every value the table names, from "THE MATERIAL BYTE VALUES" to "ADDITIVE ONLY".
    fn wire_table() -> Vec<u8> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../proto/gp/api/v1/gateway.proto");
        let text = std::fs::read_to_string(&path).expect("gateway.proto reads");
        let from = text
            .find("THE MATERIAL BYTE VALUES")
            .expect("ViewChunk's comment names its table");
        let to = from
            + text
                .get(from..)
                .and_then(|rest| rest.find("ADDITIVE ONLY"))
                .expect("the table ends where the comment says it is additive");
        let mut values: Vec<u8> = Vec::new();
        for line in text.get(from..to).expect("the table's text").lines() {
            let row = line.trim_start_matches(|c: char| c == '/' || c.is_whitespace());
            // A table line starts with a value; a prose line never does.
            if !row.starts_with(|c: char| c.is_ascii_digit()) {
                continue;
            }
            let words: Vec<&str> = row.split_whitespace().collect();
            // A row is `<value>  <name ...>`, one or two to a line.
            for pair in words.windows(2) {
                if let [value, name] = pair
                    && let Ok(value) = value.parse::<u8>()
                    && name.starts_with(|c: char| c.is_ascii_alphabetic())
                {
                    values.push(value);
                }
            }
        }
        values.sort_unstable();
        values.dedup();
        values
    }

    /// No value the wire's table names maps to air but air itself, so no material the sim
    /// writes is drawn as a hole (S2's plan, task `view`; E14). The table runs without a
    /// gap from 0, and a value past it still draws nothing.
    #[test]
    fn every_wire_material_draws() {
        let table = wire_table();
        let expected: Vec<u8> = (0..=37).collect();
        assert_eq!(
            table, expected,
            "the wire's table as gateway.proto names it"
        );
        for value in &table {
            if *value == 0 {
                assert_eq!(palette_of(0), AIR, "air draws nothing");
            } else {
                assert_ne!(palette_of(*value), AIR, "wire material {value} draws");
                let row = usize::from(palette_of(*value));
                assert!(
                    row < pharmakos_mesher::PALETTE.len(),
                    "wire material {value} names palette row {row}, which the palette has"
                );
            }
        }
        let past = table.last().copied().expect("a table") + 1;
        for unknown in past..=255_u8 {
            assert_eq!(palette_of(unknown), AIR, "{unknown} is not in the table");
        }
    }

    /// A wall draws by the seat that built it, whole and cracked apart, and a cracked
    /// terrain voxel draws in its base's cracked row, never as its base or as air.
    #[test]
    fn a_wall_draws_by_its_builder_and_a_cracked_voxel_by_its_base() {
        use pharmakos_mesher::palette;
        let walls: Vec<u8> = (9..=16).map(palette_of).collect();
        let mut distinct = walls.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(
            distinct.len(),
            8,
            "four builders, whole and cracked: {walls:?}"
        );
        assert_eq!(palette_of(19), palette::STONE_CRACKED_ONCE);
        assert_eq!(palette_of(20), palette::STONE_CRACKED_TWICE);
        assert_eq!(palette_of(17), palette::DIRT_CRACKED_ONCE);
        assert_eq!(
            palette_of(21),
            palette_of(25),
            "a seam keeps one row whatever its grade"
        );
        assert_eq!(palette_of(28), palette_of(32), "and a vent");
        assert_eq!(palette_of(33), palette::BEDROCK);
    }

    #[test]
    fn the_footer_is_split_off_and_read_as_a_status() {
        let value = result(&[([0, 0, 0], floor(4, 2))], true);
        let (body, footer) = split_footer(&value);
        assert!(body.get(STATUS_KEY).is_none());
        let status = read_status(&footer.expect("a footer")).expect("a Status");
        assert_eq!(status.round, 1);
    }

    #[test]
    fn a_page_decodes_with_the_unknown_value_drawn_as_air() {
        let mut sim = floor(4, 2);
        if let Some(slot) = sim.get_mut(0) {
            *slot = 200;
        }
        let page = decode_page(&result(&[([32, 0, 0], sim)], true)).expect("decodes");
        let chunk = page.chunks.first().expect("one chunk");
        assert_eq!(chunk.origin, [32, 0, 0]);
        assert_eq!(
            chunk.materials.first().copied(),
            Some(AIR),
            "200 draws nothing"
        );
        assert_eq!(chunk.materials.get(1).copied(), Some(palette_of(2)));
        assert_eq!(page.entities.len(), 1);
        assert_eq!(
            page.entities.first().map(|entity| entity.kind),
            Some(EntityKind::Unit)
        );
    }

    #[test]
    fn a_chunk_off_the_grid_or_short_is_refused_not_drawn() {
        let error = decode_page(&result(&[([5, 0, 0], floor(1, 1))], true))
            .expect_err("5 is not a chunk corner");
        assert!(matches!(error, BridgeError::View(_)), "{error}");
        let error = decode_page(&result(&[([0, 0, 0], vec![1_u8; 100])], true))
            .expect_err("a short run list");
        assert!(matches!(error, BridgeError::View(_)), "{error}");
    }

    #[test]
    fn a_pick_finds_the_empty_voxel_on_top_of_the_ground() {
        let mut model = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        model
            .apply(decode_page(&result(&[([0, 0, 0], floor(4, 2))], true)).expect("keyframe"))
            .expect("applies");
        // World axes: x east, y up, z north. Straight down over sim (10, 20): the ground's
        // top voxel is z = 3, so the voxel a commander would stand in is z = 4.
        assert_eq!(
            model.pick([10.5, 40.0, 20.5], [0.0, -1.0, 0.0]),
            Some([10, 20, 4])
        );
        let slanted = model.pick([2.5, 30.0, 2.5], [0.3, -1.0, 0.2]);
        assert_eq!(slanted.map(|[_, _, up]| up), Some(4), "{slanted:?}");
        assert_eq!(
            model.pick([10.5, 40.0, 20.5], [0.0, 1.0, 0.0]),
            None,
            "looking up meets nothing"
        );
        assert_eq!(
            model.pick([10.5, 1.5, 20.5], [0.0, -1.0, 0.0]),
            None,
            "a ray that starts inside the ground picks nothing"
        );
        assert_eq!(
            model.pick([10.5, 40.0, 20.5], [0.0, 0.0, 0.0]),
            None,
            "no direction"
        );
    }

    /// An extent the sim's `i32` voxel coordinates cannot reach is refused when the model
    /// is built, not met later as a column search two billion voxels tall.
    #[test]
    fn an_extent_past_the_sims_coordinates_is_refused() {
        let error = ViewModel::new(params(), budget(), [384, 384, u32::MAX])
            .expect_err("a height past i32::MAX");
        assert!(matches!(error, BridgeError::View(_)), "{error}");
    }

    #[test]
    fn the_ground_at_a_column_is_the_empty_voxel_on_top_of_it() {
        let mut model = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        assert_eq!(model.ground_at(10, 20), None, "nothing held yet");
        model
            .apply(decode_page(&result(&[([0, 0, 0], floor(4, 2))], true)).expect("keyframe"))
            .expect("applies");
        assert_eq!(
            model.ground_at(10, 20),
            Some(4),
            "where the pick stands, too"
        );
        assert_eq!(model.ground_at(40, 20), None, "a column with no chunk held");
    }

    /// A run's ground is every column of the sim's walk with its ground, in order, and none
    /// when a column of it is not held; an end off the map is refused.
    #[test]
    fn a_runs_ground_is_every_column_of_the_sims_walk_or_none() {
        let mut model = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        model
            .apply(decode_page(&result(&[([0, 0, 0], floor(4, 2))], true)).expect("keyframe"))
            .expect("applies");
        let flat = model
            .ground_run([2, 5], [6, 5])
            .expect("on the map")
            .expect("all held");
        assert_eq!(
            flat,
            [[2, 5, 4], [3, 5, 4], [4, 5, 4], [5, 5, 4], [6, 5, 4]]
        );
        let slant = model
            .ground_run([0, 0], [3, 3])
            .expect("on the map")
            .expect("all held");
        let columns: Vec<[i32; 2]> = slant.iter().map(|[x, y, _]| [*x, *y]).collect();
        assert_eq!(
            columns,
            [[0, 0], [1, 0], [1, 1], [2, 1], [2, 2], [3, 2], [3, 3]],
            "one axis a step, as the sim walks"
        );
        assert_eq!(
            model.ground_run([30, 5], [34, 5]).expect("on the map"),
            None,
            "a column past the held chunk: no ribbon"
        );
        assert_eq!(
            model.ground_run([4, 4], [4, 4]).expect("a point"),
            Some(vec![[4, 4, 4]])
        );
        let off = model.ground_run([0, 0], [100_000, 0]);
        assert!(matches!(off, Err(BridgeError::View(_))), "{off:?}");
        let below = model.ground_run([-1, 0], [3, 0]);
        assert!(matches!(below, Err(BridgeError::View(_))), "{below:?}");
    }

    #[test]
    fn a_keyframe_builds_the_grid_and_queues_every_chunk() {
        let mut model = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        let first = decode_page(&result(&[([0, 0, 0], floor(4, 2))], false)).expect("page 1");
        let applied = model.apply(first).expect("applies");
        assert!(!applied.complete);
        assert_eq!(
            model.grid(),
            None,
            "nothing is built before the view completes"
        );
        let second = decode_page(&result(&[([32, 32, 0], floor(4, 2))], true)).expect("page 2");
        let applied = model.apply(second).expect("applies");
        assert!(applied.grid_changed);
        let grid = model.grid().expect("a grid");
        assert_eq!(
            (grid.chunks_x(), grid.chunks_y(), grid.chunks_z()),
            (2, 1, 2),
            "sim north is the mesher's z"
        );
        assert_eq!(model.pending(), 4, "every chunk of the grid is queued");
        assert_eq!(model.entities().len(), 1);
    }

    /// **A paged entity list is joined** (S3's `outcap`): the entities of every page of a
    /// listing are the list once it completes, in page order; the old list stands until then;
    /// and a listing that begins again drops what was joined of one that did not complete.
    #[test]
    fn a_listings_entities_are_joined_over_its_pages() {
        let page = |ids: &[&str], complete: bool| {
            let response = GetViewResponse {
                at_ms: 0,
                chunks: Vec::new(),
                entities: ids
                    .iter()
                    .map(|id| entity(id, view_entity::Kind::Unit, "seat.0"))
                    .collect(),
                next_cursor: "c".to_owned(),
                complete,
                ..GetViewResponse::default()
            };
            decode_page(&json::encode_json(&response).expect("encodes")).expect("a page")
        };
        let ids = |model: &ViewModel| -> Vec<String> {
            model.entities().iter().map(|one| one.id.clone()).collect()
        };
        let mut model = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        model
            .apply(decode_page(&result(&[([0, 0, 0], floor(4, 2))], true)).expect("keyframe"))
            .expect("applies");
        assert_eq!(ids(&model), vec!["u_1"]);

        model.begin_listing();
        model.apply(page(&["u_2", "u_3"], false)).expect("applies");
        assert_eq!(ids(&model), vec!["u_1"], "the old list stands while paging");
        model.apply(page(&["u_4"], true)).expect("applies");
        assert_eq!(ids(&model), vec!["u_2", "u_3", "u_4"], "joined, in order");

        // A listing abandoned after one page, then a keyframe: none of the first is kept.
        model.begin_listing();
        model.apply(page(&["u_9"], false)).expect("applies");
        model.begin_listing();
        model.apply(page(&["u_5"], true)).expect("applies");
        assert_eq!(ids(&model), vec!["u_5"]);
    }

    #[test]
    fn a_delta_that_changes_nothing_queues_nothing_and_one_that_does_queues_its_fan_out() {
        let mut model = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        let keyframe = [([0, 0, 0], floor(4, 2)), ([32, 0, 0], floor(4, 2))];
        model
            .apply(decode_page(&result(&keyframe, true)).expect("keyframe"))
            .expect("applies");
        while model.pending() > 0 {
            let _ = model.next_uploads([0, 0, 0]);
        }
        let same = decode_page(&result(&keyframe, true)).expect("the same view again");
        assert_eq!(model.apply(same).expect("applies").queued, 0);

        let edited = decode_page(&result(&[([32, 0, 0], floor(3, 2))], true)).expect("delta");
        let applied = model.apply(edited).expect("applies");
        assert!(!applied.grid_changed);
        assert!(
            applied.queued >= 1,
            "the edited chunk is queued: {applied:?}"
        );
    }

    /// A completing page of no chunks carrying exactly `entities`.
    fn with_entities(entities: Vec<ViewEntity>) -> Json {
        let response = GetViewResponse {
            at_ms: 0,
            chunks: Vec::new(),
            entities,
            next_cursor: "c".to_owned(),
            complete: true,
            ..GetViewResponse::default()
        };
        json::encode_json(&response).expect("encodes")
    }

    fn entity(id: &str, kind: view_entity::Kind, owner: &str) -> ViewEntity {
        ViewEntity {
            id: id.to_owned(),
            kind: kind.into(),
            subtype: String::new(),
            owner: owner.to_owned(),
            at: Some(Voxel { x: 1, y: 2, z: 3 }),
            hp: None,
            max_hp: None,
            heading: None,
            // The schema sends a look on every structure, wall and ruin.
            look: matches!(kind, view_entity::Kind::Structure | view_entity::Kind::Ruin).then(
                || view_entity::Look {
                    shape: view_entity::look::Shape::Block.into(),
                    x: 1,
                    y: 1,
                    z: 1,
                },
            ),
            // The schema sets a grade on every beacon.
            grade: if kind == view_entity::Kind::Beacon {
                view_entity::Grade::Unkeyed.into()
            } else {
                0
            },
            ..ViewEntity::default()
        }
    }

    /// S2's entities come through as the gateway sent them: HP with its maximum, a heading,
    /// and shells, wrecks and ruins as their own kinds, a ruin owned by nobody.
    #[test]
    fn hit_points_headings_and_s2_kinds_are_carried_as_sent() {
        let mut raider = entity("u_4", view_entity::Kind::Unit, "seat.1");
        raider.hp = Some(30);
        raider.max_hp = Some(120);
        raider.heading = Some(16_384);
        let page = decode_page(&with_entities(vec![
            raider,
            entity("s_1", view_entity::Kind::Shell, "seat.0"),
            entity("w_1", view_entity::Kind::Wreck, ""),
            entity("r_1", view_entity::Kind::Ruin, ""),
            entity("v_1", view_entity::Kind::Beacon, "seat.1"),
        ]))
        .expect("decodes");
        let kinds: Vec<&str> = page.entities.iter().map(|one| one.kind.name()).collect();
        assert_eq!(kinds, ["unit", "shell", "wreck", "ruin", "beacon"]);
        let first = page.entities.first().expect("the raider");
        assert_eq!(
            first.hp.map(|health| (health.hp, health.max_hp.get())),
            Some((30, 120))
        );
        assert_eq!(first.heading, Some(16_384));
        let ruin = page.entities.get(3).expect("the ruin");
        assert_eq!(
            (ruin.owner.as_str(), ruin.hp, ruin.heading),
            ("", None, None)
        );
        assert_eq!(
            page.entities.get(4).map(|beacon| beacon.id.as_str()),
            Some("v_1"),
            "a Push's temporary handle is carried as an opaque id"
        );
    }

    /// An entity the client would have to guess about refuses its page.
    #[test]
    fn an_entity_with_no_position_or_half_its_hit_points_is_refused() {
        let mut nowhere = entity("u_1", view_entity::Kind::Unit, "seat.0");
        nowhere.at = None;
        let mut no_maximum = entity("u_2", view_entity::Kind::Unit, "seat.0");
        no_maximum.hp = Some(5);
        let mut no_count = entity("u_3", view_entity::Kind::Unit, "seat.0");
        no_count.max_hp = Some(5);
        let mut zero = entity("u_4", view_entity::Kind::Unit, "seat.0");
        zero.hp = Some(0);
        zero.max_hp = Some(0);
        let mut spun = entity("u_5", view_entity::Kind::Unit, "seat.0");
        spun.heading = Some(65_536);
        let mut overfull = entity("u_6", view_entity::Kind::Unit, "seat.0");
        overfull.hp = Some(121);
        overfull.max_hp = Some(120);
        for refused in [nowhere, no_maximum, no_count, zero, spun, overfull] {
            let id = refused.id.clone();
            let error = decode_page(&with_entities(vec![refused])).expect_err(&id);
            assert!(matches!(error, BridgeError::View(_)), "{id}: {error}");
        }
    }

    /// A beacon's ring is the radius the view sent (S3's `probw`), drawn only where it was
    /// sent; a radius on anything but a beacon, or a radius of zero, refuses the page rather
    /// than drawing a ring nobody sent or a ring of nothing.
    #[test]
    fn a_beacons_ring_is_carried_as_sent_and_a_ring_anywhere_else_is_refused() {
        let mut own = entity("b_00", view_entity::Kind::Beacon, "seat.0");
        own.sphere_radius_voxels = Some(36);
        let theirs = entity("e_01", view_entity::Kind::Beacon, "seat.1");
        let page = decode_page(&with_entities(vec![own, theirs])).expect("decodes");
        let rings: Vec<Option<u32>> = page
            .entities
            .iter()
            .map(|one| one.ring.map(NonZeroU32::get))
            .collect();
        assert_eq!(
            rings,
            [Some(36), None],
            "another seat's beacon draws no ring"
        );

        let mut on_a_unit = entity("u_1", view_entity::Kind::Unit, "seat.0");
        on_a_unit.sphere_radius_voxels = Some(24);
        let mut on_a_structure = entity("s_1", view_entity::Kind::Structure, "seat.0");
        on_a_structure.sphere_radius_voxels = Some(24);
        let mut zero = entity("b_01", view_entity::Kind::Beacon, "seat.0");
        zero.sphere_radius_voxels = Some(0);
        for refused in [on_a_unit, on_a_structure, zero] {
            let id = refused.id.clone();
            let error = decode_page(&with_entities(vec![refused])).expect_err(&id);
            assert!(matches!(error, BridgeError::View(_)), "{id}: {error}");
        }
    }

    /// A Sentry's arc is the reach the view sent beside its facing (decisions-log item 256),
    /// carried as sent; a reach with no facing, or a reach of zero, refuses the page rather than
    /// drawing an arc nobody aimed or an arc of nothing.
    #[test]
    fn a_sentrys_arc_is_carried_as_sent_and_an_arc_with_no_facing_is_refused() {
        let mut aimed = entity("s_1", view_entity::Kind::Structure, "seat.0");
        aimed.heading = Some(16_384);
        aimed.arc_reach_voxels = Some(16);
        let plain = entity("s_2", view_entity::Kind::Structure, "seat.0");
        let page = decode_page(&with_entities(vec![aimed, plain])).expect("decodes");
        let arcs: Vec<Option<u32>> = page
            .entities
            .iter()
            .map(|one| one.arc.map(NonZeroU32::get))
            .collect();
        assert_eq!(arcs, [Some(16), None]);

        let mut unaimed = entity("s_3", view_entity::Kind::Structure, "seat.0");
        unaimed.arc_reach_voxels = Some(16);
        let mut zero = entity("s_4", view_entity::Kind::Structure, "seat.0");
        zero.heading = Some(0);
        zero.arc_reach_voxels = Some(0);
        for refused in [unaimed, zero] {
            let id = refused.id.clone();
            let error = decode_page(&with_entities(vec![refused])).expect_err(&id);
            assert!(matches!(error, BridgeError::View(_)), "{id}: {error}");
        }
    }

    /// A gun with no arc's danger area is the reach and blast the view sent (decisions-log items
    /// 299 and 307), carried as sent on a structure and a core, a blast of 0 among them; a reach
    /// of zero, a blast with no reach, a reach on a unit, a ruin or a wreck, and a reach beside an
    /// arc each refuse the page rather than drawing a danger area nobody sent.
    #[test]
    fn a_guns_danger_area_is_carried_as_sent_and_one_out_of_place_is_refused() {
        let mut mortar = entity("s_1", view_entity::Kind::Structure, "seat.0");
        mortar.reach_voxels = Some(40);
        mortar.blast_voxels = Some(3);
        let mut core = entity("b_00", view_entity::Kind::Beacon, "seat.0");
        core.reach_voxels = Some(24);
        core.grade = i32::from(view_entity::Grade::Unkeyed);
        let plain = entity("s_2", view_entity::Kind::Structure, "seat.0");
        let mut landing = entity("s_7", view_entity::Kind::Structure, "seat.0");
        landing.reach_voxels = Some(40);
        landing.blast_voxels = Some(0);
        let page =
            decode_page(&with_entities(vec![mortar, core, plain, landing])).expect("decodes");
        let dangers: Vec<Option<(u32, Option<u32>)>> = page
            .entities
            .iter()
            .map(|one| one.danger.map(|danger| (danger.reach.get(), danger.blast)))
            .collect();
        assert_eq!(
            dangers,
            [
                Some((40, Some(3))),
                Some((24, None)),
                None,
                Some((40, Some(0)))
            ]
        );

        let mut zero = entity("s_3", view_entity::Kind::Structure, "seat.0");
        zero.reach_voxels = Some(0);
        let mut blast_alone = entity("s_4", view_entity::Kind::Structure, "seat.0");
        blast_alone.blast_voxels = Some(3);
        let mut on_a_unit = entity("u_1", view_entity::Kind::Unit, "seat.0");
        on_a_unit.reach_voxels = Some(12);
        let mut on_a_ruin = entity("r_1", view_entity::Kind::Ruin, "");
        on_a_ruin.reach_voxels = Some(40);
        let mut on_a_wreck = entity("w_1", view_entity::Kind::Wreck, "");
        on_a_wreck.reach_voxels = Some(12);
        let mut beside_an_arc = entity("s_6", view_entity::Kind::Structure, "seat.0");
        beside_an_arc.heading = Some(0);
        beside_an_arc.arc_reach_voxels = Some(16);
        beside_an_arc.reach_voxels = Some(16);
        for refused in [
            zero,
            blast_alone,
            on_a_unit,
            on_a_ruin,
            on_a_wreck,
            beside_an_arc,
        ] {
            let id = refused.id.clone();
            let error = decode_page(&with_entities(vec![refused])).expect_err(&id);
            assert!(matches!(error, BridgeError::View(_)), "{id}: {error}");
        }
    }

    /// A Sensor Spire's pulse's reach is carried as sent (M7's `sense4-spire`), on one going up and
    /// one at its last report too; a reach on anything but a structure, beside a gun's, or of zero
    /// refuses the page.
    #[test]
    fn a_spires_pulse_reach_is_carried_as_sent_and_one_out_of_place_is_refused() {
        const BOTH: &str = "a pulse's reach and a gun's reach both";
        const NO_STRUCTURE: &str = "a pulse's reach and is no structure";
        use remembered_contact::AgeStep as Wire;
        use view_entity::Kind;
        let pulsing = |id: &str, kind, reach, set: fn(&mut ViewEntity)| {
            let mut one = entity(id, kind, "seat.0");
            one.pulse_reach_voxels = Some(reach);
            set(&mut one);
            one
        };
        let page = decode_page(&with_entities(vec![
            pulsing("s_1", Kind::Structure, 48, |_| ()),
            pulsing("s_2", Kind::Structure, 48, |one| one.building = Some(true)),
            pulsing("s_3", Kind::Structure, 48, |one| {
                reported(one, 5_000, Wire::Fresh);
            }),
            entity("s_4", Kind::Structure, "seat.0"),
        ]))
        .expect("decodes");
        let reaches: Vec<Option<u32>> = page
            .entities
            .iter()
            .map(|one| one.pulse_reach.map(NonZeroU32::get))
            .collect();
        assert_eq!(reaches, [Some(48), Some(48), Some(48), None]);

        refused_for(vec![
            (pulsing("s_5", Kind::Structure, 0, |_| ()), "reach zero"),
            (
                pulsing("s_6", Kind::Structure, 48, |one| {
                    one.heading = Some(0);
                    one.arc_reach_voxels = Some(16);
                }),
                BOTH,
            ),
            (
                pulsing("s_7", Kind::Structure, 48, |one| {
                    one.reach_voxels = Some(40);
                }),
                BOTH,
            ),
            (pulsing("u_1", Kind::Unit, 48, |_| ()), NO_STRUCTURE),
            (pulsing("b_01", Kind::Beacon, 48, |_| ()), NO_STRUCTURE),
            (
                pulsing("r_1", Kind::Ruin, 48, |one| one.owner.clear()),
                NO_STRUCTURE,
            ),
        ]);
    }

    /// A beacon's holdfast is carried as sent (S4's slice 2): the grade in force on every
    /// beacon, the hollow mark and the pip where they were sent. A grade anywhere but a beacon,
    /// a beacon with none, a pressed grade no higher than the grade in force, and a pip beside a
    /// pressed grade of Vouched refuse the page rather than drawing a mark nobody sent. A pip
    /// beside a grade in force of Vouched and no pressed grade is carried: a link may hold the
    /// grade above the record (S4's slice 3), which the view then does not tell.
    #[test]
    fn a_beacons_holdfast_is_carried_as_sent_and_one_anywhere_else_is_refused() {
        let mut entered = entity("b_00", view_entity::Kind::Beacon, "seat.0");
        entered.entered = Some(true);
        let mut vouched = entity("b_01", view_entity::Kind::Beacon, "seat.0");
        vouched.grade = view_entity::Grade::Vouched.into();
        let mut hollow = entity("b_02", view_entity::Kind::Beacon, "seat.0");
        hollow.pressed = view_entity::Grade::Vouched.into();
        let mut held_up = entity("b_07", view_entity::Kind::Beacon, "seat.0");
        held_up.grade = view_entity::Grade::Vouched.into();
        held_up.entered = Some(true);
        let theirs = entity("e_01", view_entity::Kind::Beacon, "seat.1");
        let unit = entity("u_1", view_entity::Kind::Unit, "seat.0");
        let page = decode_page(&with_entities(vec![
            entered, vouched, hollow, held_up, theirs, unit,
        ]))
        .expect("decodes");
        let marks: Vec<Option<Holdfast>> = page.entities.iter().map(|one| one.holdfast).collect();
        let mark = |grade, pressed, entered| {
            Some(Holdfast {
                grade,
                pressed,
                entered,
                underwritten: false,
            })
        };
        assert_eq!(
            marks,
            [
                mark(Grade::Unkeyed, None, Some(true)),
                mark(Grade::Vouched, None, None),
                mark(Grade::Unkeyed, Some(Grade::Vouched), None),
                mark(Grade::Vouched, None, Some(true)),
                mark(Grade::Unkeyed, None, None),
                None,
            ]
        );

        let mut on_a_unit = entity("u_2", view_entity::Kind::Unit, "seat.0");
        on_a_unit.grade = view_entity::Grade::Vouched.into();
        let mut pip_on_a_structure = entity("s_1", view_entity::Kind::Structure, "seat.0");
        pip_on_a_structure.entered = Some(true);
        let mut ungraded = entity("b_03", view_entity::Kind::Beacon, "seat.0");
        ungraded.grade = 0;
        let mut unnamed = entity("b_04", view_entity::Kind::Beacon, "seat.0");
        unnamed.grade = 9;
        let mut level = entity("b_05", view_entity::Kind::Beacon, "seat.0");
        level.pressed = view_entity::Grade::Unkeyed.into();
        let mut pip_when_vouched = entity("b_06", view_entity::Kind::Beacon, "seat.0");
        pip_when_vouched.pressed = view_entity::Grade::Vouched.into();
        pip_when_vouched.entered = Some(false);
        for refused in [
            on_a_unit,
            pip_on_a_structure,
            ungraded,
            unnamed,
            level,
            pip_when_vouched,
        ] {
            let id = refused.id.clone();
            let error = decode_page(&with_entities(vec![refused])).expect_err(&id);
            assert!(matches!(error, BridgeError::View(_)), "{id}: {error}");
        }
    }

    /// One bench's proof on the wire (M5's `study4`).
    fn bench(
        line: pharmakos_proto::gp::v1::build_target::Line,
        kept: u64,
        loose: u64,
    ) -> pharmakos_proto::gp::api::v1::LineProof {
        pharmakos_proto::gp::api::v1::LineProof {
            line: line.into(),
            kept,
            loose,
        }
    }

    /// A Stake's study as the view sends it in a Push, two benches on it.
    fn pushed_study() -> pharmakos_proto::gp::api::v1::StakeStudy {
        use pharmakos_proto::gp::api::v1::{StakeStudy, stake_study};
        use pharmakos_proto::gp::v1::build_target::Line;
        StakeStudy {
            run_ms: Some(192_000),
            online: true,
            witnessed: true,
            countersigned: Some(false),
            book: stake_study::Book::Due.into(),
            challenges_passed: Some(2),
            proof: vec![bench(Line::Judgement, 40, 5), bench(Line::Kin, u64::MAX, 0)],
        }
    }

    /// The gateway's own study pages, through their byte copy (M5's `study4b`): the wire's
    /// lower-case names, the proof as decimal text and `countersigned` spelled out as false all
    /// decode, a Lull's study carrying no Push facts and no run, and a Push's all three.
    #[test]
    fn the_gateway_s_study_pages_decode_as_sent() {
        let text = include_str!("../../../godot/fixtures/view_study.jsonl");
        let pages: Vec<Page> = text
            .lines()
            .map(|line| decode_page_text(line).expect("a get_view result"))
            .collect();
        let of = |page: &Page, id: &str| {
            page.entities
                .iter()
                .find(|one| one.id == id)
                .cloned()
                .expect("in the page")
        };
        let [lull, push] = pages.as_slice() else {
            panic!("two pages, not {}", pages.len());
        };
        assert_eq!(
            of(lull, "b_00").study,
            Some(Study {
                run_ms: None,
                standing: Standing::Online,
                push: None,
                proof: Vec::new(),
            })
        );
        assert_eq!(
            of(push, "b_00").study,
            Some(Study {
                run_ms: Some(250),
                standing: Standing::Online,
                push: Some(PushStudy {
                    countersigned: false,
                    book: Book::Due,
                    challenges_passed: 0,
                }),
                proof: vec![BenchProof {
                    line: StudyLine::Judgement,
                    kept: 0,
                    loose: 5,
                }],
            })
        );
        for page in [lull, push] {
            assert_eq!(of(page, "s_1").line, Some(StudyLine::Judgement));
            assert_eq!(of(page, "s_1").study, None);
        }
    }

    /// A Stake's study and a Proving House's line are carried as sent (M5's `study4`): the run,
    /// the standing as one state, the Push's three facts together, and each bench in the order
    /// sent, a figure past GDScript's integers among them.
    #[test]
    fn a_stakes_study_is_carried_as_sent() {
        use pharmakos_proto::gp::api::v1::StakeStudy;
        use pharmakos_proto::gp::v1::build_target;
        let pushed = pushed_study();
        let mut in_push = entity("b_00", view_entity::Kind::Beacon, "seat.0");
        in_push.study = Some(pushed.clone());
        let mut in_lull = entity("b_01", view_entity::Kind::Beacon, "seat.0");
        in_lull.study = Some(StakeStudy::default());
        let mut online = entity("b_02", view_entity::Kind::Beacon, "seat.0");
        online.study = Some(StakeStudy {
            online: true,
            ..StakeStudy::default()
        });
        let mut house = entity("s_1", view_entity::Kind::Structure, "seat.0");
        house.line = build_target::Line::Kin.into();
        let page =
            decode_page(&with_entities(vec![in_push, in_lull, online, house])).expect("decodes");
        let studies: Vec<Option<Study>> =
            page.entities.iter().map(|one| one.study.clone()).collect();
        assert_eq!(
            studies,
            [
                Some(Study {
                    run_ms: Some(192_000),
                    standing: Standing::Witnessed,
                    push: Some(PushStudy {
                        countersigned: false,
                        book: Book::Due,
                        challenges_passed: 2,
                    }),
                    proof: vec![
                        BenchProof {
                            line: StudyLine::Judgement,
                            kept: 40,
                            loose: 5,
                        },
                        BenchProof {
                            line: StudyLine::Kin,
                            kept: u64::MAX,
                            loose: 0,
                        },
                    ],
                }),
                Some(Study {
                    run_ms: None,
                    standing: Standing::Offline,
                    push: None,
                    proof: Vec::new(),
                }),
                Some(Study {
                    run_ms: None,
                    standing: Standing::Online,
                    push: None,
                    proof: Vec::new(),
                }),
                None,
            ]
        );
        let lines: Vec<Option<StudyLine>> = page.entities.iter().map(|one| one.line).collect();
        assert_eq!(lines, [None, None, None, Some(StudyLine::Kin)]);
    }

    /// A study or a line the view never sends refuses the page (M5's `study4`): a study anywhere
    /// but a beacon, a run of negative time, witnessed and not online, some of the Push's facts
    /// without the rest, a book or a bench's line this build has no name for, two benches on one
    /// line, and a line anywhere but a structure or one unnamed.
    #[test]
    fn a_study_the_view_never_sends_is_refused() {
        use pharmakos_proto::gp::api::v1::StakeStudy;
        use pharmakos_proto::gp::v1::build_target;
        let pushed = pushed_study();
        let beacon_with = |id: &str, change: &dyn Fn(&mut StakeStudy)| {
            let mut study = pushed.clone();
            change(&mut study);
            let mut one = entity(id, view_entity::Kind::Beacon, "seat.0");
            one.study = Some(study);
            one
        };
        let mut on_a_structure = entity("s_2", view_entity::Kind::Structure, "seat.0");
        on_a_structure.study = Some(StakeStudy::default());
        let mut line_on_a_beacon = entity("b_09", view_entity::Kind::Beacon, "seat.0");
        line_on_a_beacon.line = build_target::Line::Judgement.into();
        let mut unnamed_line = entity("s_3", view_entity::Kind::Structure, "seat.0");
        unnamed_line.line = 7;
        for refused in [
            on_a_structure,
            beacon_with("b_10", &|study| study.run_ms = Some(-1)),
            beacon_with("b_11", &|study| study.online = false),
            beacon_with("b_12", &|study| study.countersigned = None),
            beacon_with("b_13", &|study| study.challenges_passed = None),
            beacon_with("b_14", &|study| study.book = 0),
            beacon_with("b_15", &|study| study.book = 9),
            beacon_with("b_16", &|study| {
                study.countersigned = None;
                study.challenges_passed = None;
            }),
            beacon_with("b_17", &|study| {
                study.proof.push(bench(build_target::Line::Judgement, 1, 1));
            }),
            beacon_with("b_18", &|study| {
                study
                    .proof
                    .push(bench(build_target::Line::Unspecified, 1, 1));
            }),
            line_on_a_beacon,
            unnamed_line,
        ] {
            let id = refused.id.clone();
            let error = decode_page(&with_entities(vec![refused])).expect_err(&id);
            assert!(matches!(error, BridgeError::View(_)), "{id}: {error}");
        }
    }

    /// A guarantor and a ward are carried as sent (M4's surety): the guarantor told
    /// `underwritten`, the ward its guarantors by name. A surety on anything but a beacon,
    /// `underwritten` false, a guarantor told entered or told guarantors, and a ward that is not
    /// Vouched through its guarantors alone, names itself or names one twice refuse the page.
    #[test]
    fn a_surety_is_carried_as_sent_and_one_the_view_never_sends_is_refused() {
        let mut guarantor = entity("b_01", view_entity::Kind::Beacon, "seat.0");
        guarantor.grade = view_entity::Grade::Vouched.into();
        guarantor.underwritten = Some(true);
        let mut ward = entity("b_02", view_entity::Kind::Beacon, "seat.0");
        ward.grade = view_entity::Grade::Vouched.into();
        ward.entered = Some(true);
        ward.guarantors = vec!["b_01".to_owned(), "b_05".to_owned()];
        let page = decode_page(&with_entities(vec![guarantor, ward])).expect("decodes");
        let told: Vec<(bool, Vec<String>)> = page
            .entities
            .iter()
            .map(|one| {
                (
                    one.holdfast.is_some_and(|holdfast| holdfast.underwritten),
                    one.guarantors.clone(),
                )
            })
            .collect();
        assert_eq!(
            told,
            [
                (true, Vec::new()),
                (false, vec!["b_01".to_owned(), "b_05".to_owned()])
            ]
        );

        let beacon = |id: &str| {
            let mut one = entity(id, view_entity::Kind::Beacon, "seat.0");
            one.grade = view_entity::Grade::Vouched.into();
            one
        };
        let mut on_a_unit = entity("u_1", view_entity::Kind::Unit, "seat.0");
        on_a_unit.guarantors = vec!["b_01".to_owned()];
        let mut told_false = beacon("b_03");
        told_false.underwritten = Some(false);
        let mut entered_guarantor = beacon("b_04");
        entered_guarantor.underwritten = Some(true);
        entered_guarantor.entered = Some(true);
        let mut guarantor_ward = beacon("b_05");
        guarantor_ward.underwritten = Some(true);
        guarantor_ward.guarantors = vec!["b_01".to_owned()];
        let mut unkeyed_ward = beacon("b_06");
        unkeyed_ward.grade = view_entity::Grade::Unkeyed.into();
        unkeyed_ward.guarantors = vec!["b_01".to_owned()];
        let mut pressed_ward = beacon("b_07");
        pressed_ward.grade = view_entity::Grade::Vouched.into();
        pressed_ward.pressed = view_entity::Grade::Commissioned.into();
        pressed_ward.guarantors = vec!["b_01".to_owned()];
        let mut own_guarantor = beacon("b_08");
        own_guarantor.guarantors = vec!["b_08".to_owned()];
        let mut twice = beacon("b_09");
        twice.guarantors = vec!["b_01".to_owned(), "b_01".to_owned()];
        for (refused, why) in [
            (on_a_unit, "carries a holdfast and is no beacon"),
            (told_false, "underwritten false"),
            (entered_guarantor, "a guarantor and entered"),
            (guarantor_ward, "a guarantor and a ward"),
            (unkeyed_ward, "not Vouched through its guarantors alone"),
            (pressed_ward, "not Vouched through its guarantors alone"),
            (own_guarantor, "its own guarantor"),
            (twice, "names a guarantor twice"),
        ] {
            let id = refused.id.clone();
            let error = decode_page(&with_entities(vec![refused])).expect_err(&id);
            assert!(
                matches!(&error, BridgeError::View(said) if said.contains(why)),
                "{id}: {error}"
            );
        }
    }

    /// `page` with a footer that names `phase`.
    fn in_phase(mut page: Json, phase: &str) -> Json {
        let footer = json::read(&format!(r#"{{"phase":"{phase}","round":2}}"#)).expect("json");
        if let Json::Object(entries) = &mut page {
            entries.push((STATUS_KEY.to_owned(), footer));
        }
        page
    }

    /// A Push's page of `entities` whose view has the test switch, `on` or off.
    fn with_switch(entities: Vec<ViewEntity>, on: bool) -> Json {
        let response = GetViewResponse {
            entities,
            complete: true,
            unreported_view_available: true,
            unreported_view_on: on,
            ..GetViewResponse::default()
        };
        in_phase(json::encode_json(&response).expect("encodes"), "push")
    }

    /// `one` at a last report `age` old, drawn by `step`.
    fn reported(one: &mut ViewEntity, age: i32, step: remembered_contact::AgeStep) {
        one.last_report_age_ms = Some(age);
        one.age_step = step.into();
    }

    /// The seat's news of a thing is carried as sent (M7's `sense4-own`): a last report's age
    /// and its step, a thing untold, and a unit still out; and nothing on a thing drawn as it
    /// stands.
    #[test]
    fn the_seats_news_is_carried_as_sent() {
        use remembered_contact::AgeStep as Wire;
        use view_entity::Kind;
        let ms = |ms: u32| NonZeroU32::new(ms).expect("above zero");
        let mut sentry = told("s_1", Kind::Structure, |one| one.heading = Some(16_384));
        reported(&mut sentry, 60_000, Wire::AMinute);
        let mut stake = told("b_03", Kind::Beacon, |one| one.reach_voxels = Some(40));
        reported(&mut stake, 180_000, Wire::ThreeMinutes);
        let entities = [
            told("u_1", Kind::Unit, |one| reported(one, 1, Wire::Fresh)),
            sentry,
            stake,
            told("u_2", Kind::Unit, |one| {
                reported(one, i32::MAX, Wire::Older);
            }),
            told("u_3", Kind::Unit, |one| one.out_ms = Some(41_000)),
            told("u_4", Kind::Unit, |_| ()),
        ];
        let page = decode_page(&with_entities(entities.to_vec())).expect("decodes");
        let news: Vec<News> = page.entities.iter().map(|one| one.news).collect();
        let at = |age, step| {
            News::LastReport(LastReport {
                age_ms: ms(age),
                step,
            })
        };
        assert_eq!(
            news,
            [
                at(1, AgeStep::Fresh),
                at(60_000, AgeStep::AMinute),
                at(180_000, AgeStep::ThreeMinutes),
                at(2_147_483_647, AgeStep::Older),
                News::StillOut(ms(41_000)),
                News::Told,
            ]
        );
        for kind in [
            Kind::Unit,
            Kind::Structure,
            Kind::Beacon,
            Kind::Shell,
            Kind::Wreck,
            Kind::Ruin,
        ] {
            let untold = told("x_1", kind, |one| one.unreported = Some(true));
            let page = decode_page(&with_switch(vec![untold], true)).expect("decodes");
            assert_eq!(
                page.entities.first().map(|one| one.news),
                Some(News::Unreported),
                "{kind:?}"
            );
        }
    }

    /// The test switch is carried as the view says it stands, and one on where there is none, or
    /// a thing untold outside a Push or in a view whose switch is not on, refuses the page. A
    /// recap keeps the switch on and draws last reports, as the gateway sends it.
    #[test]
    fn the_test_switch_is_the_views_word() {
        let stands = |page: &Json| decode_page(page).expect("decodes").test_switch;
        assert_eq!(stands(&with_entities(Vec::new())), TestSwitch::None);
        assert_eq!(stands(&with_switch(Vec::new(), false)), TestSwitch::Off);
        assert_eq!(stands(&with_switch(Vec::new(), true)), TestSwitch::On);
        let mut away = told("u_1", view_entity::Kind::Unit, |_| ());
        reported(&mut away, 5_000, remembered_contact::AgeStep::Fresh);
        let mut recap = json::encode_json(&GetViewResponse {
            entities: vec![away],
            complete: true,
            unreported_view_available: true,
            unreported_view_on: true,
            ..GetViewResponse::default()
        })
        .expect("encodes");
        recap = in_phase(recap, "recap");
        let page = decode_page(&recap).expect("a recap's page");
        assert_eq!(
            (page.test_switch, page.phase),
            (TestSwitch::On, Phase::Recap)
        );
        let phase = |page: &Json| decode_page(page).expect("decodes").phase;
        assert_eq!(
            phase(&in_phase(with_entities(Vec::new()), "lull")),
            Phase::Lull
        );
        assert_eq!(
            phase(&with_entities(Vec::new())),
            Phase::Unknown,
            "no footer"
        );
        let error = decode_page(&in_phase(split_footer(&recap).0, "push"))
            .expect_err("a Push with the switch on draws a thing as it stands");
        assert!(matches!(error, BridgeError::View(_)), "{error}");
        assert_eq!(phase(&with_switch(Vec::new(), true)), Phase::Push);
        let on_alone = GetViewResponse {
            unreported_view_on: true,
            ..GetViewResponse::default()
        };
        let untold = || {
            vec![told("u_1", view_entity::Kind::Unit, |one| {
                one.unreported = Some(true);
            })]
        };
        for page in [
            json::encode_json(&on_alone).expect("encodes"),
            with_entities(untold()),
            with_switch(untold(), false),
            in_phase(split_footer(&with_switch(untold(), true)).0, "recap"),
        ] {
            let error = decode_page(&page).expect_err("no gateway sends it");
            assert!(matches!(error, BridgeError::View(_)), "{error}");
        }
    }

    /// Holds each entity to refusing its page, in a view whose test switch is on, with the words
    /// beside it.
    fn refused_for(refused: Vec<(ViewEntity, &str)>) {
        for (one, why) in refused {
            let said = format!("{one:?}");
            let error = decode_page(&with_switch(vec![one], true)).expect_err(&said);
            assert!(
                matches!(&error, BridgeError::View(words) if words.contains(why)),
                "{said}: {error}"
            );
        }
    }

    /// Each last report the gateway never sends refuses the page, with its own reason.
    #[test]
    fn a_last_report_the_view_never_sends_is_refused() {
        use remembered_contact::AgeStep as Wire;
        use view_entity::Kind;
        const NOW: &str = "says how it is now";
        const KIND: &str = "is no unit, structure or Stake";
        let fresh = |kind, write: fn(&mut ViewEntity)| {
            let mut one = told("x_1", kind, |one| reported(one, 5_000, Wire::Fresh));
            write(&mut one);
            one
        };
        refused_for(vec![
            (
                fresh(Kind::Unit, |one| one.last_report_age_ms = Some(0)),
                "no age",
            ),
            (
                fresh(Kind::Unit, |one| one.last_report_age_ms = Some(-1)),
                "no age",
            ),
            (
                fresh(Kind::Unit, |one| one.last_report_age_ms = None),
                "step and no age",
            ),
            (fresh(Kind::Unit, |one| one.age_step = 0), "no step"),
            (fresh(Kind::Unit, |one| one.age_step = 99), "no step"),
            (fresh(Kind::Shell, |_| ()), KIND),
            (fresh(Kind::Wreck, |_| ()), KIND),
            (fresh(Kind::Ruin, |_| ()), KIND),
            (
                fresh(Kind::Unit, |one| one.subtype = "commander".to_owned()),
                KIND,
            ),
            (
                fresh(Kind::Unit, |one| {
                    one.hp = Some(1);
                    one.max_hp = Some(2);
                }),
                NOW,
            ),
            (fresh(Kind::Unit, |one| one.heading = Some(0)), NOW),
            (fresh(Kind::Unit, |one| one.fired = Some(true)), NOW),
            (
                fresh(Kind::Beacon, |one| one.sphere_radius_voxels = Some(32)),
                NOW,
            ),
            (fresh(Kind::Beacon, |one| one.in_doubt = Some(true)), NOW),
            (fresh(Kind::Beacon, |one| one.entered = Some(false)), NOW),
            (
                fresh(Kind::Beacon, |one| one.underwritten = Some(true)),
                NOW,
            ),
            (
                fresh(Kind::Beacon, |one| {
                    one.pressed = view_entity::Grade::Vouched.into();
                }),
                NOW,
            ),
            (
                fresh(Kind::Beacon, |one| {
                    one.grade = view_entity::Grade::Vouched.into();
                    one.guarantors = vec!["b_01".to_owned()];
                }),
                NOW,
            ),
            (
                fresh(Kind::Beacon, |one| {
                    one.study = Some(pharmakos_proto::gp::api::v1::StakeStudy::default());
                }),
                NOW,
            ),
            (fresh(Kind::Structure, |one| one.building = Some(true)), NOW),
            (
                fresh(Kind::Structure, |one| {
                    one.reach_voxels = Some(40);
                    one.stripped = Some(true);
                }),
                NOW,
            ),
            (
                fresh(Kind::Structure, |one| {
                    one.subtype = "proving_house".to_owned();
                    one.line = build_target::Line::Kin.into();
                }),
                NOW,
            ),
            (
                fresh(Kind::Unit, |one| one.marked_by = vec!["b_01".to_owned()]),
                NOW,
            ),
            (
                fresh(Kind::Beacon, |one| {
                    one.marked_by = vec!["b_01".to_owned()];
                    one.unconfirmed = Some(true);
                }),
                NOW,
            ),
            (fresh(Kind::Unit, |one| one.owner.clear()), "nobody's"),
        ]);
    }

    /// Two words of a seat's news at once, `unreported` false, and time out on what never reports
    /// or of no length each refuse the page, with their own reason.
    #[test]
    fn news_the_view_never_sends_is_refused() {
        use remembered_contact::AgeStep as Wire;
        use view_entity::Kind;
        const TWO: &str = "two words";
        refused_for(vec![
            (
                told("x_1", Kind::Unit, |one| {
                    reported(one, 5_000, Wire::Fresh);
                    one.unreported = Some(true);
                }),
                TWO,
            ),
            (
                told("x_1", Kind::Unit, |one| {
                    reported(one, 5_000, Wire::Fresh);
                    one.out_ms = Some(1);
                }),
                TWO,
            ),
            (
                told("x_1", Kind::Unit, |one| {
                    one.out_ms = Some(1);
                    one.unreported = Some(true);
                }),
                TWO,
            ),
            (
                told("x_1", Kind::Unit, |one| one.unreported = Some(false)),
                "unreported false",
            ),
            (
                told("x_1", Kind::Unit, |one| one.out_ms = Some(0)),
                "for no time",
            ),
            (
                told("x_1", Kind::Unit, |one| one.out_ms = Some(-1)),
                "for no time",
            ),
            (
                told("x_1", Kind::Structure, |one| one.out_ms = Some(1)),
                "no unit that reports",
            ),
            (
                told("x_1", Kind::Unit, |one| {
                    one.out_ms = Some(1);
                    one.subtype = "commander".to_owned();
                }),
                "no unit that reports",
            ),
            (
                told("x_1", Kind::Unit, |one| {
                    one.out_ms = Some(1);
                    one.owner.clear();
                }),
                "nobody's",
            ),
        ]);
    }

    /// Cases the view's damage property plays.
    const DAMAGE_CASES: u64 = 3_000;

    /// xorshift64*, std-only and seeded per case (`steward_draft.rs`'s).
    struct Rng(u64);

    impl Rng {
        const fn new(case: u64) -> Self {
            Self(case.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03)
        }

        const fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            self.0 = x;
            x.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        fn below(&mut self, bound: usize) -> usize {
            let bound = u64::try_from(bound.max(1)).expect("a small bound");
            usize::try_from(self.next() % bound).expect("below a usize bound")
        }
    }

    fn pick<'a>(items: &[&'a str], rng: &mut Rng) -> &'a str {
        items
            .get(rng.below(items.len()))
            .copied()
            .expect("a pick from a list that is not empty")
    }

    fn nodes(value: &Json) -> usize {
        1 + match value {
            Json::Array(items) => items.iter().map(nodes).sum(),
            Json::Object(entries) => entries.iter().map(|(_, entry)| nodes(entry)).sum(),
            _ => 0,
        }
    }

    /// `value` with its `at`th node (pre-order) damaged one way `rng` picks.
    fn damage(value: &Json, at: &mut usize, rng: &mut Rng) -> Json {
        if *at == 0 {
            *at = usize::MAX;
            return damaged_node(value, rng);
        }
        *at = at.saturating_sub(1);
        match value {
            Json::Array(items) => {
                Json::Array(items.iter().map(|item| damage(item, at, rng)).collect())
            }
            Json::Object(entries) => Json::Object(
                entries
                    .iter()
                    .map(|(key, entry)| (key.clone(), damage(entry, at, rng)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// One node, damaged: replaced by a value of another type, emptied, cut or grown, a member
    /// dropped, renamed or added, a string made long, odd or another beacon's name.
    fn damaged_node(value: &Json, rng: &mut Rng) -> Json {
        const STRINGS: [&str; 7] = ["", "\u{0}", "\u{202e}x", "\"", "b_01", "b_02", "VOUCHED"];
        const NUMBERS: [&str; 5] = ["0", "-1", "4", "1e400", "18446744073709551616"];
        match (value, rng.below(7)) {
            (_, 0) => Json::Null,
            (_, 1) => Json::Number(pick(&NUMBERS, rng).to_owned()),
            (_, 2) => Json::String(pick(&STRINGS, rng).to_owned()),
            (_, 3) => Json::Bool(rng.below(2) == 0),
            (Json::Array(items), 4) => {
                let mut items = items.clone();
                if items.is_empty() || rng.below(2) == 0 {
                    items.extend(items.clone());
                    items.push(Json::String("b_01".to_owned()));
                } else {
                    items.truncate(rng.below(items.len()));
                }
                Json::Array(items)
            }
            (Json::Object(entries), 5) => {
                let mut entries = entries.clone();
                match rng.below(4) {
                    0 if !entries.is_empty() => {
                        let at = rng.below(entries.len());
                        entries.remove(at);
                    }
                    1 if !entries.is_empty() => {
                        let at = rng.below(entries.len());
                        if let Some(entry) = entries.get_mut(at) {
                            entry.0.push('_');
                        }
                    }
                    2 => entries.push(("underwritten".to_owned(), Json::Bool(true))),
                    _ => entries.push((
                        "guarantors".to_owned(),
                        Json::Array(vec![Json::String("b_02".to_owned())]),
                    )),
                }
                Json::Object(entries)
            }
            (Json::String(_), _) => Json::String("x".repeat(70_000)),
            (_, _) => Json::Array(vec![value.clone()]),
        }
    }

    /// A remembered contact of `kind` as the gateway sends one, seen 41 s ago.
    fn seen(id: &str, kind: view_entity::Kind) -> RememberedContact {
        let (subtype, title, look) = match kind {
            view_entity::Kind::Unit => ("raider", "Raider", None),
            view_entity::Kind::Structure => (
                "mortar",
                "Mortar",
                Some(view_entity::Look {
                    shape: view_entity::look::Shape::Tower.into(),
                    x: 2,
                    y: 3,
                    z: 4,
                }),
            ),
            _ => ("", "Beacon", None),
        };
        RememberedContact {
            id: id.to_owned(),
            kind: kind.into(),
            subtype: subtype.to_owned(),
            owner: "seat.1".to_owned(),
            at: Some(Voxel { x: 4, y: 5, z: 6 }),
            title: title.to_owned(),
            look,
            seen_age_ms: 41_000,
            told_age_ms: None,
            age_step: remembered_contact::AgeStep::Fresh.into(),
            unconfirmed: false,
            marked_by: Vec::new(),
        }
    }

    /// A page of `entities` and `remembered`, the last of its listing where `complete`.
    fn with_remembered(
        entities: Vec<ViewEntity>,
        remembered: Vec<RememberedContact>,
        complete: bool,
    ) -> Json {
        let response = GetViewResponse {
            entities,
            remembered,
            next_cursor: "c".to_owned(),
            complete,
            ..GetViewResponse::default()
        };
        json::encode_json(&response).expect("encodes")
    }

    /// A page of what the seat remembers alone: a contact of each kind, one of them unconfirmed and
    /// marked, with both its ages.
    fn all_remembered() -> Json {
        let mut doubted = seen("u_9", view_entity::Kind::Unit);
        doubted.told_age_ms = Some(30_000);
        doubted.unconfirmed = true;
        doubted.marked_by = vec!["b_01".to_owned()];
        let rows = vec![
            doubted,
            seen("e_02", view_entity::Kind::Beacon),
            seen("s_3", view_entity::Kind::Structure),
        ];
        with_remembered(Vec::new(), rows, true)
    }

    /// A remembered contact is carried as sent, spelt as the gateway spells it: its kind and
    /// look, both ages, its step whatever its ages say, its doubt and its marks.
    #[test]
    fn a_remembered_contact_is_carried_as_sent() {
        let text = r#"{"next_cursor":"c","complete":true,"remembered":[
            {"id":"u_7","kind":"unit","subtype":"raider","owner":"seat.1","at":{"x":4,"y":5,"z":6},
             "title":"Raider","seen_age_ms":240000,"told_age_ms":60000,"age_step":"a_minute",
             "unconfirmed":true,"marked_by":["b_01"]},
            {"id":"u_8","kind":"unit","owner":"seat.1","at":{"x":4,"y":5,"z":6},"title":"Unit",
             "age_step":"older"},
            {"id":"e_02","kind":"beacon","owner":"seat.2","at":{"x":1,"y":2,"z":3},
             "title":"Beacon","seen_age_ms":5,"age_step":"fresh"},
            {"id":"s_3","kind":"structure","subtype":"mortar","owner":"seat.1",
             "at":{"x":7,"y":8,"z":9},"title":"Mortar","look":{"shape":"tower","x":2,"y":3,"z":4},
             "seen_age_ms":200000,"age_step":"three_minutes"}]}"#;
        let page = decode_page(&json::read(text).expect("json")).expect("a page");
        let age = |seen_ms, told_ms, step, unconfirmed| LookAge {
            seen_ms,
            told_ms,
            step,
            unconfirmed,
        };
        let edge = |value| NonZeroU32::new(value).expect("an edge");
        let row = |id: &str, kind, owner: &str, at, title: &str, look| Remembered {
            id: id.to_owned(),
            kind,
            owner: owner.to_owned(),
            at,
            title: title.to_owned(),
            look,
            marked_by: Vec::new(),
        };
        let mut raider = row(
            "u_7",
            RememberedKind::Unit("raider".to_owned()),
            "seat.1",
            [4, 5, 6],
            "Raider",
            age(240_000, Some(60_000), AgeStep::AMinute, true),
        );
        raider.marked_by = vec!["b_01".to_owned()];
        let mortar = Look {
            shape: LookShape::Tower,
            size: [edge(2), edge(3), edge(4)],
        };
        assert_eq!(
            page.remembered,
            vec![
                raider,
                row(
                    "u_8",
                    RememberedKind::Unit(String::new()),
                    "seat.1",
                    [4, 5, 6],
                    "Unit",
                    age(0, None, AgeStep::Older, false),
                ),
                row(
                    "e_02",
                    RememberedKind::Stake,
                    "seat.2",
                    [1, 2, 3],
                    "Beacon",
                    age(5, None, AgeStep::Fresh, false),
                ),
                row(
                    "s_3",
                    RememberedKind::Structure("mortar".to_owned(), mortar),
                    "seat.1",
                    [7, 8, 9],
                    "Mortar",
                    age(200_000, None, AgeStep::ThreeMinutes, false),
                ),
            ]
        );
    }

    /// A remembered contact of a shape the gateway never sends refuses its page.
    #[test]
    fn a_remembered_contact_the_view_never_sends_is_refused() {
        type Damage = (view_entity::Kind, fn(&mut RememberedContact));
        let damages: [Damage; 16] = [
            (view_entity::Kind::Unit, |one| one.id.clear()),
            (view_entity::Kind::Unit, |one| one.owner.clear()),
            (view_entity::Kind::Unit, |one| one.title.clear()),
            (view_entity::Kind::Unit, |one| one.at = None),
            (view_entity::Kind::Unit, |one| one.kind = 0),
            (view_entity::Kind::Unit, |one| {
                one.kind = view_entity::Kind::Wreck.into();
            }),
            (view_entity::Kind::Unit, |one| one.seen_age_ms = -1),
            (view_entity::Kind::Unit, |one| one.told_age_ms = Some(-1)),
            (view_entity::Kind::Unit, |one| one.age_step = 0),
            (view_entity::Kind::Unit, |one| {
                one.look = seen("s_1", view_entity::Kind::Structure).look;
            }),
            (view_entity::Kind::Beacon, |one| {
                one.look = seen("s_1", view_entity::Kind::Structure).look;
            }),
            (view_entity::Kind::Beacon, |one| {
                one.subtype = "raider".to_owned();
            }),
            (view_entity::Kind::Structure, |one| one.look = None),
            (view_entity::Kind::Structure, |one| one.subtype.clear()),
            (view_entity::Kind::Structure, |one| {
                one.look = Some(view_entity::Look::default());
            }),
            (view_entity::Kind::Structure, |one| {
                if let Some(look) = one.look.as_mut() {
                    look.z = 0;
                }
            }),
        ];
        for (case, (kind, damage)) in damages.into_iter().enumerate() {
            let mut one = seen("c_1", kind);
            decode_page(&with_remembered(Vec::new(), vec![one.clone()], true))
                .expect("the row undamaged");
            damage(&mut one);
            let refused = decode_page(&with_remembered(Vec::new(), vec![one], true));
            assert!(
                matches!(&refused, Err(BridgeError::View(why)) if why.starts_with("the remembered contact")),
                "case {case}: {refused:?}"
            );
        }
        // A step this build has no name for is the schema's refusal.
        let text = r#"{"next_cursor":"c","complete":true,"remembered":[{"id":"u_7","kind":"unit",
            "owner":"seat.1","at":{"x":4,"y":5,"z":6},"title":"Unit","age_step":"ancient"}]}"#;
        assert!(matches!(
            decode_page(&json::read(text).expect("json")),
            Err(BridgeError::Schema { .. })
        ));
    }

    /// A page of one chunk that completes a view and says which cells are seen: `cells`, in rows of
    /// `width`.
    fn with_cells(width: u32, cells: Vec<u8>) -> Json {
        let response = GetViewResponse {
            chunks: vec![ViewChunk {
                origin: Some(Voxel { x: 0, y: 0, z: 0 }),
                voxels_rle: chunk_rle::encode(&floor(1, 1)),
            }],
            next_cursor: "c".to_owned(),
            complete: true,
            seen_cells: Some(pharmakos_proto::gp::api::v1::SeenCells { width, cells }),
            ..GetViewResponse::default()
        };
        json::encode_json(&response).expect("encodes")
    }

    /// The gateway's own keyframe says its map's cells, as sent, on its completing page; a page
    /// that says none carries none.
    #[test]
    fn the_seen_cells_are_carried_as_sent() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../godot/fixtures/view_keyframe.jsonl");
        let text = std::fs::read_to_string(&path).expect("the keyframe fixture reads");
        let line = text.lines().next_back().expect("a completing page");
        let page = decode_page_text(line).expect("the gateway's page decodes");
        let cells = page.seen_cells.clone().expect("the cells");
        assert_eq!((cells.width(), cells.seen().len()), (24, 576));
        let seen: Vec<usize> = cells
            .seen()
            .iter()
            .enumerate()
            .filter_map(|(index, seen)| seen.then_some(index))
            .collect();
        assert_eq!(seen, [21, 22, 45, 46, 47, 69, 70], "round the core");
        let mut model = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        assert_eq!(model.apply(page).expect("applies").seen_cells, Some(cells));

        let none = decode_page(&with_remembered(Vec::new(), Vec::new(), true)).expect("a page");
        assert_eq!(none.seen_cells, None);
    }

    /// Cells that are not the map's are refused with nothing of their page stored: too few, too
    /// many, and as many in rows of another width.
    #[test]
    fn a_seen_cell_list_of_another_size_is_refused() {
        let mut model = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        for (width, count) in [(24, 552), (24, 600), (12, 576), (48, 576), (1, 1)] {
            let page = decode_page(&with_cells(width, vec![1; count])).expect("whole rows decode");
            assert!(
                matches!(model.apply(page), Err(BridgeError::View(_))),
                "{count} cells in rows of {width}"
            );
        }
        let page = decode_page(&with_cells(24, vec![1; 576])).expect("decodes");
        model.apply(page).expect("the map's cells apply");
        // A map whose side is no whole number of cells has one more, part of it past the edge.
        let mut odd = ViewModel::new(params(), budget(), [33, 32, 64]).expect("an extent");
        let page = decode_page(&with_cells(3, vec![0; 6])).expect("decodes");
        odd.apply(page).expect("rounded up");
    }

    /// Cells of a shape the gateway never sends refuse their page: no width, none at all, rows cut
    /// short, a byte that is neither 0 nor 1, and any on a page that does not complete its view.
    #[test]
    fn seen_cells_the_view_never_sends_are_refused() {
        for (width, cells) in [
            (0, vec![1; 4]),
            (2, Vec::new()),
            (3, vec![1; 4]),
            (u32::MAX, vec![1; 4]),
            (2, vec![1, 0, 2, 0]),
            (2, vec![1, 0, 255, 0]),
        ] {
            assert!(
                matches!(
                    decode_page(&with_cells(width, cells.clone())),
                    Err(BridgeError::View(_))
                ),
                "{cells:?} in rows of {width}"
            );
        }
        let mut early = with_cells(2, vec![1; 4]);
        if let Json::Object(entries) = &mut early {
            entries.retain(|(key, _)| key != "complete");
        }
        assert!(matches!(decode_page(&early), Err(BridgeError::View(_))));
    }

    /// The cells seen under damage, as the contacts are below: only the typed error escapes, and
    /// cells that are applied are the map's.
    #[test]
    fn only_the_typed_error_escapes_the_seen_cells() {
        let whole = with_cells(24, [0, 1].repeat(288));
        let mut read = 0_u64;
        let mut refused = 0_u64;
        for case in 0..DAMAGE_CASES {
            let mut rng = Rng::new(case);
            let mut at = rng.below(nodes(&whole));
            let damaged = damage(&whole, &mut at, &mut rng);
            let mut model = ViewModel::new(params(), budget(), EXTENT).expect("an extent");
            match decode_page(&damaged).and_then(|page| model.apply(page)) {
                Ok(applied) => {
                    read += u64::from(applied.seen_cells.is_some());
                    if let Some(cells) = applied.seen_cells {
                        assert_eq!(
                            (cells.width(), cells.seen().len()),
                            (24, 576),
                            "case {case}"
                        );
                    }
                }
                Err(BridgeError::View(_) | BridgeError::Schema { .. }) => refused += 1,
                Err(other) => panic!("case {case}: an error of another kind: {other:?}"),
            }
        }
        assert!(read > 0 && refused > 0, "read {read}, refused {refused}");
    }

    /// The pages of `godot/fixtures/view_heard.jsonl`, the gateway's own, each with nothing in it
    /// but what was heard.
    fn all_heard() -> Vec<Json> {
        include_str!("../../../godot/fixtures/view_heard.jsonl")
            .lines()
            .map(|line| {
                let Json::Object(mut entries) = json::read(line).expect("the gateway's page")
                else {
                    panic!("a page is an object");
                };
                entries.retain(|(key, _)| {
                    !["entities", "remembered", "seen_cells"].contains(&key.as_str())
                });
                Json::Object(entries)
            })
            .collect()
    }

    /// `page` with its rows of what was heard cut to those `kept` takes, completing or not.
    fn with_rows(page: &Json, kept: std::ops::Range<usize>, complete: bool) -> Json {
        let Json::Object(mut entries) = page.clone() else {
            panic!("a page is an object");
        };
        for (key, value) in &mut entries {
            match (key.as_str(), value) {
                ("heard", Json::Array(rows)) => {
                    *rows = rows.get(kept.clone()).expect("so many rows").to_vec();
                }
                ("complete", value) => *value = Json::Bool(complete),
                _ => {}
            }
        }
        Json::Object(entries)
    }

    /// What was heard is joined over a listing's pages and replaced whole, as the remembered
    /// contacts are, and a listing that tells one patch twice is refused with nothing stored.
    #[test]
    fn what_was_heard_is_joined_over_the_pages() {
        let page = all_heard().pop().expect("the last page, a Push's");
        let whole = decode_page(&page).expect("it decodes").heard;
        assert_eq!(whole.len(), 5);
        let mut model = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        model
            .apply(decode_page(&result(&[([0, 0, 0], floor(4, 2))], true)).expect("keyframe"))
            .expect("applies");
        let part = |rows, complete| decode_page(&with_rows(&page, rows, complete)).expect("a page");
        model.begin_listing();
        model.apply(part(0..2, false)).expect("applies");
        assert!(model.heard().is_empty(), "the old list stands while paging");
        model.apply(part(2..5, true)).expect("applies");
        assert_eq!(model.heard(), whole, "joined, in order");

        model.begin_listing();
        model.apply(part(0..2, false)).expect("applies");
        let mut twice = part(1..5, true);
        twice.chunks = decode_page(&result(&[([32, 0, 0], floor(4, 2))], true))
            .expect("a chunk")
            .chunks;
        assert_eq!(
            model.apply(twice).expect_err("one told twice"),
            BridgeError::Heard(heard::HeardError::Twice)
        );
        assert_eq!(model.heard(), whole, "the old list stands");
        assert_eq!(model.held(), 1, "and the page's chunk was not taken");
        model.begin_listing();
        model.apply(part(0..0, true)).expect("applies");
        assert!(model.heard().is_empty(), "a list is the whole of it");
    }

    /// A Push that ends between the pages of a held listing: its later page is of that Push, whatever
    /// phase it was served in, and the next listing goes by its own.
    #[test]
    fn a_listing_is_of_the_phase_it_began_in() {
        let page = all_heard().pop().expect("the last page, a Push's");
        let served = |rows, complete, phase: &str| {
            let mut page = with_rows(&page, rows, complete);
            let Json::Object(entries) = &mut page else {
                panic!("a page is an object");
            };
            for (key, value) in entries {
                if let ("_status", Json::Object(footer)) = (key.as_str(), value) {
                    footer.retain(|(key, _)| key != "phase");
                    footer.push(("phase".to_owned(), Json::String(phase.to_owned())));
                }
            }
            page
        };
        let mut model = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        model
            .apply(decode_page(&result(&[([0, 0, 0], floor(4, 2))], true)).expect("keyframe"))
            .expect("applies");
        let first = model.decode(&served(0..1, false, "push")).expect("a page");
        model.apply(first).expect("applies");
        let second = served(1..5, true, "recap");
        assert_eq!(
            decode_page(&second).expect_err("by itself it is of a recap"),
            BridgeError::Heard(heard::HeardError::NowOutsideAPush)
        );
        let second = model.decode(&second).expect("the held listing's");
        let applied = model.apply(second).expect("applies");
        assert!(applied.complete && applied.phase == Phase::Push);
        assert_eq!(model.heard().len(), 5);
        assert_eq!(
            model
                .decode(&served(0..5, true, "recap"))
                .expect_err("another listing"),
            BridgeError::Heard(heard::HeardError::NowOutsideAPush)
        );
    }

    /// What was heard under damage: only the typed error escapes, and a row that is read has
    /// a square, a "now" in a Push alone and `unreported` with the test switch on alone.
    #[test]
    fn only_the_typed_error_escapes_what_was_heard() {
        let pages = all_heard();
        let (mut read, mut refused) = (0_u64, 0_u64);
        for case in 0..DAMAGE_CASES {
            let mut rng = Rng::new(case);
            let whole = pages.get(rng.below(pages.len())).expect("a page");
            let mut at = rng.below(nodes(whole));
            let damaged = damage(whole, &mut at, &mut rng);
            let mut model = ViewModel::new(params(), budget(), EXTENT).expect("an extent");
            let applied = decode_page(&damaged).and_then(|page| {
                let in_push = page.phase == Phase::Push;
                let on = page.test_switch == TestSwitch::On;
                for row in &page.heard {
                    assert!(row.patch.covers().any(|held| held), "case {case}");
                    assert!(in_push || !row.now, "case {case}: {row:?}");
                    assert!(in_push && on || !row.unreported, "case {case}: {row:?}");
                }
                model.apply(page)
            });
            match applied {
                Ok(_) => read += 1,
                Err(BridgeError::Heard(_)) => refused += 1,
                Err(BridgeError::View(_) | BridgeError::Schema { .. }) => {}
                Err(other) => panic!("case {case}: an error of another kind: {other:?}"),
            }
        }
        assert!(read > 0 && refused > 0, "read {read}, refused {refused}");
    }

    /// The remembered contacts under damage, as the entities are below: only the typed error
    /// escapes, and a row that is read has all it is drawn by.
    #[test]
    fn only_the_typed_error_escapes_the_remembered_contacts() {
        let whole = all_remembered();
        decode_page(&whole).expect("the whole page decodes");
        let mut read = 0_u64;
        let mut refused = 0_u64;
        for case in 0..DAMAGE_CASES {
            let mut rng = Rng::new(case);
            let mut at = rng.below(nodes(&whole));
            match decode_page(&damage(&whole, &mut at, &mut rng)) {
                Ok(page) => {
                    read += 1;
                    for one in &page.remembered {
                        assert!(
                            !one.id.is_empty() && !one.owner.is_empty() && !one.title.is_empty(),
                            "case {case}: {one:?}"
                        );
                    }
                }
                Err(BridgeError::View(_) | BridgeError::Schema { .. }) => refused += 1,
                Err(other) => panic!("case {case}: an error of another kind: {other:?}"),
            }
        }
        assert!(read > 0 && refused > 0, "read {read}, refused {refused}");
    }

    /// The remembered contacts are joined over a listing's pages and replaced whole, as the
    /// entities are; and a listing that tells one contact twice is refused with nothing stored.
    #[test]
    fn remembered_contacts_are_joined_and_each_is_told_once() {
        let unit = |id: &str| seen(id, view_entity::Kind::Unit);
        let drawn = |id: &str| entity(id, view_entity::Kind::Unit, "seat.1");
        let page = |entities, remembered, complete| {
            decode_page(&with_remembered(entities, remembered, complete)).expect("a page")
        };
        let ids = |model: &ViewModel| -> Vec<String> {
            model
                .remembered()
                .iter()
                .map(|one| one.id.clone())
                .collect()
        };
        let mut model = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        model
            .apply(decode_page(&result(&[([0, 0, 0], floor(4, 2))], true)).expect("keyframe"))
            .expect("applies");
        model.begin_listing();
        model
            .apply(page(vec![drawn("u_2")], vec![unit("u_3")], false))
            .expect("applies");
        assert!(ids(&model).is_empty(), "the old list stands while paging");
        model
            .apply(page(Vec::new(), vec![unit("u_4")], true))
            .expect("applies");
        assert_eq!(ids(&model), vec!["u_3", "u_4"], "joined, in order");

        // Told twice in one page, over two pages, and as an entity of an earlier page.
        for (first, last) in [
            (
                page(Vec::new(), Vec::new(), false),
                vec![unit("u_5"), unit("u_5")],
            ),
            (
                page(Vec::new(), vec![unit("u_5")], false),
                vec![unit("u_5")],
            ),
            (
                page(vec![drawn("u_5")], Vec::new(), false),
                vec![unit("u_5")],
            ),
        ] {
            model.begin_listing();
            model.apply(first).expect("applies");
            assert!(matches!(
                model.apply(page(Vec::new(), last, true)),
                Err(BridgeError::View(_))
            ));
            assert_eq!(ids(&model), vec!["u_3", "u_4"], "the old list stands");
        }
        model.begin_listing();
        model
            .apply(page(Vec::new(), Vec::new(), true))
            .expect("applies");
        assert!(ids(&model).is_empty(), "a listing that tells none has none");

        // A look past the map is refused, as an entity's is.
        let mut wide = seen("s_1", view_entity::Kind::Structure);
        if let Some(look) = wide.look.as_mut() {
            look.x = u32::MAX;
        }
        model.begin_listing();
        assert!(matches!(
            model.apply(page(Vec::new(), vec![wide], true)),
            Err(BridgeError::View(_))
        ));
    }

    /// The view's decoder of an answer from outside the client, under damage, over two pages
    /// in turn, one of a guarantor, a ward, a unit, a pressed Stake, a unit untold and one still
    /// out, and one of a unit and a Stake at their last reports, which no page with a thing untold
    /// holds: only the typed error escapes, never a panic,
    /// and a page it does read holds no surety and no news the view never sends (the global
    /// verification rule for a decoder of outside input; `sur4`'s review). Each field is bounded
    /// by the transport's frame cap, as `marked_by` is, so no count of its own is read.
    #[test]
    fn only_the_typed_error_escapes_the_views_decoder() {
        let mut guarantor = entity("b_01", view_entity::Kind::Beacon, "seat.0");
        guarantor.grade = view_entity::Grade::Commissioned.into();
        guarantor.underwritten = Some(true);
        let mut ward = entity("b_02", view_entity::Kind::Beacon, "seat.0");
        ward.grade = view_entity::Grade::Vouched.into();
        ward.entered = Some(true);
        ward.guarantors = vec!["b_01".to_owned()];
        let mut pressed = entity("b_03", view_entity::Kind::Beacon, "seat.0");
        pressed.grade = view_entity::Grade::Unkeyed.into();
        pressed.pressed = view_entity::Grade::Vouched.into();
        let mut unit = entity("u_1", view_entity::Kind::Unit, "seat.1");
        unit.marked_by = vec!["b_01".to_owned()];
        unit.unconfirmed = Some(true);
        pressed.in_doubt = Some(true);
        let mut away = entity("u_2", view_entity::Kind::Unit, "seat.0");
        reported(&mut away, 5_000, remembered_contact::AgeStep::Fresh);
        let mut cut_off = entity("b_04", view_entity::Kind::Beacon, "seat.0");
        reported(&mut cut_off, 200_000, remembered_contact::AgeStep::Older);
        let mut untold = entity("u_3", view_entity::Kind::Unit, "seat.1");
        untold.unreported = Some(true);
        let mut out = entity("u_4", view_entity::Kind::Unit, "seat.0");
        out.out_ms = Some(41_000);
        let whole = with_switch(
            vec![guarantor, ward, pressed, unit, at_work(|_| ()), untold, out],
            true,
        );
        let by_report = with_switch(vec![away, cut_off], false);
        for page in [&whole, &by_report] {
            if let Err(error) = decode_page(page) {
                panic!("the whole page decodes: {error}");
            }
        }
        let mut read = 0_u64;
        let mut refused = 0_u64;
        for case in 0..DAMAGE_CASES {
            let mut rng = Rng::new(case);
            let page = if case % 2 == 0 { &whole } else { &by_report };
            let mut at = rng.below(nodes(page));
            let damaged = damage(page, &mut at, &mut rng);
            match decode_page(&damaged) {
                Ok(page) => {
                    read += 1;
                    for one in &page.entities {
                        let pledged = one.holdfast.is_some_and(|holdfast| holdfast.underwritten);
                        let ward = !one.guarantors.is_empty();
                        let vouched_alone = one.holdfast.is_some_and(|holdfast| {
                            holdfast.grade == Grade::Vouched && holdfast.pressed.is_none()
                        });
                        let told = &one.tampering;
                        let stands_now = one.hp.is_some()
                            || one.ring.is_some()
                            || one.fired
                            || told.in_doubt
                            || told.stripped
                            || one.line.is_some()
                            || !one.marked_by.is_empty()
                            || (one.kind == EntityKind::Unit && one.heading.is_some());
                        assert!(
                            match one.news {
                                News::Told => true,
                                News::LastReport(_) => {
                                    !stands_now
                                        && one.subtype != "commander"
                                        && !(page.test_switch == TestSwitch::On
                                            && page.phase == Phase::Push)
                                }
                                News::Unreported => {
                                    page.test_switch == TestSwitch::On && page.phase == Phase::Push
                                }
                                News::StillOut(_) =>
                                    one.kind == EntityKind::Unit && one.subtype != "commander",
                            },
                            "case {case}: news read where the view never sends it: {one:?}"
                        );
                        assert!(
                            (!told.in_doubt || one.kind == EntityKind::Beacon)
                                && (!told.unconfirmed || !one.marked_by.is_empty())
                                && (told.hand_work.is_none() || one.subtype == "commander"),
                            "case {case}: tampering read where the view never sends it: {one:?}"
                        );
                        assert!(
                            !(pledged && ward),
                            "case {case}: a guarantor read as a ward: {one:?}"
                        );
                        assert!(
                            !one.guarantors.contains(&one.id),
                            "case {case}: its own guarantor read: {one:?}"
                        );
                        assert!(
                            !ward || vouched_alone,
                            "case {case}: a ward read not Vouched alone: {one:?}"
                        );
                    }
                }
                Err(BridgeError::View(_) | BridgeError::Schema { .. }) => refused += 1,
                Err(other) => panic!("case {case}: an error of another kind: {other:?}"),
            }
        }
        assert!(read > 0 && refused > 0, "read {read}, refused {refused}");
    }

    /// A shot is carried as sent on a unit, a structure and a beacon (the watch pass's W3b), and
    /// refuses the page on anything else.
    #[test]
    fn a_shot_is_carried_as_sent_and_a_misplaced_one_is_refused() {
        let shot = |id: &str, kind, fired| {
            let mut one = entity(id, kind, "seat.1");
            one.fired = fired;
            one
        };
        let page = decode_page(&with_entities(vec![
            shot("u_1", view_entity::Kind::Unit, Some(true)),
            shot("s_1", view_entity::Kind::Structure, Some(true)),
            shot("e_00", view_entity::Kind::Beacon, Some(true)),
            shot("u_2", view_entity::Kind::Unit, None),
        ]))
        .expect("decodes");
        let told: Vec<bool> = page.entities.iter().map(|one| one.fired).collect();
        assert_eq!(told, [true, true, true, false]);
        for kind in [view_entity::Kind::Shell, view_entity::Kind::Wreck] {
            let error = decode_page(&with_entities(vec![shot("x", kind, Some(true))]))
                .expect_err("a shot on no armed kind");
            assert!(matches!(error, BridgeError::View(_)), "{error}");
        }
    }

    /// What the view says of tampering is carried as sent (M6's `tamp4a`).
    #[test]
    fn tampering_is_carried_as_sent() {
        use view_entity::Kind;
        let page = decode_page(&with_entities(vec![
            told("b_00", Kind::Beacon, |one| {
                one.in_doubt = Some(true);
                one.stripped = Some(true);
                one.reach_voxels = Some(24);
            }),
            told("s_1", Kind::Structure, |one| {
                one.stripped = Some(true);
                one.reach_voxels = Some(40);
            }),
            told("u_2", Kind::Unit, |one| {
                one.marked_by = vec!["b_00".to_owned()];
                one.unconfirmed = Some(true);
            }),
            at_work(|_| ()),
            entity("u_3", Kind::Unit, "seat.0"),
        ]))
        .expect("decodes");
        let carried: Vec<Tampering> = page
            .entities
            .iter()
            .map(|one| one.tampering.clone())
            .collect();
        assert_eq!(
            carried,
            [
                Tampering {
                    in_doubt: true,
                    stripped: true,
                    ..Tampering::default()
                },
                Tampering {
                    stripped: true,
                    ..Tampering::default()
                },
                Tampering {
                    unconfirmed: true,
                    ..Tampering::default()
                },
                Tampering {
                    hand_work: Some(HandWork {
                        stake: "e_01".to_owned(),
                        at: [7, 8, 9],
                        working: true,
                        left_ms: 8_000,
                        title: "Stripping a Sentry".to_owned(),
                    }),
                    ..Tampering::default()
                },
                Tampering::default(),
            ]
        );
    }

    /// The gateway's own tampering pages, through their byte copy (M6's `tamp4b`): a commander's
    /// work with its clock, the defender's Stake in doubt and its Sentry stripped, and a contact
    /// only a Stake in doubt has marked, in the wire's own spelling.
    #[test]
    fn the_gateway_s_tampering_pages_decode_as_sent() {
        let text = include_str!("../../../godot/fixtures/view_tamper.jsonl");
        let told: Vec<Vec<(String, Tampering)>> = text
            .lines()
            .map(|line| {
                decode_page_text(line)
                    .expect("a get_view result")
                    .entities
                    .into_iter()
                    .filter(|one| one.tampering != Tampering::default())
                    .map(|one| (one.id, one.tampering))
                    .collect()
            })
            .collect();
        let one = |id: &str, tampering: Tampering| (id.to_owned(), tampering);
        let in_doubt = || Tampering {
            in_doubt: true,
            ..Tampering::default()
        };
        assert_eq!(
            told,
            [
                vec![one(
                    "u_1",
                    Tampering {
                        hand_work: Some(HandWork {
                            stake: "e_01".to_owned(),
                            at: [363, 359, 29],
                            working: true,
                            left_ms: 7_800,
                            title: "Stripping a Sentry".to_owned(),
                        }),
                        ..Tampering::default()
                    }
                )],
                vec![
                    one("b_00", in_doubt()),
                    one(
                        "s_1",
                        Tampering {
                            stripped: true,
                            ..Tampering::default()
                        }
                    )
                ],
                vec![
                    one("b_00", in_doubt()),
                    one(
                        "u_5",
                        Tampering {
                            unconfirmed: true,
                            ..Tampering::default()
                        }
                    )
                ],
            ]
        );
    }

    /// A word of tampering the gateway never sends refuses the page: a flag on another kind or
    /// false, an unconfirmed contact no Stake marked, and work by hand on anything but a
    /// commander, or missing a part.
    #[test]
    fn a_misplaced_word_of_tampering_is_refused() {
        use view_entity::Kind;
        let mut drone = at_work(|_| ());
        drone.subtype = "drone".to_owned();
        let refused = vec![
            told("x_1", Kind::Structure, |one| one.in_doubt = Some(true)),
            told("x_2", Kind::Beacon, |one| one.in_doubt = Some(false)),
            told("x_3", Kind::Unit, |one| one.stripped = Some(true)),
            told("x_4", Kind::Structure, |one| {
                one.stripped = Some(false);
                one.reach_voxels = Some(40);
            }),
            told("x_7", Kind::Structure, |one| one.stripped = Some(true)),
            told("x_8", Kind::Beacon, |one| one.stripped = Some(true)),
            told("x_5", Kind::Unit, |one| one.unconfirmed = Some(true)),
            told("x_6", Kind::Unit, |one| {
                one.marked_by = vec!["b_00".to_owned()];
                one.unconfirmed = Some(false);
            }),
            drone,
            at_work(|work| work.beacon_id.clear()),
            at_work(|work| work.title.clear()),
            at_work(|work| work.at = None),
            at_work(|work| work.act = tamper_row::Act::Unspecified.into()),
            at_work(|work| work.act = 99),
            at_work(|work| work.left_ms = -1),
        ];
        for one in refused {
            let said = format!("{one:?}");
            let error = decode_page(&with_entities(vec![one])).expect_err(&said);
            assert!(matches!(error, BridgeError::View(_)), "{said}: {error}");
        }
    }

    /// An entity of seat 0's with `write` applied.
    fn told(id: &str, kind: view_entity::Kind, write: fn(&mut ViewEntity)) -> ViewEntity {
        let mut one = entity(id, kind, "seat.0");
        write(&mut one);
        one
    }

    /// Seat 0's commander stripping a Sentry by hand, its work with `change` applied.
    fn at_work(change: fn(&mut pharmakos_proto::gp::api::v1::HandWork)) -> ViewEntity {
        let mut work = pharmakos_proto::gp::api::v1::HandWork {
            beacon_id: "e_01".to_owned(),
            at: Some(Voxel { x: 7, y: 8, z: 9 }),
            act: tamper_row::Act::StripMachine.into(),
            working: true,
            left_ms: 8_000,
            title: "Stripping a Sentry".to_owned(),
        };
        change(&mut work);
        let mut one = entity("u_9", view_entity::Kind::Unit, "seat.0");
        one.subtype = "commander".to_owned();
        one.hand_work = Some(work);
        one
    }

    /// A cable and a mark are carried as sent (S4's slice 3): a cable's two ends, whether it
    /// is whole and its first gap where it is not; a unit's marking Stakes. A cable's fields on
    /// anything but a cable, a cable without two different ends or without whether it is whole,
    /// a cut on a whole cable, and a mark on what stands nowhere (a ruin, a shell) refuse the
    /// page rather than drawing a line nobody sent.
    #[test]
    fn a_cable_and_a_mark_are_carried_as_sent_and_misplaced_ones_are_refused() {
        let cable = |id: &str, ends: &[&str], whole: Option<bool>, cut: Option<[i32; 3]>| {
            let mut one = entity(id, view_entity::Kind::Cable, "seat.0");
            one.cable_ends = ends.iter().map(|end| (*end).to_owned()).collect();
            one.whole = whole;
            one.cut_at = cut.map(|[x, y, z]| Voxel { x, y, z });
            one
        };
        let marked_as = |id: &str, kind| {
            let mut one = entity(id, kind, "seat.1");
            one.marked_by = vec!["b_00".to_owned(), "b_02".to_owned()];
            one
        };
        let page = decode_page(&with_entities(vec![
            cable("c_1", &["b_00", "b_02"], Some(true), None),
            cable("c_2", &["b_02", "b_03"], Some(false), Some([4, 5, 6])),
            marked_as("e_01", view_entity::Kind::Beacon),
            marked_as("s_1", view_entity::Kind::Structure),
            marked_as("u_1", view_entity::Kind::Unit),
        ]))
        .expect("decodes");
        let lines: Vec<Option<CableLine>> =
            page.entities.iter().map(|one| one.cable.clone()).collect();
        assert_eq!(
            lines,
            [
                Some(CableLine {
                    ends: ["b_00".to_owned(), "b_02".to_owned()],
                    whole: true,
                    cut_at: None,
                }),
                Some(CableLine {
                    ends: ["b_02".to_owned(), "b_03".to_owned()],
                    whole: false,
                    cut_at: Some([4, 5, 6]),
                }),
                None,
                None,
                None,
            ]
        );
        for marked in page.entities.iter().rev().take(3) {
            assert_eq!(marked.marked_by, ["b_00", "b_02"], "{}", marked.id);
        }

        let mut ends_on_a_beacon = entity("b_09", view_entity::Kind::Beacon, "seat.0");
        ends_on_a_beacon.cable_ends = vec!["b_00".to_owned(), "b_02".to_owned()];
        for refused in [
            cable("c_3", &["b_00"], Some(true), None),
            cable("c_4", &["b_00", "b_00"], Some(true), None),
            cable("c_5", &["b_00", "b_02"], None, None),
            cable("c_6", &["b_00", "b_02"], Some(true), Some([1, 1, 1])),
            ends_on_a_beacon,
            marked_as("s_2", view_entity::Kind::Ruin),
            marked_as("p_1", view_entity::Kind::Shell),
        ] {
            let id = refused.id.clone();
            let error = decode_page(&with_entities(vec![refused])).expect_err(&id);
            assert!(matches!(error, BridgeError::View(_)), "{id}: {error}");
        }
    }

    /// The gateway's two keyframe goldens, through their byte copies: the opening core's ring
    /// at the rules table's base, and the core's ring grown once a Resonance Spire stands.
    #[test]
    fn the_committed_keyframes_carry_the_base_and_the_grown_ring() {
        let ring_of = |text: &str| -> Vec<(String, u32)> {
            let mut rings = Vec::new();
            for line in text.lines().filter(|line| !line.trim().is_empty()) {
                let page = decode_page_text(line).expect("a get_view result");
                for one in page.entities {
                    if let Some(radius) = one.ring {
                        rings.push((one.id, radius.get()));
                    }
                }
            }
            rings
        };
        assert_eq!(
            ring_of(include_str!("../../../godot/fixtures/view_keyframe.jsonl")),
            [("b_00".to_owned(), 24)]
        );
        assert_eq!(
            ring_of(include_str!("../../../godot/fixtures/view_built.jsonl")),
            [("b_00".to_owned(), 36)]
        );
    }

    /// The gateway's built golden, through its byte copy: every structure, the wall and the
    /// going-up mortar carry the look, the title and the flag exactly as sent (S3's `fixq-c`,
    /// items 1 to 3), and nothing else carries a look.
    #[test]
    fn the_built_view_carries_each_look_title_and_going_up_as_sent() {
        type Seen = (String, Option<(&'static str, [u32; 3])>, String, bool);
        let text = include_str!("../../../godot/fixtures/view_built.jsonl");
        let mut seen: Vec<Seen> = Vec::new();
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            for one in decode_page_text(line).expect("a get_view result").entities {
                let look = one
                    .look
                    .map(|look| (look.shape.name(), look.size.map(NonZeroU32::get)));
                seen.push((one.id, look, one.title, one.building));
            }
        }
        let find = |id: &str| {
            seen.iter()
                .find(|(seen_id, ..)| seen_id == id)
                .cloned()
                .expect("in the golden")
        };
        assert_eq!(
            find("s_3"),
            (
                "s_3".to_owned(),
                Some(("tower", [1, 1, 1])),
                "Autocannon".to_owned(),
                false
            )
        );
        assert_eq!(
            find("s_4"),
            (
                "s_4".to_owned(),
                Some(("dish", [1, 1, 1])),
                "Mortar, going up".to_owned(),
                true
            )
        );
        assert_eq!(
            find("l_1"),
            (
                "l_1".to_owned(),
                Some(("slab", [4, 1, 2])),
                "Wall".to_owned(),
                false
            )
        );
        // Another seat's structure: its look and its plain title, never going up.
        assert_eq!(
            find("s_2"),
            (
                "s_2".to_owned(),
                Some(("tower", [1, 1, 1])),
                "Survey post".to_owned(),
                false
            )
        );
        assert_eq!(
            find("u_1"),
            ("u_1".to_owned(), None, "Commander".to_owned(), false)
        );
    }

    /// A look anywhere but on a structure or a ruin, a look with an edge of nothing, a look whose
    /// shape this build has no name for (fix pass 1: it is refused, not drawn as a block), and a
    /// going-up flag on anything but a structure are each refused with the page.
    #[test]
    fn a_look_or_a_going_up_where_the_schema_sends_none_is_refused() {
        let look = |shape: i32, x: u32| view_entity::Look {
            shape,
            x,
            y: 1,
            z: 1,
        };
        let mut unit = entity("u_1", view_entity::Kind::Unit, "seat.0");
        unit.look = Some(look(1, 1));
        assert!(
            decode_page(&with_entities(vec![unit])).is_err(),
            "a unit's look"
        );
        let mut flat = entity("s_1", view_entity::Kind::Structure, "seat.0");
        flat.look = Some(look(1, 0));
        assert!(
            decode_page(&with_entities(vec![flat])).is_err(),
            "an edge of zero"
        );
        let mut rising = entity("u_2", view_entity::Kind::Unit, "seat.0");
        rising.building = Some(true);
        assert!(
            decode_page(&with_entities(vec![rising])).is_err(),
            "a unit going up"
        );
        let mut bare = entity("s_3", view_entity::Kind::Structure, "seat.0");
        bare.look = None;
        assert!(
            decode_page(&with_entities(vec![bare])).is_err(),
            "a structure with no look"
        );
        for shape in [77, 0] {
            let mut odd = entity("s_2", view_entity::Kind::Ruin, "");
            odd.look = Some(look(shape, 2));
            assert!(
                decode_page(&with_entities(vec![odd])).is_err(),
                "a shape with no name ({shape})"
            );
        }
        let mut ruin = entity("s_2", view_entity::Kind::Ruin, "");
        ruin.look = Some(look(1, 2));
        let page = decode_page(&with_entities(vec![ruin])).expect("a named shape reads");
        let kept = page
            .entities
            .first()
            .and_then(|one| one.look)
            .expect("its look");
        assert_eq!(kept.shape, LookShape::Block);
        assert_eq!(kept.size.map(NonZeroU32::get), [2, 1, 1]);
        // Past the map's extent on an axis: the page is refused when it is stored.
        let mut model = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        let mut huge = entity("s_9", view_entity::Kind::Structure, "seat.0");
        huge.look = Some(look(1, EXTENT[0].saturating_add(1)));
        let page = decode_page(&with_entities(vec![huge])).expect("decodes");
        let refused = model.apply(page).expect_err("a look past the map");
        assert!(
            refused.to_string().contains("past the map's extent"),
            "refused for its look: {refused}"
        );
    }

    /// One crater in a delta queues the chunks its relight reaches, not the map: before S2
    /// a changed chunk queued its whole padded box, and more than 16 queued every chunk.
    #[test]
    fn a_crater_queues_the_chunks_it_reaches_and_not_the_map() {
        let mut model = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        let mut keyframe: Vec<([i32; 3], Vec<u8>)> = Vec::new();
        for x in (0..256).step_by(32) {
            for y in (0..256).step_by(32) {
                keyframe.push(([x, y, 0], floor(24, 2)));
            }
        }
        model
            .apply(decode_page(&result(&keyframe, true)).expect("keyframe"))
            .expect("applies");
        while model.pending() > 0 {
            let _ = model.next_uploads([0, 0, 0]);
        }
        // A crater three voxels deep in the middle of chunk (128, 128, 0).
        let mut cratered = floor(24, 2);
        for z in 21..24_usize {
            for y in 14..18_usize {
                for x in 14..18_usize {
                    if let Some(slot) = cratered.get_mut(x + 32 * y + 1024 * z) {
                        *slot = 0;
                    }
                }
            }
        }
        let applied = model
            .apply(decode_page(&result(&[([128, 128, 0], cratered)], true)).expect("delta"))
            .expect("applies");
        assert!(
            (1..=8).contains(&applied.queued),
            "a crater in the middle of one chunk queues it and at most its neighbours, not \
             the 64 chunks of the map: {applied:?}"
        );
    }

    #[test]
    fn a_chunk_outside_the_map_is_refused_before_anything_is_stored() {
        let mut model = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        // 360 chunks east and north: a grid of 4.27e9 voxels if it were ever sized from it.
        let far = decode_page(&result(
            &[([0, 0, 0], floor(4, 2)), ([11_520, 11_520, 0], floor(4, 2))],
            true,
        ))
        .expect("the page itself decodes");
        let error = model
            .apply(far)
            .expect_err("outside the 384 x 384 x 64 map");
        assert!(matches!(error, BridgeError::View(_)), "{error}");
        assert_eq!(model.held(), 0, "the page is refused whole");
        assert_eq!(model.grid(), None);
        let edge = decode_page(&result(&[([352, 352, 32], floor(4, 2))], true)).expect("decodes");
        model
            .apply(edge)
            .expect("the last chunk inside the map is taken");
        let grid = model.grid().expect("a grid");
        assert_eq!(
            (grid.chunks_x(), grid.chunks_y(), grid.chunks_z()),
            (12, 2, 12)
        );
    }

    #[test]
    fn a_box_rebake_and_a_whole_bake_agree() {
        let keyframe = [([0, 0, 0], floor(6, 2)), ([32, 0, 0], floor(6, 2))];
        let mut boxed = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        boxed
            .apply(decode_page(&result(&keyframe, true)).expect("keyframe"))
            .expect("applies");
        boxed
            .apply(decode_page(&result(&[([32, 0, 0], floor(2, 1))], true)).expect("delta"))
            .expect("applies");

        let mut whole = ViewModel::new(params(), budget(), EXTENT).expect("the committed extent");
        whole
            .apply(
                decode_page(&result(
                    &[([0, 0, 0], floor(6, 2)), ([32, 0, 0], floor(2, 1))],
                    true,
                ))
                .expect("keyframe"),
            )
            .expect("applies");

        let light = |model: &ViewModel| {
            model
                .map
                .as_ref()
                .map(|map| map.light.all().to_vec())
                .unwrap_or_default()
        };
        assert_eq!(light(&boxed), light(&whole));
    }
}
