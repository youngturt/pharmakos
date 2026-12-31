// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The view feed: derived, unhashed state behind `get_view`.
//!
//! Spec section 15 makes the Godot client a JSON-RPC client of this gateway,
//! and spec section 13 gives it a camera. Neither says how the terrain gets
//! there, and before T16a nothing did (decisions-log item 106 (1)): the sim
//! exposes a borrowable chunk view, and `client-gdext` may not depend on the
//! sim. So the terrain travels down the one wire that already exists, through
//! the one fog policy that already exists, and this module is what keeps that
//! affordable.
//!
//! # Nothing in here is hashed, and nothing in here is a tick
//!
//! Every field below is **derived** from the world and the fog policy. None of
//! it enters the state hash, none of it enters a snapshot, and a restore
//! rebuilds it from a pristine world (T17: [`ViewFeed::attach`] is what a
//! restore calls, every cursor then goes stale, and every entity handle is
//! re-minted).
//!
//! The stamp is the feed's own [`ViewFeed::seq`], bumped once per stepped
//! tick, once per attach, phase change and fog-policy change. Each viewer adds a
//! count of its own ([`ViewerState::stamp`]), moved inside [`ViewFeed::refresh`]
//! whenever its own sight turns out to have moved since it last looked -- so
//! that the delivery rule cannot be broken by a caller that forgot, and no
//! viewer's stamp tells it that another's sight moved.
//!
//! It is deliberately **not** a sim tick: a Lull and a recap consume none, and
//! a seat's view changes in both -- a beacon it may see comes into a sphere, a
//! seat is eliminated and the map opens up. A tick-stamped feed would answer
//! "nothing changed" to every one of those.
//!
//! # The delta rule is about WIRE BYTES, and that is what makes it leak-proof
//!
//! For each viewer the feed keeps, **for modified chunks only**, the bytes
//! that viewer is entitled to and the stamp at which those bytes last changed:
//! a column in sight of the viewer's [`Vision`] as it stands, and any other as
//! the seat was last told it stood (below). A chunk is in a delta *if and only
//! if its bytes for that viewer changed*.
//!
//! Three things follow, and they are the whole design:
//!
//! * an enemy edit one voxel outside a seat's spheres, inside a chunk the seat
//!   half sees, produces **no chunk at all** -- not an empty one, not a
//!   smaller one, nothing. A delta whose mere presence said "something
//!   happened over there" would be a fog leak by arithmetic, which is the same
//!   mistake [`crate::feed`]'s cursor exists to avoid;
//! * the full-map unlock is not a feature. A seat is eliminated or the match
//!   ends, [`crate::fog::FogPolicy`] says the seat is unfogged, every modified
//!   chunk's entitled bytes change at once and page out on the next call. Only
//!   the *modified* ones: the generated map was delivered at the keyframe;
//! * a chunk nobody has ever written is the generated chunk for everybody, so
//!   it is encoded once, at attach, and served from there.
//!
//! # Ground out of sight is drawn as the seat last knew it
//!
//! The generated map is served whole (decisions-log item 107 (1)): the match
//! seed is no secret, and the map is a pure function of it and the rules
//! table. What is fogged is what has *changed* since and what *stands on* it.
//!
//! A changed column the seat does not see now is composed from the seat's own
//! ground ([`SeatGround`]; M7's `sense2-ground`; `docs/design/sensing.md`,
//! section 5): the generated column cut or filled to the height the seat was
//! told, topped with what it was told lies there, a wall from its footing.
//! What waits its turn in the seat's queue is laid over it, since the seat has
//! been told of it. The world's own byte there is read for one thing: the
//! seat's own walls are drawn as they stand, wherever they are. Its own cable
//! is drawn along the whole run of every cable that was once whole
//! ([`ToldGround::cable`]), so a cut nobody saw shows no gap (M7's
//! `sense1c-reads`).
//!
//! So a crater a scout saw is drawn from its report on, whether anybody still
//! looks at it, and a second blast there that nobody saw is not. What only the
//! commander saw is drawn while it looks, since that is told as it is seen,
//! and again once the commander has told it at a Stake or the Push is over.
//!
//! [`SeenCells`] is the other half: which cells of the map the seat has ever
//! seen, so that a client can dim the rest.

use pharmakos_proto::chunk_rle;
use pharmakos_proto::gp::v1::Voxel;
use pharmakos_proto::json::Json;
use pharmakos_proto::said;
use pharmakos_sim::ground::{Column, SeatGround, ground_beside, made_or_filled};
use pharmakos_sim::survey::{CELL_VOXELS, cell_of};
use pharmakos_sim::tables::SeatId;
use pharmakos_sim::voxels::{Material, VoxelStore};
use std::collections::{BTreeMap, BTreeSet};

use pharmakos_sim::math::quantity::Tick;

use crate::error::Error;
use crate::feed::{EntityPlace, ViewCursor};
use crate::fog::{Viewer, Vision};

/// The most `e_NN` handles one viewer holds: a bound on a table a save carries
/// and a resume reads back, like the notebook's and the drafts'
/// (`Surface::resume`), and on the live minting, so a match never holds a
/// table its own save would refuse. Far past what a v1 match sights: three
/// seats, a few beacons each, a beacon's id taken anew only when it is
/// destroyed and placed again.
///
/// PLACEHOLDER: 1 024 handles a viewer — owner, at hardening, with the rest of the save's bounds.
pub const MAX_FOREIGN_HANDLES: usize = 1_024;

/// How many bytes of chunks **and entities** one page of the view carries, as
/// the wire spells them where they sit in the answer ([`listed_bytes`]; S3's
/// `outcap`).
///
/// The cut is on **bytes** rather than on a count because a chunk's encoded
/// size is between three bytes and three times raw, and an entity list grows
/// with the world (wrecks build up), so a count would bound nothing. The
/// chunks go first, then the entities, on as many pages as they need, from
/// one list held for the listing ([`ViewFeed::hold_entities`]). The first
/// item of a page always goes through, so nothing is a hole no page can fill;
/// no item comes near the budget (the largest chunk is [`MAX_CHUNK_LISTED_BYTES`],
/// held below it at compile time), so a page is at most the budget, and the
/// answer at most the budget and its envelope, within
/// `pharmakos_proto::transport::MAX_ANSWER_BYTES` (`tests/outgoing.rs`). A
/// completing page's seen cells ([`SeenCells`]) are its envelope's: a byte for
/// each cell of the map.
///
/// PLACEHOLDER: a view page's 512 KiB of chunks and entities — owner, at hardening, with the rate limits.
/// A working number: it keeps the committed whole-map keyframe (286 411
/// bytes) on one page, as the 256 KiB of runs it replaces did, and one page
/// is answered by the single thread that owns the surface, so a larger page
/// is a longer stretch in which no other connection is answered. **OWNER**,
/// at hardening, with `MAX_MESSAGE_BYTES`, `MAX_ANSWER_BYTES`,
/// `READ_TIMEOUT` and the rate limits.
pub const VIEW_PAGE_BYTES: usize = 512 * 1024;

/// How deep a page's listed items sit in the answer the gateway writes:
/// `{"result": {"chunks": [item]}}` puts each item three levels in, so each
/// of its lines carries three indents ([`listed_bytes`]).
const LISTED_DEPTH: usize = 3;

/// The most bytes one chunk takes listed on a page: the largest run encoding
/// (three times a chunk's 32 768 voxels, `chunk_rle`'s own worst), as base64,
/// with its origin at the widest coordinates, measured by
/// `the_largest_chunk_is_within_its_bound` through [`listed_bytes`].
pub const MAX_CHUNK_LISTED_BYTES: usize = 131_400;

const _: () = assert!(MAX_CHUNK_LISTED_BYTES < VIEW_PAGE_BYTES);

/// How many entity lists one viewer may hold at once for listings being
/// paged ([`ViewFeed::hold_entities`]); past it that viewer's oldest goes, and
/// a cursor into a list no longer held is [`crate::error::Code::StaleSnapshot`].
/// A quota per viewer, so no viewer's listings evict another's.
///
/// PLACEHOLDER: four held entity lists a viewer — owner, at hardening, with the rest of the view's bounds.
pub const HELD_ENTITY_LISTS_PER_VIEWER: usize = 4;

/// The viewers one feed serves at most: a seat for each of the match's
/// seats ([`crate::host::MAX_SEATS`]), and two spectator readings, because a
/// spectator is one viewer with `spectate.nofog` and one without
/// ([`crate::fog::Viewer::Spectator`]); `admin` watches nothing.
pub const MAX_VIEWERS: usize = count_of(crate::host::MAX_SEATS).saturating_add(SPECTATOR_READINGS);

/// `n` as a `usize`, counted, since a `const` cannot call `usize::try_from`
/// and a cast is a determinism lint's.
const fn count_of(n: u32) -> usize {
    let mut counted: usize = 0;
    let mut left = n;
    while left > 0 {
        counted = counted.saturating_add(1);
        left = left.saturating_sub(1);
    }
    counted
}

const _: () = assert!(MAX_VIEWERS == 5, "three seats and two spectator readings");

/// The spectator readings a feed serves: with `spectate.nofog` and without.
const SPECTATOR_READINGS: usize = 2;

/// The most entity lists the feed holds at once: [`MAX_VIEWERS`] times
/// [`HELD_ENTITY_LISTS_PER_VIEWER`].
pub const MAX_HELD_ENTITY_LISTS: usize = MAX_VIEWERS * HELD_ENTITY_LISTS_PER_VIEWER;

/// The bytes `item` takes listed in a page's array, as the gateway's writer
/// spells it ([`pharmakos_proto::json::write`], two-space indent, one entry a
/// line): its own text at [`LISTED_DEPTH`], the indent before it and the
/// comma and newline after it. An upper bound by one byte for the last item,
/// which takes no comma.
#[must_use]
pub fn listed_bytes(item: &Json) -> usize {
    let alone = pharmakos_proto::json::write(item);
    // `write` ends with a newline; every other newline begins a line that the
    // answer indents `LISTED_DEPTH` levels more, two spaces a level.
    let inner_lines = alone.matches('\n').count().saturating_sub(1);
    let indent = LISTED_DEPTH.saturating_mul(2);
    alone
        .len()
        .saturating_sub(1)
        .saturating_add(inner_lines.saturating_mul(indent))
        .saturating_add(indent)
        .saturating_add(2)
}

/// One `gp.api.v1.ViewChunk`: its origin and its runs, which a `bytes` field
/// carries as standard base64 (the proto3 JSON mapping's own rule, through
/// the one base64 this workspace has).
#[must_use]
pub fn chunk_json(origin: Voxel, bytes: &[u8]) -> Json {
    let axis = |value: i32| Json::Number(value.to_string());
    Json::Object(vec![
        (
            String::from("origin"),
            Json::Object(vec![
                (String::from("x"), axis(origin.x)),
                (String::from("y"), axis(origin.y)),
                (String::from("z"), axis(origin.z)),
            ]),
        ),
        (
            String::from("voxels_rle"),
            Json::String(pharmakos_proto::json::base64::encode(bytes)),
        ),
    ])
}

/// What decides, for one viewer, which voxels of a modified chunk it may see.
///
/// The feed takes it as a pair of plain numbers rather than reaching for a
/// world, because the day the sim answers "what changed about this seat's
/// sight" this is the value that stops being recomputed from scratch. Units
/// and structures see since S2 (the sim's one sensor interface, S2's plan
/// E10), so the key moves whenever one of the sensors that tell the seat what
/// they see does (M7's `sense2-told`); its cost is the watch handler's marker
/// (`Surface::sight_key`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Sight {
    /// True when the fog policy has lifted for this viewer, so every voxel of
    /// every chunk is its own.
    pub unfogged: bool,
    /// A digest of whatever else decides what the viewer is shown -- every one
    /// of its own sensors that tells it what it sees, by the sim's told rule,
    /// and the ground it was told of. When this changes, every modified chunk
    /// is recomputed for the viewer rather than only the ones the world
    /// touched.
    pub key: u64,
}

/// What a seat was told of what lies in the ground: its columns, and its own
/// cable.
#[derive(Debug)]
pub struct ToldGround<'a> {
    /// Its columns.
    pub ground: SeatGround<'a>,
    /// Where it holds its own cable to lie, a height by column: the run of every
    /// cable of its own that was once whole, however it stands now.
    pub cable: BTreeMap<[i32; 2], i32>,
}

/// Which of the map's cells a viewer has seen (`gp.api.v1.SeenCells`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SeenCells {
    /// The cells in one row, along x.
    pub width: u32,
    /// One byte a cell, 1 for seen and 0 for not, row by row.
    pub cells: Vec<u8>,
}

/// One modified chunk's bytes as one viewer is entitled to them.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Entitled {
    chunk: u32,
    /// Run-length encoded, ready for the wire.
    bytes: Vec<u8>,
    /// The stamp at which **these** bytes last changed.
    changed_at: u64,
}

/// One viewer's derived state. Per viewer, never per token and never per
/// connection: two connections on one seat's token share this, so neither can
/// corrupt the other's position, and a dropped connection resumes with the
/// cursor it already had.
#[derive(Clone, PartialEq, Eq, Debug)]
struct ViewerState {
    viewer: Viewer,
    entitled: Vec<Entitled>,
    /// The cells it has seen; `None` until it is first refreshed.
    seen: Option<SeenCells>,
    /// The feed's stamp when this viewer was last refreshed.
    refreshed_at: u64,
    /// How many times its sight has moved between two refreshes.
    sight_moves: u64,
    sight: Sight,
    /// Where it held its own cable to lie ([`ToldGround::cable`]).
    cable: BTreeMap<[i32; 2], i32>,
    /// Opaque handles, in the order this viewer first saw each thing.
    units: Vec<(u64, String)>,
    structures: Vec<(u64, String)>,
    /// The wrecks this viewer has been shown, by wreck id.
    wrecks: Vec<(u64, String)>,
    /// The cables this viewer has been shown (S4's slice 3), by their two
    /// ends' beacon ids ([`cable_key`]).
    cables: Vec<(u64, String)>,
    /// The walls this viewer has been shown by an own wall target's key
    /// (S3's `probw`): the viewer's own walls, or any for a no-fog spectator.
    walls: Vec<(WallKey, String)>,
    /// The walls this viewer was last shown as groups of wall voxels, each
    /// with the voxels it was shown with ([`ViewFeed::wall_group_handles`]).
    wall_groups: Vec<ShownWall>,
    /// How many wall handles this viewer has been given, of both kinds, so no
    /// number is minted twice.
    walls_minted: u64,
    /// The shells in flight this viewer has been shown, by their key; a shell
    /// that has landed is forgotten ([`ViewFeed::forget_landed_shells`]).
    shells: Vec<(ShellKey, String)>,
    /// How many shell handles this viewer has been given, so a forgotten one
    /// is never minted again.
    shells_minted: u64,
    /// The viewer's `e_NN` handles for other seats' beacons, by beacon id,
    /// in the order each was named.
    beacons: Vec<(u32, String)>,
    /// The view's `v_N` handles for other seats' beacons a seat holds no
    /// `e_NN` for yet ([`ViewFeed::beacon_name`]).
    unnamed: Vec<(u32, String)>,
    /// The world's tick at this viewer's last complete listing, or `None`
    /// before one: a gun is told `fired` for a shot after it
    /// ([`ViewFeed::fired`]).
    listed_at: Option<Tick>,
}

impl ViewerState {
    const fn new(viewer: Viewer) -> ViewerState {
        ViewerState {
            viewer,
            entitled: Vec::new(),
            seen: None,
            refreshed_at: 0,
            sight_moves: 0,
            sight: Sight {
                unfogged: false,
                key: 0,
            },
            cable: BTreeMap::new(),
            units: Vec::new(),
            structures: Vec::new(),
            wrecks: Vec::new(),
            cables: Vec::new(),
            walls: Vec::new(),
            wall_groups: Vec::new(),
            walls_minted: 0,
            shells: Vec::new(),
            shells_minted: 0,
            beacons: Vec::new(),
            unnamed: Vec::new(),
            listed_at: None,
        }
    }

    /// This viewer's own stamp while the feed's is `seq`: what its chunks are
    /// stamped with and its cursors carry.
    const fn stamp(&self, seq: u64) -> u64 {
        seq.saturating_add(self.sight_moves)
    }
}

/// One page of a view's chunks, before it becomes JSON.
///
/// `complete` and `next` are about the listing's **chunks**: a page whose
/// chunks are all sent may still have entities to page
/// (`crate::surface::Surface`'s `get_view` pages them on from `spent`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ViewPage {
    /// The chunks this page carries, ascending: origin and encoded runs.
    pub chunks: Vec<(Voxel, Vec<u8>)>,
    /// False while more chunks of this listing are waiting.
    pub complete: bool,
    /// Where the next call resumes: the next chunk, or, once the chunks are
    /// all sent, the listing's end (`from_seq == to_seq`, the stamp it was
    /// started at).
    pub next: ViewCursor,
    /// The bytes the chunks take listed on the page ([`listed_bytes`]), of
    /// [`VIEW_PAGE_BYTES`].
    pub spent: usize,
}

/// An entity list held for a listing being paged ([`ViewFeed::hold_entities`]).
#[derive(Clone, PartialEq, Eq, Debug)]
struct HeldEntities {
    viewer: Viewer,
    /// The list's serial: the viewer's own count of the lists it was held
    /// ([`ViewFeed::hold_entities`]), which an entity cursor names it by. A
    /// viewer's own count, so a cursor says nothing of another's listings.
    list: u64,
    /// The listing's two stamps, which the cursor carries too.
    from_seq: u64,
    to_seq: u64,
    entities: EntityList,
}

/// What one listing pages once its chunks are sent: its entities and, after
/// them, the contacts the seat remembers (`GetViewResponse.remembered`; M7's
/// `sense2-seen`) and what it heard (`GetViewResponse.heard`; M8's `ears3`). One
/// list, so one offset pages them all and no page is cut from two readings of the
/// world.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EntityList {
    /// Shared, so a page borrows the list rather than copying it.
    items: std::sync::Arc<[Json]>,
    /// How many of `items`, from the first, are entities.
    entities: usize,
    /// How many are entities or remembered contacts: what was heard follows.
    contacts: usize,
}

/// The rows one page lists, of each kind ([`EntityList::split`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Listed<'a> {
    /// The entities.
    pub entities: &'a [Json],
    /// The remembered contacts.
    pub remembered: &'a [Json],
    /// What was heard.
    pub heard: &'a [Json],
}

impl Listed<'_> {
    /// A page that lists nothing.
    pub const NONE: Listed<'static> = Listed {
        entities: &[],
        remembered: &[],
        heard: &[],
    };
}

impl EntityList {
    /// `entities`, after them `remembered`, and last `heard`.
    #[must_use]
    pub fn new(mut entities: Vec<Json>, remembered: Vec<Json>, heard: Vec<Json>) -> EntityList {
        let count = entities.len();
        entities.extend(remembered);
        let contacts = entities.len();
        entities.extend(heard);
        EntityList {
            items: std::sync::Arc::from(entities),
            entities: count,
            contacts,
        }
    }

    /// Every item, the entities first.
    #[must_use]
    pub fn items(&self) -> &[Json] {
        &self.items
    }

    /// The items from `start` up to `end`, each kind apart, or `None` when the list
    /// holds no such run.
    #[must_use]
    pub fn split(&self, start: usize, end: usize) -> Option<Listed<'_>> {
        let run = self.items.get(start..end)?;
        let up_to = |mark: usize| mark.saturating_sub(start).min(run.len());
        let (contacts, heard) = run.split_at(up_to(self.contacts));
        let (entities, remembered) = contacts.split_at(up_to(self.entities));
        Some(Listed {
            entities,
            remembered,
            heard,
        })
    }
}

/// One viewer's count of the entity lists it was held: the next serial.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct HeldSerial {
    viewer: Viewer,
    next: u64,
}

/// The last shot of one gun in this Push, as each viewer may be told it
/// (decisions-log item 289): the tick it last fired, and for each seat the
/// tick it last fired where a sensor that tells that seat covered it. One bit
/// per seat of a witness set, so eight seats, as [`crate::feed::Witnesses`]
/// holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct LastShot {
    /// The asset whose weapon fired ([`pharmakos_sim::knowledge::AssetId::raw`]).
    asset: u32,
    /// The tick it last fired.
    any: Tick,
    /// For each seat id, the tick it last fired in that seat's sight.
    seen: [Option<Tick>; 8],
}

/// The derived view state for one hosted match.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ViewFeed {
    /// Zero until a match is attached: a cursor can then never be mistaken for
    /// one of a view that exists.
    view_id: u64,
    /// How many times this feed has been attached. Part of the view's id, so
    /// that a second attach over the same world mints a different one --
    /// which is what makes T17's restore stale every outstanding cursor.
    attaches: u64,
    /// Set on a resumed match's feed, before its one attach: a value no
    /// earlier process of this match minted a view with
    /// ([`ViewFeed::resumed_after`]). `None` for a new match, whose identity
    /// bytes are exactly what they were before T17.
    resumed_after: Option<u64>,
    seq: u64,
    /// The generated map, encoded once, one entry per chunk in chunk order.
    generated: Vec<Vec<u8>>,
    /// The stamp at which each chunk's **world** bytes last changed.
    changed_at: Vec<u64>,
    /// Every chunk that has ever been written, ascending and unique.
    modified: Vec<u32>,
    modified_flag: Vec<bool>,
    viewers: Vec<ViewerState>,
    /// Every standing wall voxel of the world, read once per world tick and
    /// shared by every viewer's walls in that tick ([`ViewFeed::standing_walls`]),
    /// keyed by the view's id and the world's tick.
    standing_walls: Option<StandingWalls>,
    /// How many times the world's modified chunks were read for wall voxels:
    /// counted work, for the cost of the view (S3's `probw`).
    wall_scans: u64,
    /// The entity lists of listings being paged, oldest first, at most
    /// [`MAX_HELD_ENTITY_LISTS`] (S3's `outcap`).
    held: Vec<HeldEntities>,
    /// Each viewer's next held-list serial.
    held_serials: Vec<HeldSerial>,
    /// The last shot of each gun that fired in this Push and who saw it
    /// (decisions-log item 289), one slot an armed row
    /// ([`pharmakos_sim::world::World::shot_slot`]): sized as the Push opens
    /// ([`ViewFeed::open_push_shots`]), so a tick writes a shot without
    /// allocating, and never full, since a row holds one gun at a time and a
    /// new generation's gun takes its slot.
    shots: Vec<Option<LastShot>>,
    /// The challenges passed this Push at each Stake (M5's `study4`;
    /// `StakeStudy.challenges_passed`): a Stake's raw beacon id and its
    /// count, in the order each was first counted, emptied as each Push
    /// opens ([`ViewFeed::open_push_challenges`]). A sealed save's Push
    /// replays from its start, so the count is never saved.
    challenges: Vec<(u32, u32)>,
}

/// The standing wall voxels of one world tick of one view.
#[derive(Clone, PartialEq, Eq, Debug)]
struct StandingWalls {
    view_id: u64,
    tick: u32,
    voxels: Vec<(u8, [i32; 3])>,
}

/// A wall a viewer was last shown as a group of wall voxels: its handle and
/// the handle's number, the seat whose material the voxels are, and the
/// voxels.
#[derive(Clone, PartialEq, Eq, Debug)]
struct ShownWall {
    number: u64,
    handle: String,
    seat: u8,
    voxels: BTreeSet<[i32; 3]>,
}

impl ViewFeed {
    /// A feed with no match behind it.
    #[must_use]
    pub const fn new() -> ViewFeed {
        ViewFeed {
            view_id: 0,
            attaches: 0,
            resumed_after: None,
            seq: 0,
            generated: Vec::new(),
            changed_at: Vec::new(),
            modified: Vec::new(),
            modified_flag: Vec::new(),
            viewers: Vec::new(),
            standing_walls: None,
            wall_scans: 0,
            held: Vec::new(),
            held_serials: Vec::new(),
            shots: Vec::new(),
            challenges: Vec::new(),
        }
    }

    /// Mark this feed as a **resumed** match's, before its attach.
    ///
    /// The attach count alone is not enough across processes: a resumed
    /// process builds a fresh feed and attaches it once, over the same match
    /// id, seed and map as the dead process's first attach, so without this
    /// the two views would have the same id and a cursor or entity handle from
    /// the dead process would be read as one of this view's. `generation` is
    /// a value no earlier process of this match minted a view under: the host
    /// loop passes the audit log's last sequence number, which every process
    /// that answered a single call has moved past, because the host loop
    /// flushes a resumed process's `resumed` line before it serves anything.
    /// It is still not a clock and not entropy, so a replay of the same inputs
    /// mints the same id.
    pub fn resumed_after(&mut self, generation: u64) {
        self.resumed_after = Some(generation);
    }

    /// Take the generated map and open a view over it.
    ///
    /// Called by [`crate::surface::Surface::attach`], and by nothing else.
    /// Every cursor issued before it is
    /// [`crate::error::Code::StaleSnapshot`] afterwards, because the view id
    /// is minted here.
    ///
    /// # What the id is made of, and why all four
    ///
    /// The match's **id** and **seed** are what make a cursor match-tied:
    /// hand one to another match and it is refused rather than read as a
    /// place in a world nobody meant. The chunk **count** is the map's own
    /// shape, so a cursor cannot survive into a view of a different size even
    /// if the first two ever repeated. And the **attach count** is what T17
    /// needs: a restore re-attaches the *same* match id, the same seed and
    /// the same map, and every cursor a client is holding still has to go
    /// stale, because [`ViewFeed::seq`] starts again at one and a cursor
    /// carrying a larger `from_seq` would match nothing for ever.
    ///
    /// It is a digest rather than a counter for the first reason, not the
    /// last: a counter would make the first view of every match the same view.
    /// Nothing here reads a clock or any entropy, so a match replayed from the
    /// same inputs mints the same id -- which is what lets a golden hold a
    /// rendered cursor.
    ///
    /// The whole map is encoded once: 288 chunks at the skeleton's size, a few
    /// hundred kilobytes of runs, and every keyframe of the match is served
    /// from it without touching the world again.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the store's own chunk count names
    /// a chunk it holds no bytes for, or does not fit this host's `usize`: a
    /// keyframe built over either would draw a hole as if it were air.
    pub fn attach(
        &mut self,
        voxels: &VoxelStore,
        match_id: &str,
        match_seed: u64,
    ) -> Result<(), Error> {
        let count = voxels.chunk_count();
        let slots = slot(count)?;
        let mut generated: Vec<Vec<u8>> = Vec::with_capacity(slots);
        for chunk in 0..count {
            let raw = voxels.chunk_bytes(chunk).ok_or_else(|| {
                Error::internal(said!(
                    "the voxel store counts {} chunks and holds no bytes for chunk {}",
                    count,
                    chunk
                ))
            })?;
            generated.push(chunk_rle::encode(raw.as_slice()));
        }
        self.attaches = self.attaches.saturating_add(1);
        let mut identity: Vec<u8> = Vec::with_capacity(match_id.len().saturating_add(32));
        identity.extend_from_slice(match_id.as_bytes());
        // A separator, so that ("m-1", 2) and ("m-12", ...) cannot run into
        // one another: a match id is variable width and the rest is not.
        identity.push(0);
        identity.extend_from_slice(&match_seed.to_le_bytes());
        identity.extend_from_slice(&u64::from(count).to_le_bytes());
        identity.extend_from_slice(&self.attaches.to_le_bytes());
        // A resumed process's views are never the dead process's: see
        // `resumed_after`. Appended only then, so a new match's identity
        // bytes -- and every golden that holds a rendered cursor -- are
        // unchanged.
        if let Some(generation) = self.resumed_after {
            identity.push(1);
            identity.extend_from_slice(&generation.to_le_bytes());
        }
        self.view_id = pharmakos_sim::digest(&identity) | 1;
        self.seq = 1;
        self.generated = generated;
        self.changed_at = vec![0; slots];
        self.modified = Vec::new();
        self.modified_flag = vec![false; slots];
        self.viewers = Vec::new();
        // Every cursor goes stale with the view, an entity cursor too.
        self.held = Vec::new();
        self.held_serials = Vec::new();
        // No gun has fired in a view just attached.
        self.shots = Vec::new();
        Ok(())
    }

    /// True when a match has been attached.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.view_id != 0
    }

    /// The view's match-tied id.
    #[must_use]
    pub const fn view_id(&self) -> u64 {
        self.view_id
    }

    /// The feed's own monotonic stamp.
    #[must_use]
    pub const fn seq(&self) -> u64 {
        self.seq
    }

    /// Move the stamp on, because something a viewer can see may have changed.
    ///
    /// Once per stepped tick, and once per attach, phase change and fog-policy
    /// change. Bumping too often costs a recomputation; bumping too seldom
    /// loses a change, so this is called from the places that cannot be missed
    /// rather than from the places that are interesting -- and
    /// [`ViewFeed::refresh`] moves a viewer's own stamp when its sight has
    /// moved, which is the backstop for a caller that changed the policy and
    /// did not.
    pub const fn bump(&mut self) {
        if self.view_id != 0 {
            self.seq = self.seq.saturating_add(1);
        }
    }

    /// Record that these chunks' world bytes changed at the current stamp.
    ///
    /// `settled` is [`VoxelStore::settled`], which is the sim's own answer to
    /// "which chunks did this tick write" -- ascending, unique, and refreshed
    /// inside the tick that wrote them.
    pub fn stamp(&mut self, settled: &[u32]) {
        for chunk in settled {
            let Ok(index) = usize::try_from(*chunk) else {
                continue;
            };
            if let Some(slot) = self.changed_at.get_mut(index) {
                *slot = self.seq;
            }
            if matches!(self.modified_flag.get(index), Some(false)) {
                if let Some(flag) = self.modified_flag.get_mut(index) {
                    *flag = true;
                }
                self.modified.push(*chunk);
                // Ascending, because every listing this feed produces is, and
                // because the key IS the chunk index so the order is total.
                self.modified.sort_unstable();
            }
        }
    }

    /// How many chunks have ever been written.
    #[must_use]
    pub fn modified(&self) -> usize {
        self.modified.len()
    }

    /// Bring one viewer's entitled bytes up to date.
    ///
    /// **This is the only place a [`Vision`] exists in the view's life**, and
    /// that is deliberate: `Surface::step` takes none -- its signature is
    /// T15's and does not move -- so the tick can stamp *which* chunks changed
    /// and nothing else. What a particular viewer may see of that change is
    /// worked out here, inside the `get_view` call that asked.
    ///
    /// Two reasons to recompute a chunk, and the second is the one that makes
    /// the unlock free: the world wrote it since this viewer last looked, or
    /// the viewer's own sight changed -- a beacon gained or lost, a cable cut
    /// or joined, the fog policy lifted. Since lines of sight (M7's `sense1a`)
    /// a write to one chunk can open or close a line onto another, so any write
    /// since this viewer last looked recomputes every modified chunk for it, as a sight
    /// change does; and, unlike a sight change, moves no stamp of its own:
    /// the tick that wrote it already moved the stamp past this viewer's
    /// cursor, and only a chunk whose bytes really change for the viewer is
    /// stamped, so a write it cannot see changes nothing it is sent.
    ///
    /// `told` is what the viewer's seat was told of the ground. The key of
    /// `sight` covers its columns, and its cable is compared here, so news of
    /// either is sent when it is told. `None` for a spectator, and for a seat
    /// told nothing.
    ///
    /// # A sight change moves the viewer's own stamp
    ///
    /// A recomputed chunk is stamped with the viewer's **current** stamp, and
    /// [`ViewFeed::page`] delivers a chunk only when that stamp is strictly
    /// later than the cursor's. A viewer already caught up therefore carries
    /// that very stamp, and a sight change that moved no stamp would
    /// recompute its chunks into `changed_at == from_seq` and deliver them
    /// **never**. Every caller does bump before it changes the policy, but an
    /// invariant that lives in three call sites is an invariant with a hole
    /// in it, so the bump is here as well: a sight that differs from the one
    /// this viewer was last refreshed at moves the stamp before anything is
    /// stamped with it. It is the viewer's own, since a cursor carries it: on a
    /// shared one, a seat would read from its own cursors when another seat's
    /// sensors moved or it was told of the ground.
    ///
    /// # Errors
    ///
    /// As [`entitled_bytes`], and [`crate::error::Code::Internal`] for a
    /// modified chunk the attached map does not hold.
    pub fn refresh<V: Vision>(
        &mut self,
        viewer: Viewer,
        sight: Sight,
        voxels: &VoxelStore,
        vision: &V,
        told: Option<&ToldGround<'_>>,
    ) -> Result<(), Error> {
        let index = slot_of(&mut self.viewers, viewer);
        let ViewFeed {
            seq,
            generated,
            changed_at,
            modified,
            viewers,
            ..
        } = self;
        let state = viewers.get_mut(index).ok_or_else(|| {
            Error::internal("the view feed lost the viewer slot it had just made")
        })?;
        // A viewer seeing this feed for the first time needs no new stamp: it
        // has no cursor yet, and its keyframe is stamped with whatever the feed
        // is on. A viewer whose sight *moved* does: see the note above.
        let moved = state.sight != sight
            || match told {
                Some(told) => state.cable != told.cable,
                None => !state.cable.is_empty(),
            };
        if state.refreshed_at != 0 && moved {
            state.sight_moves = state.sight_moves.saturating_add(1);
        }
        let own = state.stamp(*seq);
        // Any write since this viewer last looked, wherever it landed.
        let mut ground_moved = false;
        for chunk in modified.iter() {
            let stamp = changed_at
                .get(slot(*chunk)?)
                .copied()
                .ok_or_else(|| unmapped(*chunk))?;
            ground_moved |= stamp > state.refreshed_at;
        }
        let whole = moved || state.refreshed_at == 0 || ground_moved;
        let eyes = Eyes {
            seat: match viewer {
                Viewer::Seat(seat) => Some(seat),
                Viewer::Spectator { .. } | Viewer::Admin => None,
            },
            unfogged: sight.unfogged,
            vision,
            told,
        };
        if whole {
            state.seen = Some(seen_cells(voxels, &eyes)?);
        }

        for chunk in modified.iter() {
            let index = slot(*chunk)?;
            let written = changed_at
                .get(index)
                .copied()
                .is_some_and(|stamp| stamp > state.refreshed_at);
            if !whole && !written {
                continue;
            }
            let base = generated
                .get(index)
                .map(Vec::as_slice)
                .ok_or_else(|| unmapped(*chunk))?;
            let bytes = entitled_bytes(*chunk, voxels, base, &eyes)?;
            if let Some(at) = state.entitled.iter().position(|held| held.chunk == *chunk) {
                if let Some(held) = state.entitled.get_mut(at)
                    && held.bytes != bytes
                {
                    held.bytes = bytes;
                    held.changed_at = own;
                }
            } else {
                // A chunk entering this viewer's list for the FIRST time has
                // not necessarily changed for it. A world edit the viewer
                // cannot see leaves the entitled bytes exactly the generated
                // ones -- and stamping those with the current stamp would put
                // the chunk in the viewer's next delta, whose mere presence
                // would say "something happened over there". So the stamp is
                // zero unless the bytes really differ from the map everybody
                // already has.
                let changed_at = if bytes == base { 0 } else { own };
                state.entitled.push(Entitled {
                    chunk: *chunk,
                    bytes,
                    changed_at,
                });
                // Ascending, because every listing this feed produces is.
                state.entitled.sort_unstable_by_key(|held| held.chunk);
            }
        }
        state.sight = sight;
        if moved {
            state.cable = match told {
                Some(told) => told.cable.clone(),
                None => BTreeMap::new(),
            };
        }
        state.refreshed_at = *seq;
        Ok(())
    }

    /// Which of the map's cells `viewer` has seen, as it was last refreshed.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a viewer never refreshed.
    pub fn seen_cells(&self, viewer: Viewer) -> Result<&SeenCells, Error> {
        self.refreshed(viewer)?.seen.as_ref().ok_or_else(unmade)
    }

    /// What the feed holds for `viewer`.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a viewer never refreshed.
    fn refreshed(&self, viewer: Viewer) -> Result<&ViewerState, Error> {
        self.viewers
            .iter()
            .find(|state| state.viewer == viewer)
            .ok_or_else(unmade)
    }

    /// One page of the view for a viewer that has been refreshed.
    ///
    /// `cursor` is `None` for a keyframe. The listing is every chunk of the
    /// map for a keyframe and, for a delta, exactly the modified chunks whose
    /// bytes **for this viewer** changed after the cursor's `from_seq`.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a viewer never refreshed, and for a
    /// listed chunk the attached map does not hold, or whose origin the store
    /// cannot place.
    pub fn page(
        &self,
        viewer: Viewer,
        cursor: Option<ViewCursor>,
        voxels: &VoxelStore,
    ) -> Result<ViewPage, Error> {
        let state = self.refreshed(viewer)?;
        let now = state.stamp(self.seq);
        let (from_seq, to_seq, start) = match cursor {
            None => (0, now, 0),
            // A place in the listing's entities: its chunks are all sent.
            Some(held) if held.entities.is_some() => {
                return Ok(ViewPage {
                    chunks: Vec::new(),
                    complete: true,
                    next: ViewCursor {
                        view_id: self.view_id,
                        from_seq: held.to_seq,
                        to_seq: held.to_seq,
                        index: 0,
                        entities: None,
                    },
                    spent: 0,
                });
            }
            Some(held) if held.index == 0 => (held.from_seq, now, 0),
            Some(held) => (held.from_seq, held.to_seq, held.index),
        };

        let listing: Vec<u32> = if from_seq == 0 {
            (start..voxels.chunk_count()).collect()
        } else {
            state
                .entitled
                .iter()
                .filter(|held| held.changed_at > from_seq && held.chunk >= start)
                .map(|held| held.chunk)
                .collect()
        };

        let mut chunks: Vec<(Voxel, Vec<u8>)> = Vec::new();
        let mut spent: usize = 0;
        let mut next: Option<u32> = None;
        for chunk in listing {
            let bytes = self.bytes_for(state, chunk)?;
            let [x, y, z] = voxels.chunk_origin(chunk).ok_or_else(|| unmapped(chunk))?;
            let origin = Voxel { x, y, z };
            // Measured as the wire spells it, where it sits in the answer.
            let cost = listed_bytes(&chunk_json(origin, &bytes));
            // The first chunk of a page always goes through: no chunk comes
            // near the budget (`MAX_CHUNK_LISTED_BYTES`), so this only says a
            // page is never empty while chunks are waiting.
            if !chunks.is_empty() && spent.saturating_add(cost) > VIEW_PAGE_BYTES {
                next = Some(chunk);
                break;
            }
            spent = spent.saturating_add(cost);
            chunks.push((origin, bytes));
        }

        Ok(match next {
            Some(index) => ViewPage {
                chunks,
                complete: false,
                next: ViewCursor {
                    view_id: self.view_id,
                    from_seq,
                    to_seq,
                    index,
                    entities: None,
                },
                spent,
            },
            None => ViewPage {
                chunks,
                complete: true,
                // The stamp the listing STARTED at, not the one the feed is on
                // now: see [`ViewCursor`]'s own doc for why that is the
                // difference between a chunk being re-sent and a chunk being
                // lost.
                next: ViewCursor {
                    view_id: self.view_id,
                    from_seq: to_seq,
                    to_seq,
                    index: 0,
                    entities: None,
                },
                spent,
            },
        })
    }

    /// Hold `entities`, the list a listing's entities are paged from once its
    /// chunks are all sent and the list does not fit the page (S3's
    /// `outcap`), and answer the place its next page starts at.
    ///
    /// Named by a serial, the viewer's own count of the lists it was held, so
    /// two readers of one viewer (the client paging, an advisor reading as the
    /// same seat) each hold their own list and never cancel one another, and a
    /// cursor says nothing of another viewer's listings. Past
    /// [`HELD_ENTITY_LISTS_PER_VIEWER`] that viewer's oldest list goes, and a
    /// cursor into it is stale ([`ViewFeed::held_entities`]); no viewer's
    /// lists evict another's.
    pub fn hold_entities(
        &mut self,
        viewer: Viewer,
        from_seq: u64,
        to_seq: u64,
        entities: EntityList,
        offset: u32,
    ) -> EntityPlace {
        let list = if let Some(serial) = self
            .held_serials
            .iter_mut()
            .find(|serial| serial.viewer == viewer)
        {
            let list = serial.next;
            serial.next = serial.next.wrapping_add(1);
            list
        } else {
            self.held_serials.push(HeldSerial { viewer, next: 1 });
            0
        };
        self.held.push(HeldEntities {
            viewer,
            list,
            from_seq,
            to_seq,
            entities,
        });
        while self
            .held
            .iter()
            .filter(|held| held.viewer == viewer)
            .count()
            > HELD_ENTITY_LISTS_PER_VIEWER
        {
            if let Some(oldest) = self.held.iter().position(|held| held.viewer == viewer) {
                self.held.remove(oldest);
            }
        }
        EntityPlace { list, offset }
    }

    /// The held list an entity cursor pages, for this viewer and this
    /// listing, shared: the page borrows it.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::StaleSnapshot`] when no such list is held: it
    /// was paged to its end, this viewer has held
    /// [`HELD_ENTITY_LISTS_PER_VIEWER`] newer ones since, or it is another
    /// viewer's. The client's answer is a keyframe, as for any cursor the view
    /// no longer has.
    pub fn held_entities(&self, viewer: Viewer, cursor: ViewCursor) -> Result<EntityList, Error> {
        let Some(place) = cursor.entities else {
            return Err(Error::internal(
                "an entity page was asked for with a cursor into the listing's chunks",
            ));
        };
        self.held
            .iter()
            .find(|held| {
                held.viewer == viewer
                    && held.list == place.list
                    && held.from_seq == cursor.from_seq
                    && held.to_seq == cursor.to_seq
            })
            .map(|held| held.entities.clone())
            .ok_or_else(|| {
                Error::stale_snapshot(
                    "that cursor pages an entity list this view no longer holds; ask for a \
                     keyframe",
                )
            })
    }

    /// Let go of a held list once its last page is sent: this viewer's list
    /// of this serial, and no other.
    pub fn release_entities(&mut self, viewer: Viewer, list: u64) {
        self.held
            .retain(|held| !(held.viewer == viewer && held.list == list));
    }

    /// Hold what a scratch copy of this feed holds
    /// (`crate::surface::InProcess::scratch_view`): every other part of the
    /// feed is put back as it was before the scratch call, and its held
    /// entity lists and their serials are what the scratch call left, so an
    /// advisor can page its own listing's entities across calls as a socket
    /// can, and no serial is minted twice.
    pub fn keep_held_of(&mut self, scratch: &mut ViewFeed) {
        self.held = std::mem::take(&mut scratch.held);
        self.held_serials = std::mem::take(&mut scratch.held_serials);
    }

    /// A feed of its own for `viewer`, copied from this one: the `serial`th the
    /// Push view's test switch makes (`crate::unreported`).
    ///
    /// It holds what this feed holds of the world and of that viewer, so the
    /// viewer's names for things carry over, and nothing of any other viewer.
    /// Its view id is its own, made from this one's and the serial, so a cursor
    /// of either is stale to the other; the held entity lists stay with the
    /// view whose cursors page them.
    #[must_use]
    pub fn copy_for(&self, viewer: Viewer, serial: u64) -> ViewFeed {
        let mut copy = self.clone();
        copy.viewers.retain(|state| state.viewer == viewer);
        copy.held = Vec::new();
        copy.held_serials = Vec::new();
        let mut identity: Vec<u8> = b"unreported".to_vec();
        identity.extend_from_slice(&self.view_id.to_le_bytes());
        identity.extend_from_slice(&serial.to_le_bytes());
        copy.view_id = pharmakos_sim::digest(&identity) | 1;
        copy
    }

    /// How many entity lists the feed holds.
    #[must_use]
    pub const fn held_count(&self) -> usize {
        self.held.len()
    }

    /// The bytes one chunk goes on the wire as for this viewer: its entitled
    /// bytes when the chunk has ever been written, and the generated chunk
    /// otherwise.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a chunk the attached map does not
    /// hold.
    fn bytes_for(&self, state: &ViewerState, chunk: u32) -> Result<Vec<u8>, Error> {
        if let Some(held) = state
            .entitled
            .iter()
            .find(|entitled| entitled.chunk == chunk)
        {
            return Ok(held.bytes.clone());
        }
        self.generated
            .get(slot(chunk)?)
            .cloned()
            .ok_or_else(|| unmapped(chunk))
    }

    /// A listing of entities for `viewer` begins. Nothing is gathered for
    /// `fired`: a gun is told against this viewer's last complete listing
    /// ([`ViewFeed::fired`]).
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the viewer's slot is lost.
    pub fn begin_listing(&mut self, viewer: Viewer) -> Result<(), Error> {
        self.slot(viewer).map(|_| ())
    }

    /// A Push opens: no gun has fired in it yet, and a slot is kept for each
    /// of `room` armed rows ([`pharmakos_sim::world::World::shot_room`]), so
    /// remembering a shot on a tick allocates nothing.
    pub fn open_push_shots(&mut self, room: usize) {
        self.shots.clear();
        self.shots.resize(room, None);
    }

    /// Empty the Push's challenge counts, with room for one row a beacon of
    /// the world's table, so counting a Stake allocates nothing.
    pub fn open_push_challenges(&mut self, room: usize) {
        self.challenges.clear();
        self.challenges.reserve(room);
    }

    /// One more challenge passed this Push at the Stake whose raw beacon id
    /// is `beacon` ([`crate::surface::Surface`]'s `note_study`).
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a count past a `u32`.
    pub fn note_challenge(&mut self, beacon: u32) -> Result<(), Error> {
        match self.challenges.iter_mut().find(|(at, _)| *at == beacon) {
            Some((_, count)) => {
                *count = count.checked_add(1).ok_or_else(|| {
                    Error::internal("more challenges passed at a Stake than a count holds")
                })?;
            }
            None => self.challenges.push((beacon, 1)),
        }
        Ok(())
    }

    /// The challenges passed this Push at the Stake whose raw beacon id is
    /// `beacon`: 0 where none was.
    #[must_use]
    pub fn challenges_passed(&self, beacon: u32) -> u32 {
        match self.challenges.iter().find(|(at, _)| *at == beacon) {
            Some((_, count)) => *count,
            None => 0,
        }
    }

    /// The gun `asset`, in its row's `slot`, fired on `tick`, told to the
    /// seats in `witnesses` (decisions-log item 289): its last shot, and each
    /// witness's. The gun's own seat is among them while the gun is in touch
    /// (M7's `sense2-push`). A gun of a new generation in the row takes the slot.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a slot past the ones the Push
    /// opened with: the sim and the gateway disagreeing about its rows.
    pub fn note_shot(
        &mut self,
        (slot, asset): (usize, u32),
        tick: Tick,
        witnesses: crate::feed::Witnesses,
    ) -> Result<(), Error> {
        let room = self.shots.len();
        let entry = self.shots.get_mut(slot).ok_or_else(|| {
            Error::internal(said!(
                "a shot's slot {} is past the {} the Push opened with",
                slot,
                room
            ))
        })?;
        let last = match entry {
            Some(held) if held.asset == asset => held,
            _ => entry.insert(LastShot {
                asset,
                any: tick,
                seen: [None; 8],
            }),
        };
        last.any = tick;
        for (seat, seen) in (0_u8..).zip(last.seen.iter_mut()) {
            if witnesses.contains(SeatId::new(seat)) {
                *seen = Some(tick);
            }
        }
        Ok(())
    }

    /// Whether `viewer` is told that the gun `asset`, in its row's `slot`,
    /// fired since its last complete listing (`ViewEntity.fired`;
    /// decisions-log item 289): a shot after that listing, at a tick when a
    /// sensor that tells the viewer covered the gun's place as the tick settled
    /// (a world line's witness test) or when the gun was the viewer's own and
    /// in touch, or for a viewer whose fog is lifted when it is told, as a
    /// world line is read; every shot for a spectator with no fog; none for a
    /// spectator with fog or the admin, and none at a viewer's first listing.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the viewer's slot is lost.
    pub fn fired(
        &mut self,
        viewer: Viewer,
        (slot, asset): (usize, u32),
        fog: &crate::fog::FogPolicy,
    ) -> Result<bool, Error> {
        let Some(since) = self.slot(viewer)?.listed_at else {
            return Ok(false);
        };
        let Some(Some(last)) = self.shots.get(slot) else {
            return Ok(false);
        };
        if last.asset != asset {
            return Ok(false);
        }
        let told = match viewer {
            Viewer::Seat(seat) if fog.unfogged(seat) => Some(last.any),
            Viewer::Seat(seat) => last.seen.get(usize::from(seat.raw())).copied().flatten(),
            Viewer::Spectator { nofog: true } => Some(last.any),
            Viewer::Spectator { nofog: false } | Viewer::Admin => None,
        };
        Ok(told.is_some_and(|tick| tick > since))
    }

    /// `viewer`'s listing of entities, begun at the world's tick `now`, is
    /// complete: the next listing tells shots after it ([`ViewFeed::fired`]).
    /// A listing counts once the gateway has built it, whether or not the
    /// client fetches every page of it.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the viewer's slot is lost.
    pub fn end_listing(&mut self, viewer: Viewer, now: Tick) -> Result<(), Error> {
        self.slot(viewer)?.listed_at = Some(now);
        Ok(())
    }

    /// This viewer's state, made on first sight of it.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the slot just made is not there.
    fn slot(&mut self, viewer: Viewer) -> Result<&mut ViewerState, Error> {
        let index = slot_of(&mut self.viewers, viewer);
        self.viewers
            .get_mut(index)
            .ok_or_else(|| Error::internal("the view feed lost the viewer slot it had just made"))
    }

    /// This viewer's opaque handle for a unit, minted on first sighting.
    ///
    /// **A dense table row id is a count.** One visible enemy drone carrying
    /// the id `u_812` would tell a seat that the match has made eight hundred
    /// units, which is a number no answer of this gateway reports and no seat
    /// may derive. So a handle counts what *this viewer* has seen, which is by
    /// construction something it already knows.
    ///
    /// # Errors
    ///
    /// As [`ViewFeed::foreign_beacon_name`].
    pub fn unit_handle(&mut self, viewer: Viewer, id: u32) -> Result<String, Error> {
        ViewFeed::handle(&mut self.viewers, viewer, u64::from(id), Space::Unit)
    }

    /// This viewer's opaque handle for a wreck, `w_N`, minted on first sight
    /// by the wreck's id. As [`ViewFeed::unit_handle`].
    ///
    /// # Errors
    ///
    /// As [`ViewFeed::unit_handle`].
    pub fn wreck_handle(&mut self, viewer: Viewer, id: u32) -> Result<String, Error> {
        ViewFeed::handle(&mut self.viewers, viewer, u64::from(id), Space::Wreck)
    }

    /// This viewer's opaque handle for a cable, `c_N`, minted on first sight
    /// by its two ends (S4's slice 3). As [`ViewFeed::unit_handle`]: a cable
    /// is named by the Stakes it joins, which stay its ends for as long as it
    /// is listed.
    ///
    /// # Errors
    ///
    /// As [`ViewFeed::unit_handle`].
    pub fn cable_handle(
        &mut self,
        viewer: Viewer,
        ends: [pharmakos_sim::tables::BeaconId; 2],
    ) -> Result<String, Error> {
        ViewFeed::handle(&mut self.viewers, viewer, cable_key(ends), Space::Cable)
    }

    /// This viewer's opaque handle for a shell in flight, `p_N`, minted on
    /// first sight. A shell has no id of its own in the sim's table (its rows
    /// compact as shells land), so it is keyed by what makes it one shell
    /// ([`ShellKey`]).
    ///
    /// # Errors
    ///
    /// As [`ViewFeed::unit_handle`].
    pub fn shell_handle(&mut self, viewer: Viewer, key: ShellKey) -> Result<String, Error> {
        let index = slot_of(&mut self.viewers, viewer);
        let state = self.viewers.get_mut(index).ok_or_else(|| {
            Error::internal("the view feed lost the viewer slot it had just made")
        })?;
        if let Some((_, handle)) = state.shells.iter().find(|(held, _)| *held == key) {
            return Ok(handle.clone());
        }
        let number = state.shells_minted.checked_add(1).ok_or_else(|| {
            Error::internal("this viewer has been given more shell handles than u64 counts")
        })?;
        state.shells_minted = number;
        let handle = format!("p_{number}");
        state.shells.push((key, handle.clone()));
        Ok(handle)
    }

    /// Forget this viewer's handles for shells no longer in flight, so the
    /// table holds what is in the air rather than every shell of the match.
    /// A landed shell's number is never minted again.
    pub fn forget_landed_shells(&mut self, viewer: Viewer, live: &[ShellKey]) {
        if let Some(state) = self.viewers.iter_mut().find(|state| state.viewer == viewer) {
            state.shells.retain(|(key, _)| live.contains(key));
        }
    }

    /// This viewer's opaque handle for one of its own wall targets (or any,
    /// for a no-fog spectator), `l_N`, minted on first sight (S3's `probw`).
    /// A wall is voxels and has no id in any table, so it is keyed by what
    /// makes the target one wall ([`WallKey`]), which only its own seat is
    /// told; the number counts the walls this viewer has been shown.
    ///
    /// # Errors
    ///
    /// As [`ViewFeed::unit_handle`].
    pub fn wall_handle(&mut self, viewer: Viewer, key: WallKey) -> Result<String, Error> {
        let index = slot_of(&mut self.viewers, viewer);
        let state = self.viewers.get_mut(index).ok_or_else(|| {
            Error::internal("the view feed lost the viewer slot it had just made")
        })?;
        if let Some((_, handle)) = state.walls.iter().find(|(held, _)| *held == key) {
            return Ok(handle.clone());
        }
        let (_, handle) = mint_wall(state)?;
        state.walls.push((key, handle.clone()));
        Ok(handle)
    }

    /// This viewer's handles for `groups`, walls it is shown as groups of the
    /// wall voxels it sees, each `(seat, voxels)`, in order (S3's `probw`).
    ///
    /// Keyed by what **this viewer** has seen and nothing of the owner's, and
    /// within one seat's material only: a group takes the **lowest-numbered**
    /// handle among the groups of its seat this viewer was last shown that
    /// share a voxel with it and that no earlier group of this answer took;
    /// otherwise it is given a new `l_N`. The groups come in the order of
    /// their least voxel, so:
    ///
    /// * two walls that **join** keep the lower of their two handles, and the
    ///   other is never given again to this viewer (numbers only grow);
    /// * a wall that **splits** keeps its handle on the part holding its least
    ///   voxel, and every other part takes a new one;
    /// * a wall this viewer **stops seeing** is forgotten, and takes a new
    ///   handle when it is seen again;
    /// * a voxel position that turns into another seat's wall never carries
    ///   the first seat's handle;
    /// * no handle is given twice in one answer.
    ///
    /// The groups are then what this viewer was last shown.
    ///
    /// # Errors
    ///
    /// As [`ViewFeed::unit_handle`].
    pub fn wall_group_handles(
        &mut self,
        viewer: Viewer,
        groups: &[(u8, BTreeSet<[i32; 3]>)],
    ) -> Result<Vec<String>, Error> {
        let index = slot_of(&mut self.viewers, viewer);
        let state = self.viewers.get_mut(index).ok_or_else(|| {
            Error::internal("the view feed lost the viewer slot it had just made")
        })?;
        let mut last: Vec<Option<ShownWall>> = core::mem::take(&mut state.wall_groups)
            .into_iter()
            .map(Some)
            .collect();
        let mut handles: Vec<String> = Vec::with_capacity(groups.len());
        let mut shown: Vec<ShownWall> = Vec::with_capacity(groups.len());
        for (seat, group) in groups {
            let carried = last
                .iter()
                .enumerate()
                .filter_map(|(at, slot)| {
                    slot.as_ref()
                        .filter(|held| held.seat == *seat && !held.voxels.is_disjoint(group))
                        .map(|held| (held.number, at))
                })
                .min()
                .and_then(|(_, at)| last.get_mut(at).and_then(Option::take));
            let (number, handle) = match carried {
                Some(held) => (held.number, held.handle),
                None => mint_wall(state)?,
            };
            handles.push(handle.clone());
            shown.push(ShownWall {
                number,
                handle,
                seat: *seat,
                voxels: group.clone(),
            });
        }
        state.wall_groups = shown;
        Ok(handles)
    }

    /// Every standing wall voxel of `world`, `(builder seat, voxel)`,
    /// ascending: read from the chunks written since generation (the
    /// generator lays no wall) once per world tick of this view, and shared
    /// by every viewer's walls in that tick, since a wall voxel changes only
    /// when the world steps and a restore attaches a new view (S3's `probw`).
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a chunk the store lists as
    /// modified and does not hold, or a voxel past `i32`'s coordinates.
    pub fn standing_walls(
        &mut self,
        world: &pharmakos_sim::world::World,
    ) -> Result<Vec<(u8, [i32; 3])>, Error> {
        let tick = world.tick().raw();
        if let Some(held) = self
            .standing_walls
            .as_ref()
            .filter(|held| held.view_id == self.view_id && held.tick == tick)
        {
            return Ok(held.voxels.clone());
        }
        let voxels = scan_standing_walls(world)?;
        self.wall_scans = self.wall_scans.checked_add(1).ok_or_else(|| {
            Error::internal("the view feed has read wall voxels more times than u64 counts")
        })?;
        self.standing_walls = Some(StandingWalls {
            view_id: self.view_id,
            tick,
            voxels: voxels.clone(),
        });
        Ok(voxels)
    }

    /// How many times the world's modified chunks have been read for wall
    /// voxels: counted work, read by the cost tests.
    #[must_use]
    pub const fn wall_scans(&self) -> u64 {
        self.wall_scans
    }

    /// This viewer's opaque handle for a structure. As [`ViewFeed::unit_handle`].
    ///
    /// # Errors
    ///
    /// As [`ViewFeed::unit_handle`].
    pub fn structure_handle(&mut self, viewer: Viewer, id: u32) -> Result<String, Error> {
        ViewFeed::handle(&mut self.viewers, viewer, u64::from(id), Space::Structure)
    }

    /// This viewer's name for the beacon at `row` of `world`'s table.
    ///
    /// A seat's **own** beacon is its `b_NN`, the beacon's per-seat ordinal,
    /// so a seat's core is `b_00` (decisions-log item 127 (13)). **Anybody
    /// else's** is an `e_NN`, counting from `e_01` (`docs/design/targeting.md`,
    /// "Names"). A seat's `e_NN` is minted only where a Lull opens, from the
    /// sim's sighting table (`Surface::name_sightings`), and a save carries the
    /// table a seat holds, which a resume puts back before anything is minted
    /// (`ViewFeed::restore_foreign_beacon_names`; S3's plan, E1); a beacon it
    /// holds none for yet is drawn under a `v_N` view handle. A
    /// spectator's and the lobby's, which no report reads, are minted the
    /// first time each is shown. Either way the number counts what this viewer
    /// already knows, so no name tells a seat how many beacons another has
    /// placed. A spectator and the lobby own no beacon, so every beacon is an
    /// `e_NN` to them.
    ///
    /// A seat's `e_NN` is never re-minted on a resume, unlike the unit and
    /// structure handles (the module docs): it reaches the verifier's scope,
    /// as the key of a sighting (`Surface::verifier_scope`), and an Attack
    /// target written with one is pinned by it at the seal, so a resume that
    /// renamed one would aim a carried playbook at another beacon
    /// (`tests/handles.rs`). It still reaches no hashed state: the sim answers
    /// one with `no_target`.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a row the beacon table does not
    /// hold, and as [`ViewFeed::foreign_beacon_name`].
    pub fn beacon_name(
        &mut self,
        viewer: Viewer,
        world: &pharmakos_sim::world::World,
        row: usize,
    ) -> Result<String, Error> {
        let beacons = world.beacons();
        let missing = || Error::internal(said!("the beacon table has no row {}", row));
        let owner = beacons.seats().get(row).copied().ok_or_else(missing)?;
        if let Viewer::Seat(seat) = viewer
            && owner == seat.raw()
        {
            let ordinal = beacons.ordinals().get(row).copied().ok_or_else(missing)?;
            return Ok(pharmakos_sim::tables::own_beacon_name(ordinal));
        }
        let id = beacons.ids().get(row).copied().ok_or_else(missing)?;
        self.seen_beacon_name(viewer, id)
    }

    /// This viewer's name for another seat's beacon by its id, as
    /// [`ViewFeed::beacon_name`] gives it by its row: a beacon a seat
    /// remembers may have fallen and its row been given to another since.
    ///
    /// # Errors
    ///
    /// As [`ViewFeed::foreign_beacon_name`].
    pub(crate) fn seen_beacon_name(&mut self, viewer: Viewer, id: u32) -> Result<String, Error> {
        match viewer {
            // A seat's `e_NN` is minted only where a Lull opens
            // (`Surface::name_sightings`), so a call made in a Push cannot
            // change the names a report reads. A beacon it holds no name for
            // yet is drawn under a view handle, `v_N`, which reaches nothing
            // but the camera.
            Viewer::Seat(_) => match self.foreign_beacon_handle(viewer, id) {
                Some(name) => Ok(name),
                None => self.beacon_view_handle(viewer, id),
            },
            Viewer::Spectator { .. } | Viewer::Admin => self.foreign_beacon_name(viewer, id),
        }
    }

    /// This viewer's view handle for another seat's beacon it holds no
    /// `e_NN` for yet: `v_N`, minted the first time the view draws it, as a
    /// unit's `u_N` is. It names nothing to any method but `get_view`, and is
    /// never a report's: the beacon takes its `e_NN` at the next Lull.
    ///
    /// # Errors
    ///
    /// As [`ViewFeed::foreign_beacon_name`].
    fn beacon_view_handle(&mut self, viewer: Viewer, id: u32) -> Result<String, Error> {
        let index = slot_of(&mut self.viewers, viewer);
        let state = self.viewers.get_mut(index).ok_or_else(|| {
            Error::internal("the view feed lost the viewer slot it had just made")
        })?;
        if let Some((_, handle)) = state.unnamed.iter().find(|(held, _)| *held == id) {
            return Ok(handle.clone());
        }
        let number = state.unnamed.len().checked_add(1).ok_or_else(|| {
            Error::internal("this viewer holds more view handles than usize counts")
        })?;
        let handle = format!("v_{number}");
        state.unnamed.push((id, handle.clone()));
        Ok(handle)
    }

    /// This viewer's `e_NN` for another seat's beacon by its id, minted the
    /// first time it is asked, as [`ViewFeed::beacon_name`] mints one.
    ///
    /// By id rather than by row, because a beacon a seat **remembers** may
    /// have died and its row been given to another since (S2's plan, E1): the
    /// id, generation and all, names the beacon that was seen, and the handle
    /// the seat knows it by stays that beacon's.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when this viewer already holds more
    /// handles than a `u32` counts.
    pub fn foreign_beacon_name(&mut self, viewer: Viewer, id: u32) -> Result<String, Error> {
        let index = slot_of(&mut self.viewers, viewer);
        let state = self.viewers.get_mut(index).ok_or_else(|| {
            Error::internal("the view feed lost the viewer slot it had just made")
        })?;
        if let Some((_, name)) = state.beacons.iter().find(|(held, _)| *held == id) {
            return Ok(name.clone());
        }
        if state.beacons.len() >= MAX_FOREIGN_HANDLES {
            return Err(Error::internal(said!(
                "this viewer holds {} beacon handles, as many as one may",
                MAX_FOREIGN_HANDLES
            )));
        }
        let number = u32::try_from(state.beacons.len())
            .ok()
            .and_then(|held| held.checked_add(1))
            .ok_or_else(|| {
                Error::internal("this viewer holds more beacon handles than u32 counts")
            })?;
        let name = pharmakos_sim::tables::foreign_beacon_name(number);
        state.beacons.push((id, name.clone()));
        Ok(name)
    }

    /// Every `e_NN` this viewer holds, with the beacon id each names, in the
    /// order they were minted: what a save keeps (S3's plan, E1). Read-only.
    #[must_use]
    pub fn foreign_beacon_names(&self, viewer: Viewer) -> Vec<(u32, String)> {
        self.viewers
            .iter()
            .find(|state| state.viewer == viewer)
            .map(|state| state.beacons.clone())
            .unwrap_or_default()
    }

    /// Put back the `e_NN` table a save kept for this viewer, before anything
    /// mints one: the names it held are its names again, in the order they
    /// were minted, and the next one minted counts on from them (S3's plan,
    /// E1). Called by [`crate::surface::Surface::resume`], and by nothing
    /// else.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::InvalidArgument`] when the viewer already holds a
    /// handle -- a table goes back before any is minted, or the two would
    /// disagree -- when `names` is not `e_01` up, one handle a beacon, or when
    /// it holds more than [`MAX_FOREIGN_HANDLES`].
    pub fn restore_foreign_beacon_names(
        &mut self,
        viewer: Viewer,
        names: &[(u32, String)],
    ) -> Result<(), Error> {
        let index = slot_of(&mut self.viewers, viewer);
        let state = self.viewers.get_mut(index).ok_or_else(|| {
            Error::internal("the view feed lost the viewer slot it had just made")
        })?;
        if !state.beacons.is_empty() {
            return Err(Error::invalid(
                "a saved handle table goes back before any handle is minted",
            ));
        }
        if names.len() > MAX_FOREIGN_HANDLES {
            return Err(Error::invalid(said!(
                "a saved handle table holds {} handles, past the {} a viewer \
                 may",
                names.len(),
                MAX_FOREIGN_HANDLES
            )));
        }
        let mut restored: Vec<(u32, String)> = Vec::with_capacity(names.len());
        let mut seen: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
        for (id, name) in names {
            let number = u32::try_from(restored.len())
                .ok()
                .and_then(|held| held.checked_add(1))
                .ok_or_else(|| Error::invalid("a saved handle table longer than u32 counts"))?;
            if *name != pharmakos_sim::tables::foreign_beacon_name(number) || !seen.insert(*id) {
                return Err(Error::invalid(
                    "a saved handle table is `e_01` up, one handle a beacon",
                ));
            }
            restored.push((*id, name.clone()));
        }
        state.beacons = restored;
        Ok(())
    }

    /// The handle this viewer already holds for another seat's beacon `id`,
    /// or `None` when it holds none. Read-only: it mints nothing.
    #[must_use]
    pub fn foreign_beacon_handle(&self, viewer: Viewer, id: u32) -> Option<String> {
        self.viewers
            .iter()
            .find(|state| state.viewer == viewer)?
            .beacons
            .iter()
            .find(|(held, _)| *held == id)
            .map(|(_, name)| name.clone())
    }

    /// The id of the beacon this viewer was shown under the handle `name`, or
    /// `None` when it was shown none by that handle. Read-only: it mints
    /// nothing.
    #[must_use]
    pub fn foreign_beacon_id(&self, viewer: Viewer, name: &str) -> Option<u32> {
        self.viewers
            .iter()
            .find(|state| state.viewer == viewer)?
            .beacons
            .iter()
            .find(|(_, held)| held == name)
            .map(|(id, _)| *id)
    }

    /// The row of `world`'s beacon table a name names **for this viewer**, or
    /// `None`.
    ///
    /// A `b_NN` names the viewer's own beacon with that ordinal, and only a
    /// seat owns beacons. An `e_NN` names the beacon this viewer was shown
    /// under that handle, and nothing else: a handle never shown to this
    /// viewer names nothing, so a guess answers exactly as an absent beacon
    /// does.
    #[must_use]
    pub fn beacon_row(
        &self,
        viewer: Viewer,
        world: &pharmakos_sim::world::World,
        name: &str,
    ) -> Option<usize> {
        let beacons = world.beacons();
        match pharmakos_sim::tables::parse_beacon_name(name)? {
            pharmakos_sim::tables::BeaconName::Own(ordinal) => match viewer {
                Viewer::Seat(seat) => beacons.row_of_ordinal(seat, ordinal),
                Viewer::Spectator { .. } | Viewer::Admin => None,
            },
            pharmakos_sim::tables::BeaconName::Foreign(number) => {
                let wanted = pharmakos_sim::tables::foreign_beacon_name(number);
                let state = self.viewers.iter().find(|state| state.viewer == viewer)?;
                let (id, _) = state.beacons.iter().find(|(_, held)| *held == wanted)?;
                // Through the id's own row, checked by generation (S2's plan,
                // E1): a beacon since freed, or its row reused, names nothing.
                beacons
                    .row_of(pharmakos_sim::tables::BeaconId::new(*id))
                    .ok()
                    .map(pharmakos_sim::ids::Row::index)
            }
        }
    }

    fn handle(
        viewers: &mut Vec<ViewerState>,
        viewer: Viewer,
        id: u64,
        space: Space,
    ) -> Result<String, Error> {
        let index = slot_of(viewers, viewer);
        let state = viewers.get_mut(index).ok_or_else(|| {
            Error::internal("the view feed lost the viewer slot it had just made")
        })?;
        let (prefix, table) = match space {
            Space::Unit => ("u_", &mut state.units),
            Space::Structure => ("s_", &mut state.structures),
            Space::Wreck => ("w_", &mut state.wrecks),
            Space::Cable => ("c_", &mut state.cables),
        };
        if let Some((_, handle)) = table.iter().find(|(held, _)| *held == id) {
            return Ok(handle.clone());
        }
        let number = table.len().checked_add(1).ok_or_else(|| {
            Error::internal("this viewer holds more entity handles than usize counts")
        })?;
        let handle = format!("{prefix}{number}");
        table.push((id, handle.clone()));
        Ok(handle)
    }
}

/// Which of a viewer's handle spaces a handle is minted in: one prefix each,
/// so no two kinds of thing share a name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Space {
    /// A unit, `u_N`.
    Unit,
    /// A structure, a ruin included, `s_N`: a structure keeps its handle when
    /// it turns into a ruin.
    Structure,
    /// A wreck, `w_N`.
    Wreck,
    /// A cable, `c_N` (S4's slice 3).
    Cable,
}

/// A cable's key among a viewer's handles: its two ends' beacon ids, the
/// lower first as the sim names it, packed into one number.
fn cable_key(ends: [pharmakos_sim::tables::BeaconId; 2]) -> u64 {
    (u64::from(ends[0].raw()) << 32) | u64::from(ends[1].raw())
}

/// What makes one shell in flight one shell: its firer, with the id's
/// generation, the tick it was fired on, the tick it lands on and the point
/// it was aimed at, raw. Two shots of one weapon can land on one tick (a far
/// shot and a nearer one a cooldown later), and a moving firer's two shots
/// can even share a landing tick and an aim, but one firer fires one weapon
/// once a tick, so with the fire tick the key is unique among the shells in
/// the air.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShellKey {
    /// The firer, an `AssetId` raw value.
    pub firer: u32,
    /// The tick it was fired on.
    pub fired_at: u32,
    /// The tick it lands on.
    pub lands_at: u32,
    /// The point it was aimed at, raw Q16.16.
    pub aim: [i32; 3],
}

/// What makes one of the owner's wall targets one wall: the seat, its box of
/// columns and its top. A Build target's row moves as the table keeps its
/// `(beacon, kind)` order, so the row is not the key, and neither is the
/// beacon: targets of one seat with one box and one top are one wall of
/// voxels, whichever beacons wrote them. Read only for the owner and a no-fog
/// spectator.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WallKey {
    /// The seat whose wall it is: two of its beacons whose targets give one
    /// box and one top are one wall, and either target dropped leaves the
    /// key as it was.
    pub seat: u8,
    /// The box's lowest column, `[x, y]`.
    pub min: [i16; 2],
    /// The box's highest column, `[x, y]`.
    pub max: [i16; 2],
    /// The highest voxel the box fills.
    pub top: i16,
}

/// A new wall handle for this viewer, `l_N`, counting every wall handle it
/// has been given of either kind, so none is minted twice.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] past `u64`'s count.
fn mint_wall(state: &mut ViewerState) -> Result<(u64, String), Error> {
    let number = state.walls_minted.checked_add(1).ok_or_else(|| {
        Error::internal("this viewer has been given more wall handles than u64 counts")
    })?;
    state.walls_minted = number;
    Ok((number, format!("l_{number}")))
}

/// Every standing wall voxel of `world`, `(builder seat, voxel)`, ascending
/// by seat and then voxel, read from the modified chunks.
///
/// # Errors
///
/// As [`ViewFeed::standing_walls`].
fn scan_standing_walls(world: &pharmakos_sim::world::World) -> Result<Vec<(u8, [i32; 3])>, Error> {
    let voxels = world.voxels();
    let edge = pharmakos_sim::voxels::CHUNK_EDGE_I32;
    let off_the_map =
        || Error::internal("a modified chunk's voxel lies past the map's coordinates");
    let mut out: Vec<(u8, [i32; 3])> = Vec::new();
    for chunk in voxels.modified_indices() {
        let (Some([ox, oy, oz]), Some(bytes)) =
            (voxels.chunk_origin(chunk), voxels.chunk_bytes(chunk))
        else {
            return Err(Error::internal(said!(
                "the voxel store lists chunk {} as modified and holds no such chunk",
                chunk
            )));
        };
        for (index, byte) in (0_i32..).zip(bytes.iter()) {
            let Some((seat, _)) = pharmakos_sim::voxels::Material::from_raw(*byte).wall_of() else {
                continue;
            };
            let (x, rest) = (index.rem_euclid(edge), index.div_euclid(edge));
            let (y, z) = (rest.rem_euclid(edge), rest.div_euclid(edge));
            out.push((
                seat.raw(),
                [
                    ox.checked_add(x).ok_or_else(off_the_map)?,
                    oy.checked_add(y).ok_or_else(off_the_map)?,
                    oz.checked_add(z).ok_or_else(off_the_map)?,
                ],
            ));
        }
    }
    out.sort_unstable();
    Ok(out)
}

/// This viewer's slot, made on first sight of it.
///
/// A `Vec` walked in order rather than a map: a handful of viewers, and no
/// hash container anywhere near this crate's state (AGENTS.md section 4.4).
fn slot_of(viewers: &mut Vec<ViewerState>, viewer: Viewer) -> usize {
    if let Some(found) = viewers.iter().position(|state| state.viewer == viewer) {
        return found;
    }
    viewers.push(ViewerState::new(viewer));
    viewers.len().saturating_sub(1)
}

/// Who a view is composed for, and by what it is shown the ground.
struct Eyes<'a, V: Vision> {
    /// The viewer's seat; `None` for a spectator.
    seat: Option<SeatId>,
    unfogged: bool,
    /// What the seat sees now.
    vision: &'a V,
    /// What the seat was told of the ground; `None` for a spectator, and for a
    /// seat told nothing.
    told: Option<&'a ToldGround<'a>>,
}

impl<V: Vision> Eyes<'_, V> {
    /// The column at `(x, y)` as the seat was last told it stood, what waits
    /// its turn included; `None` for one it was told nothing of.
    fn told(&self, x: i32, y: i32) -> Option<Column> {
        let ground = &self.told?.ground;
        let column = ground.grid().column(x, y)?;
        ground
            .queued(column)
            .or_else(|| ground.told(column))
            .map(|learnt| learnt.what)
    }
}

/// The map's cells as `eyes` has seen them: every one for a viewer the fog is
/// lifted for; else those the seat was told it has seen, and those whose
/// middle column it sees now, which is how the commander's are seen until it
/// tells them.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a map with more cells than a cell's id
/// can name.
fn seen_cells<V: Vision>(voxels: &VoxelStore, eyes: &Eyes<'_, V>) -> Result<SeenCells, Error> {
    let [size_x, size_y, _] = voxels.size();
    let edge = CELL_VOXELS.unsigned_abs();
    let (width, rows) = (size_x.div_ceil(edge), size_y.div_ceil(edge));
    let half = CELL_VOXELS.div_euclid(2);
    let middle = |cell: u32| {
        i32::try_from(cell)
            .ok()
            .and_then(|cell| cell.checked_mul(CELL_VOXELS)?.checked_add(half))
            .ok_or_else(|| Error::internal(said!("a map {} cells long", cell)))
    };
    let mut cells: Vec<u8> = Vec::new();
    for row in 0..rows {
        let y = middle(row)?;
        for cell in 0..width {
            let x = middle(cell)?;
            let seen = match eyes.seat {
                _ if eyes.unfogged => true,
                None => false,
                Some(seat) => {
                    let id = cell_of([x, y])
                        .ok_or_else(|| Error::internal("a cell of the map has no id"))?;
                    eyes.told.is_some_and(|told| told.ground.has_seen(id))
                        || eyes.vision.ground_shown_from(seat, x, y).is_some()
                }
            };
            cells.push(u8::from(seen));
        }
    }
    Ok(SeenCells { width, cells })
}

/// The voxels of one layer of a chunk, and so the step from a voxel of it to
/// the one above (`x + 32y + 1024z`, item 92).
const LAYER: usize = 1024;

/// One chunk's bytes as `eyes` is entitled to them, run-length encoded.
///
/// Built by **inclusion**: the answer starts from the generated map -- which
/// every viewer is entitled to whole (decisions-log item 107 (1)) -- and a
/// column is drawn over it only where the seat sees it now or was told of it.
/// Nothing is ever redacted out of a current byte, because a redaction has to
/// know what it is hiding and a mistake in one is a leak.
///
/// A column the seat sees is drawn as it stands from its open face up, by a
/// line of sight to its top surface (M7's `sense1a`), so a wall is never drawn
/// as a top with its foot hidden and a tunnel under ground nobody opened is
/// never drawn. One it does not see is drawn as it was told it stood
/// ([`as_told`]), and one it was told nothing of as the map made it. The vision
/// is asked once a column, and only where the world or the seat's ground has it
/// otherwise than the map made it.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the store holds no bytes or no origin
/// for a chunk the feed lists as modified, or when the generated chunk the
/// feed encoded at attach does not decode to a whole chunk. Each was once a
/// silent fallback -- the generated map, or a chunk of zeros, which is air
/// (the carry of decisions-log item 145 (5)) -- and each would have drawn a
/// hole, or hidden an edit, as if it were the map.
fn entitled_bytes<V: Vision>(
    chunk: u32,
    voxels: &VoxelStore,
    generated: &[u8],
    eyes: &Eyes<'_, V>,
) -> Result<Vec<u8>, Error> {
    let world = voxels.chunk_bytes(chunk).ok_or_else(|| unmapped(chunk))?;
    let Some(seat) = eyes.seat else {
        // A spectator with no fog sees the world whole; one with fog, no
        // sight, and the policy has not lifted: the generated map and nothing
        // of what happened to it.
        return Ok(if eyes.unfogged {
            chunk_rle::encode(world.as_slice())
        } else {
            generated.to_vec()
        });
    };
    let made = chunk_rle::decode(generated).map_err(|error| {
        Error::internal(said!(
            "chunk {}'s generated bytes, encoded at attach, do not decode: {}",
            pharmakos_proto::json::grammar::escaped(&format!("{chunk}")),
            pharmakos_proto::json::grammar::escaped(&format!("{error:?}"))
        ))
    })?;
    let [ox, oy, oz] = voxels.chunk_origin(chunk).ok_or_else(|| unmapped(chunk))?;

    // The columns that stand otherwise than the map made them.
    let mut changed = [false; LAYER];
    for (now, made) in world.chunks(LAYER).zip(made.chunks(LAYER)) {
        if now != made {
            for (changed, (now, made)) in changed.iter_mut().zip(now.iter().zip(made)) {
                *changed |= now != made;
            }
        }
    }

    let mut out = made.clone();
    for (offset, (at, changed)) in (0_i32..).zip(changed.iter().enumerate()) {
        // A chunk's origin plus 31 is a voxel of the map: neither sum overflows.
        let (x, y) = (
            ox.saturating_add(offset & 31),
            oy.saturating_add(offset >> 5_i32),
        );
        // Lifted fog shows every column as it stands.
        let told = if eyes.unfogged { None } else { eyes.told(x, y) };
        if !changed && told.is_none() {
            continue;
        }
        let shown_from = if eyes.unfogged {
            Some(i32::MIN)
        } else {
            eyes.vision.ground_shown_from(seat, x, y)
        };
        let column = out.iter_mut().skip(at).step_by(LAYER);
        let stands = world.iter().skip(at).step_by(LAYER);
        for (z, (out, now)) in (oz..).zip(column.zip(stands)) {
            let (now, made) = (Material::from_raw(*now), Material::from_raw(*out));
            let shown = if is_wall_of(now, seat) {
                // A seat's own wall is drawn to it wherever it stands
                // (decisions-log item 361 (3)): it is listed among its things,
                // and would otherwise be drawn as the ground it was built on.
                now
            } else if now.cable_of() == Some(seat) && shown_from.is_some() {
                now
            } else {
                match (shown_from, told) {
                    (Some(floor), _) if z >= floor && now.cable_of().is_some() => {
                        ground_of_cable(voxels, made, [x, y, z])?
                    }
                    (Some(floor), _) if z >= floor => now,
                    (None, Some(told)) => as_told(told, seat, made, z),
                    (Some(_), _) | (None, None) => made,
                }
            };
            *out = shown.raw();
        }
    }
    draw_the_cable(&mut out, [ox, oy, oz], seat, eyes);
    Ok(chunk_rle::encode(&out))
}

/// Draw `seat`'s own cable into the chunk at `origin`, whose bytes are `out`,
/// where the seat holds it to lie and does not see ([`ToldGround::cable`]).
fn draw_the_cable<V: Vision>(
    out: &mut [u8],
    [ox, oy, oz]: [i32; 3],
    seat: SeatId,
    eyes: &Eyes<'_, V>,
) {
    let (Some(told), Some(cable), false) = (eyes.told, Material::cable(seat), eyes.unfogged) else {
        return;
    };
    // A chunk's origin plus 31 is a voxel of the map: neither sum overflows.
    for (offset, at) in (0_i32..).zip(0..LAYER) {
        let (x, y) = (
            ox.saturating_add(offset & 31),
            oy.saturating_add(offset >> 5_i32),
        );
        let Some(z) = told.cable.get(&[x, y]) else {
            continue;
        };
        if eyes.vision.ground_shown_from(seat, x, y).is_some() {
            continue;
        }
        let lies = (oz..).zip(out.iter_mut().skip(at).step_by(LAYER));
        for (_, voxel) in lies.filter(|(here, _)| here == z) {
            *voxel = cable.raw();
        }
    }
}

/// Whether `material` is a wall `seat` built.
fn is_wall_of(material: Material, seat: SeatId) -> bool {
    material.wall_of().is_some_and(|(owner, _)| owner == seat)
}

/// The voxel at height `z` of a column `seat` was told stands as `told`, where
/// the map made it `made`: the generated column cut or filled to its height,
/// topped with what the seat was told lies there, and a wall from its footing.
///
/// A fill is dirt, which is what drones raise ground with; only its top was
/// told. A cable of the seat's own that it was told lies bare is drawn as one,
/// and one under the ground is [`draw_the_cable`]'s. A wall of its own is drawn
/// where it stands and nowhere else, so one it was told of is left out here.
fn as_told(told: Column, seat: SeatId, made: Material, z: i32) -> Material {
    let (top, footing) = (i32::from(told.top), i32::from(told.footing));
    let material = Material::from_raw(told.material);
    let own = is_wall_of(material, seat);
    // The footing is the top where there is no wall.
    if z > top || (own && z > footing) {
        return Material::AIR;
    }
    if !own && z > footing {
        return material;
    }
    if z == top && material.cable_of() == Some(seat) {
        return material;
    }
    if !own && z == top {
        return ground_beside(material, made);
    }
    made_or_filled(made)
}

/// What a seat is shown for another seat's cable in sight at `[x, y, z]`, where
/// the map made the voxel `made` (S4's slice 3; `holdfast.md`, sections 8 and
/// 13: "It cannot be seen by an enemy"), its fog lifted or not (decisions-log
/// item 269 (1)): the ground the cable took the place of, as far as what lies
/// under it tells ([`ground_beside`]). The seat's own ground is told by the same
/// rule ([`pharmakos_sim::ground::column_as_seen`]), so the voxel looks alike in
/// sight and out of it.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a cable with no ground under it.
fn ground_of_cable(
    voxels: &VoxelStore,
    made: Material,
    [x, y, z]: [i32; 3],
) -> Result<Material, Error> {
    let under = (0..z).rev().find_map(|z| {
        let under = voxels.get([x, y, z])?;
        (under.is_solid() && under.cable_of().is_none()).then_some(under)
    });
    // The bottom of every column is bedrock, which nothing removes.
    under
        .map(|under| ground_beside(under, made))
        .ok_or_else(|| Error::internal("a cable lies over no ground"))
}

/// A chunk index as a slot of the feed's per-chunk columns.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for an index past this host's `usize`,
/// which no map this project makes has.
fn slot(chunk: u32) -> Result<usize, Error> {
    usize::try_from(chunk)
        .map_err(|_| Error::internal(said!("chunk {} does not fit this host's usize", chunk)))
}

/// The refusal for a viewer the feed was never refreshed for.
fn unmade() -> Error {
    Error::internal("a view was paged for a viewer it was not made for")
}

/// The refusal for a chunk the feed or the store does not hold.
fn unmapped(chunk: u32) -> Error {
    Error::internal(said!(
        "chunk {} is listed by the view feed and not held by the map it was attached to",
        chunk
    ))
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_CHUNK_LISTED_BYTES, Sight, VIEW_PAGE_BYTES, ViewFeed, chunk_json, listed_bytes,
    };
    use crate::fog::{Blind, KnownVoxels, Viewer};
    use pharmakos_proto::chunk_rle;
    use pharmakos_proto::gp::v1::Voxel;
    use pharmakos_sim::tables::SeatId;
    use pharmakos_sim::voxels::{Material, VoxelStore};

    fn store() -> VoxelStore {
        let mut store = VoxelStore::new([64, 32, 32]).expect("a two-chunk store");
        // Something to see: a solid floor across both chunks.
        for y in 0..32_i32 {
            for x in 0..64_i32 {
                store.set([x, y, 0], Material::STONE);
            }
        }
        let mut digests = pharmakos_sim::chunks::ChunkDigests::new(store.chunk_count());
        store.settle(&mut digests);
        store
    }

    fn open() -> (ViewFeed, VoxelStore) {
        let store = store();
        let mut feed = ViewFeed::new();
        feed.attach(&store, "m-0001", 7).expect("attached");
        (feed, store)
    }

    fn sight(unfogged: bool) -> Sight {
        Sight { unfogged, key: 0 }
    }

    #[test]
    fn a_keyframe_carries_every_chunk_of_the_map() {
        let (mut feed, store) = open();
        let viewer = Viewer::Seat(SeatId::new(0));
        feed.refresh(viewer, sight(false), &store, &Blind, None)
            .expect("refreshed");
        let page = feed.page(viewer, None, &store).expect("a page");
        assert!(page.complete);
        assert_eq!(page.chunks.len(), 2, "a 64x32x32 map is two chunks");
        let origins: Vec<(i32, i32, i32)> = page
            .chunks
            .iter()
            .map(|(at, _)| (at.x, at.y, at.z))
            .collect();
        assert_eq!(origins, vec![(0, 0, 0), (32, 0, 0)]);
        for (_, bytes) in &page.chunks {
            assert_eq!(
                chunk_rle::decode(bytes).expect("a chunk").len(),
                chunk_rle::CHUNK_VOXELS
            );
        }
        assert!(feed.is_open());
        assert_eq!(feed.modified(), 0, "the generator's writes are pristine");
    }

    /// The id is the match's, and a second attach over the same world is a
    /// different view: T17's restore is what calls that, and every cursor a
    /// client is still holding has to go stale rather than page into a feed
    /// whose stamp has started again at one.
    #[test]
    fn a_re_attach_mints_a_different_view_than_the_attach_before_it() {
        let store = store();
        let mut feed = ViewFeed::new();
        feed.attach(&store, "m-0001", 7).expect("attached");
        let first = feed.view_id();
        feed.attach(&store, "m-0001", 7).expect("attached");
        let second = feed.view_id();
        assert_ne!(
            first, second,
            "a restore re-attaches the same match over the same map, and the cursors from \
             before it are still STALE_SNAPSHOT"
        );
        assert_eq!(feed.seq(), 1, "and the new view's stamp starts again");

        // And the same match attached from scratch elsewhere is the same
        // view, because nothing in the id is read from a clock: a replay of
        // the same inputs renders the same cursor.
        let mut again = ViewFeed::new();
        again.attach(&store, "m-0001", 7).expect("attached");
        assert_eq!(again.view_id(), first);

        // Another match is another view, on the id alone and on the seed
        // alone.
        let mut other = ViewFeed::new();
        other.attach(&store, "m-0002", 7).expect("attached");
        assert_ne!(other.view_id(), first);
        let mut seeded = ViewFeed::new();
        seeded.attach(&store, "m-0001", 8).expect("attached");
        assert_ne!(seeded.view_id(), first);
    }

    #[test]
    fn a_resumed_process_never_mints_the_dead_processs_view() {
        let store = store();
        // The dead process: a new match, attached once.
        let mut dead = ViewFeed::new();
        dead.attach(&store, "m-0001", 7).expect("attached");
        // The resumed process: a fresh feed, attached once over the same
        // match, seed and map -- the case the attach count cannot tell apart.
        let mut resumed = ViewFeed::new();
        resumed.resumed_after(3);
        resumed.attach(&store, "m-0001", 7).expect("attached");
        assert_ne!(
            resumed.view_id(),
            dead.view_id(),
            "a cursor from the dead process is stale in the resumed one"
        );
        // A second resume, after the first process wrote more of the log, is
        // a third view; the same resume replayed is the same view.
        let mut later = ViewFeed::new();
        later.resumed_after(9);
        later.attach(&store, "m-0001", 7).expect("attached");
        assert_ne!(later.view_id(), resumed.view_id());
        let mut replayed = ViewFeed::new();
        replayed.resumed_after(3);
        replayed.attach(&store, "m-0001", 7).expect("attached");
        assert_eq!(replayed.view_id(), resumed.view_id());
        // Even a resume at generation zero is not the new match's view.
        let mut zero = ViewFeed::new();
        zero.resumed_after(0);
        zero.attach(&store, "m-0001", 7).expect("attached");
        assert_ne!(zero.view_id(), dead.view_id());
    }

    #[test]
    fn an_edit_a_seat_cannot_see_never_reaches_it_as_a_delta() {
        let (mut feed, mut store) = open();
        let seat = SeatId::new(0);
        let viewer = Viewer::Seat(seat);
        feed.refresh(viewer, sight(false), &store, &Blind, None)
            .expect("refreshed");
        let caught_up = feed.page(viewer, None, &store).expect("a page").next;

        // A tick writes one voxel of chunk 0 that this blind seat cannot see.
        let mut digests = pharmakos_sim::chunks::ChunkDigests::new(store.chunk_count());
        store.set([4, 4, 0], Material::AIR);
        store.settle(&mut digests);
        feed.bump();
        feed.stamp(store.settled());
        assert_eq!(feed.modified(), 1);

        feed.refresh(viewer, sight(false), &store, &Blind, None)
            .expect("refreshed");
        let page = feed.page(viewer, Some(caught_up), &store).expect("a page");
        assert!(page.complete);
        assert!(
            page.chunks.is_empty(),
            "a delta whose presence said `something happened over there` is a leak"
        );
    }

    /// A write elsewhere can open a line onto a change made before it (M7's
    /// `sense1a`): column (4, 4)'s change is unseen when it is made and
    /// reaches no delta, and once a later write in the other chunk lets the
    /// seat see the column (as a crater on a ridge would), the next delta
    /// carries it, though the chunk it lies in was not written again.
    #[test]
    fn a_write_elsewhere_shows_a_change_it_opens_a_line_onto() {
        let (mut feed, mut store) = open();
        let seat = SeatId::new(0);
        let viewer = Viewer::Seat(seat);
        let blind = KnownVoxels::new();
        feed.refresh(viewer, sight(false), &store, &blind, None)
            .expect("refreshed");
        let start = feed.page(viewer, None, &store).expect("a page").next;
        let mut digests = pharmakos_sim::chunks::ChunkDigests::new(store.chunk_count());
        let mut write = |feed: &mut ViewFeed, store: &mut VoxelStore, at: [i32; 3]| {
            store.set(at, Material::STONE);
            store.settle(&mut digests);
            feed.bump();
            feed.stamp(store.settled());
        };
        write(&mut feed, &mut store, [4, 4, 1]);
        feed.refresh(viewer, sight(false), &store, &blind, None)
            .expect("refreshed");
        let unseen = feed.page(viewer, Some(start), &store).expect("a page");
        assert!(unseen.chunks.is_empty(), "unseen when made");
        write(&mut feed, &mut store, [40, 4, 1]);
        let mut opened = KnownVoxels::new();
        opened.see(seat, &Voxel { x: 4, y: 4, z: 0 });
        feed.refresh(viewer, sight(false), &store, &opened, None)
            .expect("refreshed");
        let page = feed
            .page(viewer, Some(unseen.next), &store)
            .expect("a page");
        let (_, bytes) = page
            .chunks
            .first()
            .expect("the first chunk, written before");
        let voxels = chunk_rle::decode(bytes).expect("a chunk");
        let index = 4_usize
            .saturating_add(4_usize.saturating_mul(32))
            .saturating_add(1024);
        assert_eq!(
            voxels.get(index).copied(),
            Some(Material::STONE.raw()),
            "the earlier change, now in sight"
        );
    }

    /// A write the seat cannot see moves no stamp it is sent beyond what the
    /// tick moved (M7's `sense1a`): the cursor after a tick with an unseen
    /// write is the cursor after a tick with none.
    #[test]
    fn an_unseen_write_moves_the_stamp_no_more_than_a_quiet_tick() {
        let seat = SeatId::new(0);
        let viewer = Viewer::Seat(seat);
        let mut vision = KnownVoxels::new();
        vision.see(seat, &Voxel { x: 4, y: 4, z: 0 });
        let cursor_after = |written: bool| {
            let (mut feed, mut store) = open();
            feed.refresh(viewer, sight(false), &store, &vision, None)
                .expect("refreshed");
            let start = feed.page(viewer, None, &store).expect("a page").next;
            let mut digests = pharmakos_sim::chunks::ChunkDigests::new(store.chunk_count());
            if written {
                store.set([40, 20, 1], Material::STONE);
            }
            store.settle(&mut digests);
            feed.bump();
            feed.stamp(store.settled());
            feed.refresh(viewer, sight(false), &store, &vision, None)
                .expect("refreshed");
            let page = feed.page(viewer, Some(start), &store).expect("a page");
            assert!(page.chunks.is_empty(), "nothing this seat sees changed");
            page.next
        };
        assert_eq!(cursor_after(true), cursor_after(false));
    }

    /// A changed column is shown whole or not at all (M7's `sense1a`): the
    /// seat sees column (4, 4)'s ground, so every changed voxel of it is
    /// shown, those above the one it saw included, and nothing changed in
    /// column (8, 8), whose ground it does not see.
    #[test]
    fn a_changed_column_is_shown_whole_or_not_at_all() {
        let (mut feed, mut store) = open();
        let seat = SeatId::new(0);
        let viewer = Viewer::Seat(seat);
        let mut vision = KnownVoxels::new();
        vision.see(seat, &Voxel { x: 4, y: 4, z: 0 });
        feed.refresh(viewer, sight(false), &store, &vision, None)
            .expect("refreshed");
        let caught_up = feed.page(viewer, None, &store).expect("a page").next;
        let mut digests = pharmakos_sim::chunks::ChunkDigests::new(store.chunk_count());
        for at in [[4, 4, 1], [4, 4, 2], [8, 8, 1]] {
            store.set(at, Material::STONE);
        }
        store.settle(&mut digests);
        feed.bump();
        feed.stamp(store.settled());
        feed.refresh(viewer, sight(false), &store, &vision, None)
            .expect("refreshed");
        let page = feed.page(viewer, Some(caught_up), &store).expect("a page");
        let (_, bytes) = page.chunks.first().expect("the chunk");
        let voxels = chunk_rle::decode(bytes).expect("a chunk");
        let at = |x: usize, y: usize, z: usize| {
            voxels
                .get(
                    x.saturating_add(y.saturating_mul(32))
                        .saturating_add(z.saturating_mul(1024)),
                )
                .copied()
        };
        let solid = Some(Material::STONE.raw());
        assert_eq!(
            (at(4, 4, 1), at(4, 4, 2)),
            (solid, solid),
            "the seen column, whole"
        );
        assert_eq!(
            at(8, 8, 1),
            Some(Material::AIR.raw()),
            "the unseen column, as generated"
        );
    }

    #[test]
    fn an_edit_a_seat_can_see_arrives_with_its_current_bytes() {
        let (mut feed, mut store) = open();
        let seat = SeatId::new(0);
        let viewer = Viewer::Seat(seat);
        let place = Voxel { x: 4, y: 4, z: 0 };
        let mut vision = KnownVoxels::new();
        vision.see(seat, &place);

        feed.refresh(viewer, sight(false), &store, &vision, None)
            .expect("refreshed");
        let caught_up = feed.page(viewer, None, &store).expect("a page").next;

        let mut digests = pharmakos_sim::chunks::ChunkDigests::new(store.chunk_count());
        store.set([4, 4, 0], Material::AIR);
        store.settle(&mut digests);
        feed.bump();
        feed.stamp(store.settled());

        feed.refresh(viewer, sight(false), &store, &vision, None)
            .expect("refreshed");
        let page = feed.page(viewer, Some(caught_up), &store).expect("a page");
        assert_eq!(page.chunks.len(), 1);
        let (_, bytes) = page.chunks.first().expect("the chunk");
        let voxels = chunk_rle::decode(bytes).expect("a chunk");
        let index = 4_usize
            .saturating_add(4_usize.saturating_mul(32))
            .saturating_add(0);
        assert_eq!(
            voxels.get(index).copied(),
            Some(Material::AIR.raw()),
            "the seat saw it happen"
        );
    }

    #[test]
    fn the_full_map_unlock_is_the_viewer_becoming_unfogged() {
        let (mut feed, mut store) = open();
        let viewer = Viewer::Seat(SeatId::new(0));
        feed.refresh(viewer, sight(false), &store, &Blind, None)
            .expect("refreshed");
        let caught_up = feed.page(viewer, None, &store).expect("a page").next;

        let mut digests = pharmakos_sim::chunks::ChunkDigests::new(store.chunk_count());
        store.set([40, 4, 0], Material::AIR);
        store.settle(&mut digests);
        feed.bump();
        feed.stamp(store.settled());
        feed.refresh(viewer, sight(false), &store, &Blind, None)
            .expect("refreshed");
        assert!(
            feed.page(viewer, Some(caught_up), &store)
                .expect("a page")
                .chunks
                .is_empty(),
            "fogged: nothing"
        );

        // The policy lifts. Nothing about the world changed.
        feed.bump();
        feed.refresh(viewer, sight(true), &store, &Blind, None)
            .expect("refreshed");
        let page = feed.page(viewer, Some(caught_up), &store).expect("a page");
        assert_eq!(page.chunks.len(), 1, "only the modified chunk pages out");
    }

    /// The same unlock, with the caller's bump left out: the feed stamps
    /// itself when a viewer's sight moves, so the delivery rule does not
    /// depend on three call sites remembering.
    #[test]
    fn a_sight_change_moves_the_stamp_even_when_the_caller_did_not() {
        let (mut feed, mut store) = open();
        let viewer = Viewer::Seat(SeatId::new(0));
        feed.refresh(viewer, sight(false), &store, &Blind, None)
            .expect("refreshed");
        let caught_up = feed.page(viewer, None, &store).expect("a page").next;

        let mut digests = pharmakos_sim::chunks::ChunkDigests::new(store.chunk_count());
        store.set([40, 4, 0], Material::AIR);
        store.settle(&mut digests);
        feed.bump();
        feed.stamp(store.settled());
        feed.refresh(viewer, sight(false), &store, &Blind, None)
            .expect("refreshed");
        let caught_up = feed
            .page(viewer, Some(caught_up), &store)
            .expect("a page")
            .next;
        assert_eq!(caught_up.from_seq, feed.seq(), "the viewer is caught up");

        // No bump here, which is the whole point of the test.
        feed.refresh(viewer, sight(true), &store, &Blind, None)
            .expect("refreshed");
        let page = feed.page(viewer, Some(caught_up), &store).expect("a page");
        assert_eq!(
            page.chunks.len(),
            1,
            "a caught-up cursor and a stamp that had not moved would have delivered nothing"
        );
    }

    #[test]
    fn a_handle_counts_what_this_viewer_has_seen_and_nothing_else() {
        let (mut feed, _store) = open();
        let viewer = Viewer::Seat(SeatId::new(0));
        assert_eq!(feed.unit_handle(viewer, 812).expect("a handle"), "u_1");
        assert_eq!(feed.unit_handle(viewer, 9).expect("a handle"), "u_2");
        assert_eq!(
            feed.unit_handle(viewer, 812).expect("a handle"),
            "u_1",
            "stable"
        );
        assert_eq!(feed.structure_handle(viewer, 400).expect("a handle"), "s_1");
        let other = Viewer::Seat(SeatId::new(1));
        assert_eq!(
            feed.unit_handle(other, 812).expect("a handle"),
            "u_1",
            "another viewer's numbering is its own"
        );
    }

    /// A keyframe wider than one page is paged, and the pages between them
    /// carry the stamp the listing started at.
    ///
    /// The golden seed's own map does **not** exercise this: 288 chunks of
    /// generated heightmap encode to about 200 KiB of runs, which is one page.
    /// So the case is made here, with the worst chunk the encoding has -- no
    /// two neighbours alike, three bytes a voxel, 96 KiB a chunk -- which is
    /// also the shape the page budget is counted in bytes for.
    #[test]
    fn the_largest_chunk_is_within_its_bound() {
        use pharmakos_proto::chunk_rle::{CHUNK_VOXELS, RUN_BYTES};
        // The run encoding's worst, every voxel its own run, at the widest
        // origin the wire can spell.
        let worst = vec![0xff_u8; CHUNK_VOXELS.saturating_mul(RUN_BYTES)];
        let origin = Voxel {
            x: i32::MIN,
            y: i32::MIN,
            z: i32::MIN,
        };
        let bytes = listed_bytes(&chunk_json(origin, &worst));
        assert!(
            bytes <= MAX_CHUNK_LISTED_BYTES,
            "{bytes} past {MAX_CHUNK_LISTED_BYTES}"
        );
        assert!(
            bytes.saturating_add(512) > MAX_CHUNK_LISTED_BYTES,
            "the bound is the measure, not a guess: {bytes} against {MAX_CHUNK_LISTED_BYTES}"
        );
    }

    /// The held entity lists are bounded: past `MAX_HELD_ENTITY_LISTS` the
    /// oldest goes and its cursor is stale; a list is its viewer's alone; a
    /// list paged to its end is let go.
    #[test]
    fn held_entity_lists_are_bounded_and_their_viewers() {
        use crate::error::Code;
        use crate::feed::ViewCursor;
        use pharmakos_proto::json::Json;
        let mut feed = ViewFeed::new();
        let viewer = Viewer::Seat(SeatId::new(0));
        let other = Viewer::Seat(SeatId::new(1));
        let cursor = |place| ViewCursor {
            view_id: 0,
            from_seq: 0,
            to_seq: 5,
            index: 0,
            entities: Some(place),
        };
        let list = |n: usize| {
            super::EntityList::new(
                vec![Json::Number(n.to_string()); 2],
                vec![Json::Null; 1],
                Vec::new(),
            )
        };
        let first = feed.hold_entities(viewer, 0, 5, list(0), 1);
        assert_eq!(
            feed.held_entities(viewer, cursor(first))
                .expect("held")
                .items()
                .len(),
            3
        );
        assert_eq!(
            feed.held_entities(other, cursor(first))
                .expect_err("another viewer's")
                .code(),
            Code::StaleSnapshot
        );
        // The same list held twice is two lists, each its own serial: two
        // readers of one viewer never cancel one another.
        let twin = feed.hold_entities(viewer, 0, 5, list(0), 1);
        assert_ne!(twin.list, first.list);
        feed.release_entities(viewer, twin.list);
        assert!(feed.held_entities(viewer, cursor(first)).is_ok(), "kept");

        // Another viewer filling its quota and more leaves this one's good.
        for n in 0..=super::HELD_ENTITY_LISTS_PER_VIEWER {
            let _ = feed.hold_entities(other, 0, 5, list(n), 1);
        }
        assert!(
            feed.held_entities(viewer, cursor(first)).is_ok(),
            "not evicted"
        );

        // Past this viewer's own quota, its oldest goes.
        for n in 1..=super::HELD_ENTITY_LISTS_PER_VIEWER {
            let _ = feed.hold_entities(viewer, 0, 5, list(n), 1);
        }
        assert_eq!(
            feed.held_entities(viewer, cursor(first))
                .expect_err("the oldest went")
                .code(),
            Code::StaleSnapshot
        );
        assert!(feed.held_count() <= super::MAX_HELD_ENTITY_LISTS);
        assert_eq!(
            feed.held_count(),
            super::HELD_ENTITY_LISTS_PER_VIEWER.saturating_mul(2)
        );
    }

    /// A run of a listing's items is split where its entities end, wherever the
    /// run starts, and a run the list does not hold is none.
    #[test]
    fn a_page_of_a_list_is_split_where_its_entities_end() {
        use pharmakos_proto::json::Json;
        let of = |names: &[&str]| -> Vec<Json> {
            names
                .iter()
                .map(|name| Json::String((*name).to_owned()))
                .collect()
        };
        let list = super::EntityList::new(of(&["a", "b"]), of(&["x", "y"]), of(&["h"]));
        let page = |start, end| {
            list.split(start, end)
                .map(|page| [page.entities, page.remembered, page.heard].map(<[Json]>::to_vec))
        };
        let three = |a: &[&str], b: &[&str], c: &[&str]| Some([of(a), of(b), of(c)]);
        assert_eq!(page(0, 5), three(&["a", "b"], &["x", "y"], &["h"]));
        assert_eq!(page(0, 1), three(&["a"], &[], &[]));
        assert_eq!(page(1, 3), three(&["b"], &["x"], &[]));
        assert_eq!(page(2, 4), three(&[], &["x", "y"], &[]));
        assert_eq!(page(3, 5), three(&[], &["y"], &["h"]));
        assert_eq!(page(4, 5), three(&[], &[], &["h"]));
        assert_eq!(page(5, 5), three(&[], &[], &[]));
        assert_eq!(page(2, 6), None);
        assert_eq!(page(3, 2), None);
    }

    /// `listed_bytes` is exactly what an item adds to the answer the gateway
    /// writes, measured against the writer itself at the depth a page's
    /// items sit.
    #[test]
    fn an_items_listed_bytes_are_what_it_adds_to_the_answer() {
        use pharmakos_proto::json::{Json, write};
        let item = chunk_json(
            Voxel {
                x: 32,
                y: -64,
                z: 0,
            },
            &[1, 2, 3, 4, 5],
        );
        let answer = |items: Vec<Json>| {
            write(&Json::Object(vec![(
                String::from("result"),
                Json::Object(vec![(String::from("chunks"), Json::Array(items))]),
            )]))
            .len()
        };
        let one = answer(vec![item.clone()]);
        let two = answer(vec![item.clone(), item.clone()]);
        assert_eq!(two.saturating_sub(one), listed_bytes(&item));
    }

    #[test]
    fn a_keyframe_wider_than_a_page_is_paged_in_ascending_chunk_order() {
        let mut store = VoxelStore::new([192, 32, 32]).expect("a six-chunk store");
        for z in 0..32_i32 {
            for y in 0..32_i32 {
                for x in 0..192_i32 {
                    let alternate = x.saturating_add(y).saturating_add(z) & 1;
                    if alternate == 1 {
                        store.set([x, y, z], Material::STONE);
                    }
                }
            }
        }
        let mut digests = pharmakos_sim::chunks::ChunkDigests::new(store.chunk_count());
        store.settle(&mut digests);

        let mut feed = ViewFeed::new();
        feed.attach(&store, "m-0001", 11).expect("attached");
        let viewer = Viewer::Seat(SeatId::new(0));
        feed.refresh(viewer, sight(false), &store, &Blind, None)
            .expect("refreshed");

        let mut pages = 0_u32;
        let mut delivered: Vec<i32> = Vec::new();
        let mut cursor = None;
        loop {
            let page = feed.page(viewer, cursor, &store).expect("a page");
            pages = pages.saturating_add(1);
            let spent: usize = page
                .chunks
                .iter()
                .map(|(origin, bytes)| listed_bytes(&chunk_json(*origin, bytes)))
                .sum();
            assert_eq!(spent, page.spent, "the page says what its chunks take");
            assert!(
                spent <= VIEW_PAGE_BYTES,
                "a page is cut at {VIEW_PAGE_BYTES} bytes as the wire spells its chunks"
            );
            for (origin, _) in &page.chunks {
                delivered.push(origin.x);
            }
            cursor = Some(page.next);
            if page.complete {
                break;
            }
            assert!(pages < 16, "a keyframe that never completes");
        }
        assert!(pages > 1, "six worst-case chunks do not fit one page");
        assert_eq!(
            delivered,
            vec![0, 32, 64, 96, 128, 160],
            "every chunk, once, in ascending chunk order"
        );
        let last = cursor.expect("a completing cursor");
        assert_eq!(last.from_seq, last.to_seq, "and the client is caught up");
        assert!(!last.is_keyframe());
    }

    #[test]
    fn a_keyframe_pages_and_the_completing_cursor_is_the_stamp_it_started_at() {
        let (mut feed, store) = open();
        let viewer = Viewer::Seat(SeatId::new(0));
        feed.refresh(viewer, sight(false), &store, &Blind, None)
            .expect("refreshed");
        let started = feed.seq();
        let page = feed.page(viewer, None, &store).expect("a page");
        assert!(page.complete, "two small chunks fit one page");
        assert_eq!(page.next.from_seq, started);
        assert_eq!(page.next.to_seq, started);
        assert_eq!(page.next.index, 0);
        assert!(!page.next.is_keyframe());
    }

    /// A column out of sight is the generated one cut or filled to the height
    /// the seat was told, topped with what lies there, a wall from its footing.
    #[test]
    fn a_column_out_of_sight_is_drawn_as_it_was_told() {
        use super::as_told;
        use pharmakos_sim::ground::Column;
        let (me, them) = (SeatId::new(0), SeatId::new(1));
        let stone = Material::STONE;
        let (air, dirt) = (Material::AIR, Material::DIRT);
        // Generated: stone up to 4 under a skin of dirt, air above 5.
        let made = |z: i32| match z {
            ..=4 => stone,
            5 => dirt,
            _ => air,
        };
        let drawn = |top: i16, footing: i16, material: Material| -> Vec<Material> {
            let told = Column {
                top,
                footing,
                material: material.raw(),
                open: false,
            };
            (2..9)
                .map(|z| as_told(told, me, made(z), z))
                .collect::<Vec<_>>()
        };
        let cracked = Material::STONE_CRACKED_ONCE;
        assert_eq!(
            drawn(3, 3, cracked),
            [stone, cracked, air, air, air, air, air],
            "cut to its height"
        );
        let scorched = Material::DIRT_CRACKED_ONCE;
        assert_eq!(
            drawn(7, 7, scorched),
            [stone, stone, stone, dirt, dirt, scorched, air],
            "filled to its height"
        );
        for (top, z) in [(5, 3), (7, 5)] {
            let column = drawn(top, top, cracked);
            assert_eq!(
                column.get(z),
                Some(&dirt),
                "stone never lies that high: it is what is under a cable"
            );
        }
        let theirs = Material::wall(them, true).expect("a wall");
        assert_eq!(
            drawn(6, 3, theirs),
            [stone, stone, theirs, theirs, theirs, air, air],
            "a wall in a cut"
        );
        assert_eq!(
            drawn(8, 6, theirs),
            [stone, stone, stone, dirt, dirt, theirs, theirs],
            "a wall on a fill"
        );
        let mine = Material::wall(me, false).expect("a wall");
        assert_eq!(
            drawn(8, 6, mine),
            [stone, stone, stone, dirt, dirt, air, air],
            "the seat's own wall is drawn where it stands and nowhere else"
        );
        let mine = Material::cable(me).expect("a cable");
        assert_eq!(
            drawn(5, 5, mine),
            [stone, stone, stone, mine, air, air, air],
            "its cable is drawn where it was told it lies"
        );
        assert_eq!(
            drawn(3, 3, cracked),
            [stone, cracked, air, air, air, air, air],
            "and not where it was told the ground is bare"
        );
        assert_eq!(drawn(-1, -1, air), [air; 7], "no ground at all");
    }

    /// Another seat's cable in sight is drawn as the ground it lies in,
    /// whole, dug down to and raised, a chunk's top layer included: never as a
    /// hole, as a patch of whole ground in a cracked pit, nor as the stone under
    /// it across a floor of dirt.
    #[test]
    fn another_seats_cable_is_drawn_as_the_ground_it_lies_in() {
        let them = Material::cable(SeatId::new(1)).expect("a cable");
        let viewer = Viewer::Seat(SeatId::new(0));
        let [x, y] = [3, 4];
        for top in [10, 31] {
            // The generated ground: stone, and dirt for the top two voxels.
            let ground = |store: &mut VoxelStore| {
                for z in 0..=top {
                    let skin = z >= top - 1;
                    let made = if skin {
                        Material::DIRT
                    } else {
                        Material::STONE
                    };
                    assert!(store.set([x, y, z], made), "on the map");
                }
            };
            let cracked = Material::STONE_CRACKED_ONCE;
            let whole = vec![([x, y, top], them)];
            let buried = vec![([x, y, top - 2], them)];
            let dug = vec![
                ([x, y, top], Material::AIR),
                ([x, y, top - 1], Material::AIR),
                ([x, y, top - 2], them),
                ([x, y, top - 3], cracked),
            ];
            let skin = vec![([x, y, top], Material::AIR), ([x, y, top - 1], them)];
            let raised = vec![([x, y, top + 1], Material::DIRT), ([x, y, top + 2], them)];
            for (edits, at, want) in [
                (whole, top, Material::DIRT),
                (buried, top - 2, Material::STONE),
                (dug, top - 2, cracked),
                (skin, top - 1, Material::DIRT),
                (raised, top + 2, Material::DIRT),
            ] {
                let mut store = VoxelStore::new([32, 32, 64]).expect("a two-chunk store");
                ground(&mut store);
                let mut feed = ViewFeed::new();
                feed.attach(&store, "m-0001", 7).expect("attached");
                let mut written: Vec<u32> = Vec::new();
                for (at, material) in edits {
                    assert!(store.set(at, material), "on the map");
                    written.push(store.address(at).expect("on the map").0);
                }
                written.sort_unstable();
                written.dedup();
                feed.stamp(&written);
                feed.bump();
                let mut seen = KnownVoxels::new();
                seen.see(SeatId::new(0), &Voxel { x, y, z: 0 });
                for unfogged in [false, true] {
                    feed.refresh(viewer, sight(unfogged), &store, &seen, None)
                        .expect("refreshes");
                    let page = feed.page(viewer, None, &store).expect("a page");
                    let (chunk, index) = store.address([x, y, at]).expect("on the map");
                    let (_, runs) = page
                        .chunks
                        .get(usize::try_from(chunk).expect("a slot"))
                        .expect("the chunk");
                    let bytes = chunk_rle::decode(runs).expect("whole");
                    assert_eq!(
                        bytes.get(index).copied().map(Material::from_raw),
                        Some(want),
                        "top {top}, cable at {at}, fog lifted: {unfogged}"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod wall_handles {
    use super::{ViewFeed, WallKey};
    use crate::fog::Viewer;
    use pharmakos_sim::tables::SeatId;
    use std::collections::BTreeSet;

    /// The voxels `x = from..=to` of one row.
    fn row(from: i32, to: i32) -> BTreeSet<[i32; 3]> {
        (from..=to).map(|x| [x, 0, 0]).collect()
    }

    /// One answer's handles for `groups`, every group of seat 0's material.
    fn shown(feed: &mut ViewFeed, viewer: Viewer, groups: &[BTreeSet<[i32; 3]>]) -> Vec<String> {
        let tagged: Vec<(u8, BTreeSet<[i32; 3]>)> =
            groups.iter().map(|group| (0, group.clone())).collect();
        feed.wall_group_handles(viewer, &tagged).expect("handles")
    }

    /// S3's `probw`, its last pass (item 2): two walls a viewer sees that join
    /// keep the lower of their handles, whichever it was shown first; the
    /// freed handle is never given again; a split keeps the handle on the part
    /// holding the least voxel and gives the rest new ones; a wall seen again
    /// after it was lost takes a new handle; and no handle is given twice in
    /// one answer.
    #[test]
    fn a_wall_handle_survives_joins_splits_and_loss_by_the_stated_rule() {
        let viewer = Viewer::Seat(SeatId::new(1));
        let mut feed = ViewFeed::new();
        assert_eq!(shown(&mut feed, viewer, &[row(8, 10)]), ["l_1"]);
        // A second wall, west of the first and lower in the grouping order.
        assert_eq!(
            shown(&mut feed, viewer, &[row(0, 2), row(8, 10)]),
            ["l_2", "l_1"]
        );
        // The gap is filled: the joined wall keeps the lower handle, l_1.
        assert_eq!(shown(&mut feed, viewer, &[row(0, 10)]), ["l_1"]);
        // Shot through: the part holding the least voxel keeps l_1; the other
        // takes a new handle, never the freed l_2.
        assert_eq!(
            shown(&mut feed, viewer, &[row(0, 4), row(6, 10)]),
            ["l_1", "l_3"]
        );
        // Two groups of one answer that share the one wall last shown: the
        // first takes it, the second a new handle.
        assert_eq!(
            shown(&mut feed, viewer, &[row(0, 1), row(3, 4)]),
            ["l_1", "l_4"]
        );
        // Lost, then seen again: a new handle.
        assert_eq!(shown(&mut feed, viewer, &[]), Vec::<String>::new());
        assert_eq!(shown(&mut feed, viewer, &[row(0, 4)]), ["l_5"]);
        // Another viewer counts its own.
        assert_eq!(
            shown(&mut feed, Viewer::Seat(SeatId::new(2)), &[row(0, 4)]),
            ["l_1"]
        );
        // An own target's handle comes from the same count.
        let key = WallKey {
            seat: 1,
            min: [0, 0],
            max: [1, 1],
            top: 3,
        };
        assert_eq!(feed.wall_handle(viewer, key).expect("a handle"), "l_6");
    }

    /// S3's `probw`, its last pass (item 3): a handle is carried within one
    /// seat's material only. The same positions shown as another seat's wall
    /// take a new handle, and two seats' groups in one answer never share one.
    #[test]
    fn a_wall_handle_never_crosses_from_one_seats_wall_to_anothers() {
        let viewer = Viewer::Seat(SeatId::new(2));
        let mut feed = ViewFeed::new();
        let first = feed
            .wall_group_handles(viewer, &[(0, row(0, 4))])
            .expect("handles");
        assert_eq!(first, ["l_1"]);
        let rebuilt = feed
            .wall_group_handles(viewer, &[(1, row(0, 4))])
            .expect("handles");
        assert_eq!(rebuilt, ["l_2"], "seat 1's wall where seat 0's stood");
        let both = feed
            .wall_group_handles(viewer, &[(0, row(0, 2)), (1, row(3, 4))])
            .expect("handles");
        assert_eq!(both, ["l_3", "l_2"]);
    }
}

#[cfg(test)]
mod shots {
    use super::ViewFeed;
    use crate::fog::Viewer;
    use pharmakos_sim::tables::SeatId;

    /// Who is told a gun fired (decisions-log item 289): a seat among the
    /// shot's witnesses, its own among them while the gun is in touch, that
    /// shot; a seat that is not, its own among them while the gun is out of
    /// touch (M7's `sense2-push`), nothing; a seat whose fog is lifted and a
    /// spectator with no fog, every shot after their last listing; a spectator
    /// with fog and the admin, none; and nobody at a first listing, or of a
    /// shot before their last one.
    #[test]
    fn a_shot_is_told_to_who_may_see_it_after_their_last_listing() {
        use crate::fog::{Audience, FogPolicy, KnownVoxels};
        use pharmakos_proto::gp::v1::Voxel;
        use pharmakos_sim::math::quantity::Tick;
        let mut feed = ViewFeed::new();
        feed.open_push_shots(4);
        let gun = (2, 7);
        let owner = Viewer::Seat(SeatId::new(0));
        let witness = Viewer::Seat(SeatId::new(1));
        let blind = Viewer::Seat(SeatId::new(2));
        let all = Viewer::Spectator { nofog: true };
        let fogged = Viewer::Spectator { nofog: false };
        let other = (3, 8);
        let viewers = [owner, witness, blind, all, fogged, Viewer::Admin];
        let fog = FogPolicy::fogged();
        for viewer in viewers {
            assert_eq!(
                feed.fired(viewer, gun, &fog).ok(),
                Some(false),
                "a first listing"
            );
            feed.end_listing(viewer, Tick::new(10)).expect("listed");
        }
        let at = Voxel { x: 3, y: 3, z: 3 };
        let mut sight = KnownVoxels::default();
        sight.see(SeatId::new(1), &at);
        let witnesses = crate::feed::Witnesses::of(
            &sight,
            [0, 1, 2].map(SeatId::new),
            &Audience::World {
                owner: None,
                at,
                top: pharmakos_sim::sight::rows::Height::PLACE,
            },
        )
        .expect("three seats");
        // Out of touch, its own seat is told it as any other is.
        feed.note_shot(other, Tick::new(12), witnesses)
            .expect("a slot");
        assert!(
            !feed.fired(owner, other, &fog).expect("a slot"),
            "its own seat, which did not see it"
        );
        // In touch, its own seat is a witness.
        let witnesses = witnesses.with(SeatId::new(0)).expect("a seat");
        feed.note_shot(gun, Tick::new(12), witnesses)
            .expect("a slot");
        let told = |feed: &mut ViewFeed, viewer| feed.fired(viewer, gun, &fog).expect("a slot");
        assert!(told(&mut feed, owner), "its own seat, in touch");
        assert!(told(&mut feed, witness), "a seat that saw it");
        assert!(!told(&mut feed, blind), "not a seat that did not");
        assert!(told(&mut feed, all), "a spectator with no fog");
        assert!(!told(&mut feed, fogged), "not a spectator with fog");
        assert!(!told(&mut feed, Viewer::Admin), "not the admin");
        let mut lifted = FogPolicy::fogged();
        lifted.eliminate(SeatId::new(2));
        assert_eq!(
            feed.fired(blind, gun, &lifted).ok(),
            Some(true),
            "a seat whose fog is lifted when it is told, as a world line is read"
        );
        feed.end_listing(witness, Tick::new(13)).expect("listed");
        assert!(!told(&mut feed, witness), "nothing before its last listing");
        feed.open_push_shots(4);
        assert!(
            !told(&mut feed, owner),
            "a new Push forgets the last one's shots"
        );
    }

    /// A row's new gun takes its slot: it is not told the old gun's shot,
    /// and the old gun's id is told nothing once the new one has fired.
    /// A slot past the Push's is the sim and the gateway disagreeing.
    #[test]
    fn a_rows_new_gun_takes_its_slot() {
        use crate::fog::FogPolicy;
        use pharmakos_sim::math::quantity::Tick;
        let mut feed = ViewFeed::new();
        feed.open_push_shots(2);
        let owner = Viewer::Seat(SeatId::new(0));
        let fog = FogPolicy::fogged();
        let owners = crate::feed::Witnesses::NONE
            .with(SeatId::new(0))
            .expect("a seat");
        feed.end_listing(owner, Tick::new(1)).expect("listed");
        feed.note_shot((1, 70), Tick::new(2), owners)
            .expect("a slot");
        assert!(
            !feed.fired(owner, (1, 71), &fog).expect("a slot"),
            "not the new gun"
        );
        feed.note_shot((1, 71), Tick::new(3), owners)
            .expect("a slot");
        assert!(
            feed.fired(owner, (1, 71), &fog).expect("a slot"),
            "its own shot"
        );
        assert!(
            !feed.fired(owner, (1, 70), &fog).expect("a slot"),
            "not the old gun"
        );
        assert!(
            feed.note_shot((2, 72), Tick::new(4), crate::feed::Witnesses::NONE)
                .is_err(),
            "a slot past the room"
        );
    }
}
