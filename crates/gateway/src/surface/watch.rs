// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `get_view`: the one read a camera needs.
//!
//! The module is `watch.rs` rather than `view.rs` because [`crate::view`]
//! already exists and is a different thing -- it is where the world's types
//! become the wire's -- and two modules whose bare file names collide are two
//! modules a confinement scan cannot tell apart.
//!
//! # What this handler does, in five steps
//!
//! 1. **Decide whether this viewer watches the world at all.** A seat does; a
//!    spectator with `spectate.nofog` does; `admin` and a spectator without
//!    the scope do not, and both get an empty view. That is not a special case
//!    invented here -- it is [`crate::fog`]'s own table said once more:
//!    `admin` "can never read another seat's knowledge", and a spectator
//!    without the scope has no seat and therefore no fogged view to compute.
//! 2. **Refresh what this viewer is entitled to see** of the chunks the world
//!    has written ([`crate::viewfeed`]). This is the one place a [`Vision`]
//!    exists in the view's life.
//! 3. **Page the chunks**, cut on encoded bytes.
//! 4. **List the entities**, on the completing page and on no other, **by
//!    inclusion**: what a viewer may not see is absent, and nothing says how
//!    much was left out.
//! 5. **List what the seat remembers** of what it does not see now, after the
//!    entities and paged with them ([`remembered`]), and after those what it
//!    heard ([`super::heard`]).
//!
//! # What a seat remembers
//!
//! `entities` is live vision, and every reader of it takes a row there as
//! live. What the seat was told of another seat's unit, Stake or structure and
//! does not see now is a list of its own, `remembered` (M7's `sense2-seen`):
//! what its picture holds ([`super::seen::out_of_sight`]), and the contacts its
//! Stakes hold a mark of, each by the fresher of the seat's look and the mark
//! ([`fresher`]). No table of the units,
//! the beacons or the structures is read for a row, so it never says that the
//! thing has moved, changed or fallen since.
//!
//! The ground is drawn by the same rule: a column in sight as it stands, and any
//! other as the seat was last told it stood (M7's `sense2-ground`;
//! [`crate::viewfeed`]). `seen_cells`, on the completing page, says which cells
//! of the map the viewer has seen.
//!
//! # What a seat is told of its own things outside a Lull
//!
//! In a Lull a seat knows all its own. In a Push and its recap it is told how a
//! thing of its own stands only while that thing is in touch, or while a sensor
//! that tells the seat sees it (M7's `sense2-push`; [`crate::own`],
//! `docs/design/sensing.md`, section 7). Any other is listed at its **last
//! report**: where it was, what it is, and how long ago
//! (`last_report_age_ms`), with nothing of how it is now. A unit that fell out
//! of touch is listed so beside the ones that stand, and nothing in the answer
//! tells the two apart. [`Reading::shown`] is the one place that decides.
//!
//! The test switch (`crate::unreported`) draws the same Push from every
//! sensor of the seat's own instead, and marks what the seat was not told
//! (`unreported`), for one token and from a feed of its own.
//!
//! # Never on the wire
//!
//! A destination, a route, a step or a rule index, a mandate, a treasury, a
//! score, a power state, a count, and another seat's build progress or sphere.
//! `no_view_ever_carries_a_...` asserts it as a key-set allow-list over the
//! rendered JSON, for every viewer and under every fog policy, rather than as
//! a promise in a comment. What a listed entity does carry beyond its kind and
//! place is S2's plan's decision 5 (decisions-log item 144 (11)): in live
//! vision, its hit points with their maximum and a unit's heading, for the
//! viewer's own assets and another seat's alike; from S3's `probw`, its name
//! and a structure's look for every asset, and a beacon's sphere and a
//! structure going up for the viewer's own (every asset, for a no-fog
//! spectator; the owner's "Own seat only", decisions-log item 168 (11)). Walls,
//! which are voxels, are listed as structures ([`visible_walls`]).

use pharmakos_sim::sight::rows::Height;
use std::collections::{BTreeMap, BTreeSet};

use pharmakos_proto::gp::v1::Voxel;
use pharmakos_proto::json::Json;
use pharmakos_proto::said;
use pharmakos_sim::events::ContactKind;
use pharmakos_sim::ground::SeatGround;
use pharmakos_sim::marks::MarkRow;
use pharmakos_sim::math::quantity::Tick;
use pharmakos_sim::runner::MatchPhase;
use pharmakos_sim::sight::{Sensor, SensorKind};
use pharmakos_sim::tables::{BeaconId, NOT_RUINED, SeatId, StructureKind, UnitId, UnitKind};
use pharmakos_sim::world::World;

use crate::error::Error;
use crate::feed::ViewCursor;
use crate::fog::{Audience, FogFilter, Viewer, Vision};
use crate::host::EverySensor;
use crate::own;
use crate::rpc::Request;
use crate::strings;
use crate::surface::heard;
use crate::surface::knowledge::{Remembered, age_ms, push_step, sightings_of, wire_age};
use crate::surface::{Caller, Surface};
use crate::view;
use crate::viewfeed::{
    EntityList, Listed, SeenCells, ShellKey, Sight, ToldGround, VIEW_PAGE_BYTES, ViewFeed, WallKey,
};

/// The full name of the entity-kind enum, for its lower-case wire spelling
/// (decisions-log item 80).
const KIND_ENUM: &str = "gp.api.v1.ViewEntity.Kind";

/// The grade enum's full name, for its wire spelling (S4's slice 2).
pub(super) const GRADE_ENUM: &str = "gp.api.v1.ViewEntity.Grade";

impl Surface {
    /// `get_view`: terrain and entities, as this viewer may see them, and, to
    /// the one token the test switch is offered to, whether it is on
    /// (`crate::unreported`).
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when no match is hosted,
    /// [`crate::error::Code::InvalidArgument`] for a cursor this gateway did
    /// not issue, and [`crate::error::Code::StaleSnapshot`] for one issued
    /// against a view this gateway no longer has -- to which the client's
    /// answer is to ask for a keyframe.
    pub(super) fn get_view<V: Vision>(
        &mut self,
        caller: Caller,
        held: crate::scopes::ScopeSet,
        request: &Request,
        vision: &V,
    ) -> Result<Json, Error> {
        let viewer = self.viewer_of(caller.subject, held);
        let switch = self
            .unreported
            .as_ref()
            .and_then(|switch| switch.told_to(caller.handle));
        let mut answer = self.view_page(viewer, request, vision, switch == Some(true))?;
        if let Some(on) = switch {
            // Written only where they are true, as proto3 JSON writes a bool.
            let mut fields = vec![(String::from("unreported_view_available"), Json::Bool(true))];
            if on {
                fields.push((String::from("unreported_view_on"), Json::Bool(true)));
            }
            extend(&mut answer, fields)?;
        }
        Ok(answer)
    }

    /// One page of `viewer`'s view: the match's own feed, or, with
    /// `unreported` in a Push whose fog hides something from the viewer, the
    /// test switch's.
    ///
    /// # Errors
    ///
    /// As [`Surface::get_view`].
    fn view_page<V: Vision>(
        &mut self,
        viewer: Viewer,
        request: &Request,
        vision: &V,
        unreported: bool,
    ) -> Result<Json, Error> {
        // An absent cursor and an empty one are the same request, a
        // keyframe: proto3 JSON writes no default string at all.
        let asked = request.string_param("cursor")?.map(str::to_owned);
        if !self.views.is_open() {
            return Err(Error::internal(
                "this gateway is not hosting a match, so there is nothing to look at",
            ));
        }
        let at_ms = self.segment_elapsed_ms().raw();

        if !watches_the_world(viewer) {
            // Built by inclusion: an empty view rather than a refusal, because
            // there is nothing wrong with the call -- there is simply nothing
            // in the world this token may be told about.
            let caught_up = ViewCursor {
                view_id: self.views.view_id(),
                from_seq: self.views.seq(),
                to_seq: self.views.seq(),
                index: 0,
                entities: None,
            };
            return Ok(render(at_ms, &[], Listed::NONE, caught_up, true, None));
        }

        let unfogged = match viewer {
            Viewer::Seat(seat) => self.fog_policy().unfogged(seat),
            Viewer::Spectator { nofog } => nofog,
            Viewer::Admin => false,
        };
        let key = self.sight_key(viewer)?;
        // The key of the test switch's view, and with it whether this page is
        // one of them. Fog lifted leaves nothing unreported to show.
        let every_key =
            if unreported && !unfogged && self.host()?.runner().phase() == MatchPhase::Push {
                Some(self.every_sight_key(viewer)?)
            } else {
                None
            };

        // Disjoint fields, borrowed field by field: the feeds are written, the
        // world and the policy are read, and no accessor of `Surface` could
        // hold them all at once.
        let Surface {
            views,
            unreported,
            last_told,
            held,
            host,
            fog,
            ..
        } = self;
        let host = host
            .as_ref()
            .ok_or_else(|| Error::internal("this gateway is not hosting a match"))?;
        let world = host.world();
        let every = EverySensor::of(world);
        let phase = host.runner().phase();
        let by_report = own::told_by_report(viewer, phase, fog);
        let told = Reading {
            world,
            filter: FogFilter::new(fog, vision),
            viewer,
            // `ViewEntity.fired` is told in a Push only, and compares listings
            // by the world's tick.
            now: host.runner().tick(),
            in_push: phase == MatchPhase::Push,
            in_lull: phase == MatchPhase::Lull,
            by_report,
            last_told,
            held,
            every: None,
        };
        let voxels = world.voxels();
        let ground = match ground_of(world, viewer)? {
            Some(ground) => Some(ToldGround {
                ground,
                cable: cable_held(world, viewer, last_told, by_report)?,
            }),
            None => None,
        };
        let ground = ground.as_ref();
        let told_sight = Sight { unfogged, key };
        let Some(key) = every_key else {
            let view_id = views.view_id();
            let cursor = cursor_of(asked.as_deref(), view_id)?;
            views.refresh(viewer, told_sight, voxels, vision, ground)?;
            return view_page_of(views, &told, cursor, voxels, at_ms, |views| {
                listed(views, &told)
            });
        };
        let feed = unreported
            .as_mut()
            .ok_or_else(|| Error::internal("a view of the test switch in a match that has none"))?
            .feed_for(views, viewer)?;
        let cursor = cursor_of(asked.as_deref(), feed.view_id())?;
        // The match's own feed is brought up to date exactly as it is with the
        // switch off, and what it lists is thrown away: every other reader is
        // answered from it, and none may tell that the switch is on.
        views.refresh(viewer, told_sight, voxels, vision, ground)?;
        feed.refresh(viewer, Sight { unfogged, key }, voxels, &every, ground)?;
        let shown = Reading {
            filter: FogFilter::new(fog, vision),
            every: Some(every),
            ..told
        };
        view_page_of(feed, &shown, cursor, voxels, at_ms, |feed| {
            listed(views, &told)?;
            listed(feed, &shown)
        })
    }

    /// A digest of the sensors that tell the viewer what they see, as the sim
    /// walks them ([`pharmakos_sim::world::World::told_sensor_at`], the told
    /// rule) -- each one's kind, centre, radius and eye, in the sim's walk
    /// order: and of what the seat was told of the ground, what waits its turn
    /// among it ([`pharmakos_sim::ground::SeatGround::digest`]; M7's
    /// `sense2-ground`), so that news of the ground is sent when it is told,
    /// with no sensor moved and nothing written. With the fog policy and the
    /// world's ground, that is everything that decides what this viewer may see.
    ///
    /// Only those: a cable cut takes the Stakes it leaves apart out of the
    /// digest and a join brings them back, so each sends the ground again
    /// (M7's `sense2-told`), and a scout walking in the field, which tells
    /// nothing until it reports, moves neither the key nor the view's stamp.
    ///
    /// The world's ground is not in it. A line of sight crosses chunks a write did not
    /// touch, so any write may show the viewer any chunk, and the feed
    /// recomputes every modified chunk for a viewer on any write since its
    /// last look ([`ViewFeed::refresh`]); a key the write moved would move the
    /// view's stamp, which a seat reads, for a write it cannot see (M7's
    /// `sense1a`).
    ///
    /// When the viewer's answer to this changes, the feed recomputes **every**
    /// modified chunk for it rather than only the ones the world wrote --
    /// which is how a beacon placed, a beacon lost, a unit walking its Stake's
    /// ground, a structure finished and an elimination all reach the camera
    /// without a special case each.
    ///
    /// PLACEHOLDER: the cost of recomputing every modified chunk whenever a sensor moves — owner, at S7, measured in S3 by `cert3` and built at S7 as decision 14 rules (item 152 (1) 11; decision 14 ruled by item 154 (4)).
    /// Since units see, the key moves on every tick the seat's commander walks,
    /// or a unit does at a Stake that speaks for the seat, and since a seat has
    /// its own ground, whenever it is told of some or some has its turn, so "recompute
    /// everything on a change" runs on most calls of a Push. Its cost is the
    /// number of modified chunks times a chunk's 32 768 voxels compared with
    /// the generated bytes, the vision asked only where they differ; the
    /// moment that misses the client's frame budget is the moment the sim
    /// reports *what* changed about a seat's sight rather than the gateway
    /// deriving it, and the key is where that answer arrives.
    ///
    /// # Errors
    ///
    /// As [`Surface::host`].
    pub(super) fn sight_key(&self, viewer: Viewer) -> Result<u64, Error> {
        let Viewer::Seat(seat) = viewer else {
            return Ok(0);
        };
        let world = self.host()?.world();
        sight_digest(world, viewer, |at| world.told_sensor_at(seat, at))
    }

    /// [`Surface::sight_key`] over **every** sensor of the viewer's own, told
    /// or not: the test switch's view is drawn from them all, over the ground the
    /// seat was told of, and only that view reads this.
    ///
    /// # Errors
    ///
    /// As [`Surface::host`].
    fn every_sight_key(&self, viewer: Viewer) -> Result<u64, Error> {
        let Viewer::Seat(seat) = viewer else {
            return Ok(0);
        };
        let world = self.host()?.world();
        sight_digest(world, viewer, |at| {
            let mut at = at;
            while let Some((sensor, next)) = world.sensor_at(at) {
                if sensor.seat == seat {
                    return Some((sensor, next));
                }
                at = next;
            }
            None
        })
    }
}

/// What the viewer's seat was told of the ground, or `None` for a spectator.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a seat the match has not got.
fn ground_of(world: &World, viewer: Viewer) -> Result<Option<SeatGround<'_>>, Error> {
    match viewer {
        Viewer::Seat(seat) => world
            .ground_of(seat)
            .map(Some)
            .ok_or_else(|| Error::internal("a seat's view of a match that seat is not in")),
        Viewer::Spectator { .. } | Viewer::Admin => Ok(None),
    }
}

/// Where the viewer's seat holds its own cable to lie: a height by column, over
/// the run of every cable of its own that was once whole. One that went with a
/// Stake whose fall it was not told is among them while it is told its own things
/// by report.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a Stake with no position.
fn cable_held(
    world: &World,
    viewer: Viewer,
    last_told: &own::LastTold,
    by_report: bool,
) -> Result<BTreeMap<[i32; 2], i32>, Error> {
    let mut held = BTreeMap::new();
    let Viewer::Seat(seat) = viewer else {
        return Ok(held);
    };
    let mut runs = Vec::new();
    let named = world.cables().rows().iter();
    for cable in named.filter(|cable| cable.seat == seat.raw() && cable.ever_whole) {
        // A cable whose Stake is gone joins nothing, and the sim forgets it at
        // the tick's end.
        if let [Ok(from), Ok(to)] = cable.ends.map(|end| world.beacons().row_of(end)) {
            let place =
                |row: usize| column(world.beacons().positions().get(row), "beacon", "position");
            runs.push([place(from.index())?, place(to.index())?]);
        }
    }
    if by_report {
        for cable in last_told.fallen_cables_of(seat) {
            if let [Some(from), Some(to)] = cable.ends.map(|end| last_told.known_stake(end)) {
                runs.push([from.at, to.at]);
            }
        }
    }
    let column_of = pharmakos_sim::targeting::column_of;
    for [from, to] in runs {
        for at in pharmakos_sim::cable::laid_columns(column_of(from), column_of(to)) {
            if let Some(z) = world.cable_held_at(seat, at) {
                held.insert(at, z);
            }
        }
    }
    Ok(held)
}

/// A digest of the sensors a walk gives, from its position 0, and of what the
/// viewer was told of the ground: `next_at` is the walk, the sensor at or after
/// a position and the position after it.
///
/// # Errors
///
/// As [`ground_of`].
fn sight_digest(
    world: &World,
    viewer: Viewer,
    next_at: impl Fn(usize) -> Option<(Sensor, usize)>,
) -> Result<u64, Error> {
    let mut bytes: Vec<u8> = Vec::new();
    if let Some(ground) = ground_of(world, viewer)? {
        bytes.extend_from_slice(&ground.digest().to_le_bytes());
    }
    let mut at: usize = 0;
    while let Some((sensor, next)) = next_at(at) {
        at = next;
        bytes.push(sensor_tag(sensor.kind));
        for axis in sensor.centre {
            bytes.extend_from_slice(&axis.raw().to_le_bytes());
        }
        bytes.extend_from_slice(&sensor.radius.raw().to_le_bytes());
        bytes.extend_from_slice(&sensor.eye.voxels().to_le_bytes());
    }
    Ok(pharmakos_sim::digest(&bytes))
}

/// The cursor a call asked with, of the view `view_id`: an absent one and an
/// empty one are a keyframe.
///
/// # Errors
///
/// As [`ViewCursor::parse`].
fn cursor_of(asked: Option<&str>, view_id: u64) -> Result<Option<ViewCursor>, Error> {
    match asked {
        None | Some("") => Ok(None),
        Some(text) => ViewCursor::parse(text, view_id).map(Some),
    }
}

/// One page of `views` for the viewer of `reading`, which has been refreshed:
/// its chunks, and, once they are all sent, its entities and what the seat
/// remembers. A fresh list of them, `list`'s, is taken when the chunks end; a cursor into the entities pages the
/// list held for its listing (S3's `outcap`), each page cut from one list.
///
/// # Errors
///
/// As [`Surface::get_view`].
fn view_page_of<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    cursor: Option<ViewCursor>,
    voxels: &pharmakos_sim::voxels::VoxelStore,
    at_ms: i32,
    list: impl FnOnce(&mut ViewFeed) -> Result<EntityList, Error>,
) -> Result<Json, Error> {
    let viewer = reading.viewer;
    let page = views.page(viewer, cursor, voxels)?;
    if !page.complete {
        return Ok(render(
            at_ms,
            &page.chunks,
            Listed::NONE,
            page.next,
            false,
            None,
        ));
    }
    let entities = match cursor.and_then(|asked| asked.entities.map(|place| (asked, place))) {
        Some((asked, place)) => Entities {
            list: views.held_entities(viewer, asked)?,
            offset: place.offset,
            held: Some(place.list),
        },
        None => Entities {
            list: list(views)?,
            offset: 0,
            held: None,
        },
    };
    // The listing's own stamps: what it is measured against (a keyframe is
    // measured against nothing, stamp zero), and the stamp it was started at,
    // which its last page hands back.
    let listing = Listing {
        view_id: views.view_id(),
        from_seq: match cursor {
            Some(asked) => asked.from_seq,
            None => 0,
        },
        to_seq: page.next.to_seq,
    };
    entity_page(views, viewer, listing, &page, at_ms, entities)
}

/// What one listing is read from: the world, what the viewer is told of it,
/// and, for the test switch's view, what every sensor of the viewer's sees.
struct Reading<'a, V: Vision> {
    world: &'a World,
    /// What the viewer is told, in every view: what the test switch adds is
    /// measured against it.
    filter: FogFilter<'a, V>,
    viewer: Viewer,
    now: Tick,
    in_push: bool,
    in_lull: bool,
    /// Whether the viewer is told its own things by their last reports
    /// ([`own::told_by_report`]).
    by_report: bool,
    /// What the seats were last told of their own structures and lost units
    /// (`Surface::last_told`).
    last_told: &'a own::LastTold,
    /// The lines whose machine is out of touch (`Surface::held`).
    held: &'a crate::held::HeldLines,
    /// Every sensor of the viewer's own, in the test switch's view and in no
    /// other.
    every: Option<EverySensor<'a>>,
}

/// How a listing shows one thing of the world.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shown {
    /// Not at all.
    Hidden,
    /// As it stands.
    Live,
    /// As it stands, marked as not reported: the test switch's view only.
    Unreported,
    /// At its last report, on this tick.
    LastReport(u32),
}

impl<V: Vision> Reading<'_, V> {
    /// Whether `owner` is the viewer's own seat.
    fn is_own(&self, owner: Option<u8>) -> bool {
        matches!((self.viewer, owner), (Viewer::Seat(seat), Some(owner)) if seat.raw() == owner)
    }

    /// How the listing shows a thing of `owner`'s, `top` high, standing at
    /// `at`, whose last report was on tick `out` when it is out of touch
    /// ([`crate::own`]).
    ///
    /// A thing of the viewer's own is shown as it stands while it is in touch,
    /// and one out of touch exactly as anybody's thing is, where the viewer is
    /// told what a sensor sees; failing that, at its last report. Everybody
    /// else's is the fog filter's.
    fn shown(&self, owner: Option<u8>, at: Voxel, top: Height, out: Option<u32>) -> Shown {
        let own = self.is_own(owner);
        let out = if own && self.by_report { out } else { None };
        // A thing out of touch is asked as nobody's own.
        let asked = if out.is_some() { None } else { owner };
        if self.filter.visible(self.viewer, &world_at(asked, at, top)) {
            return Shown::Live;
        }
        match (out, self.every, self.viewer) {
            (Some(_), Some(_), _) => Shown::Unreported,
            (Some(tick), None, _) => Shown::LastReport(tick),
            (None, Some(every), Viewer::Seat(seat)) if every.sees(seat, &at, top) => {
                Shown::Unreported
            }
            (None, _, _) => Shown::Hidden,
        }
    }

    /// [`Reading::shown`] for one voxel of a wall of `owner`'s, by the column
    /// rule the ground is drawn by ([`FogFilter::ground_visible`]).
    fn ground_shown(&self, owner: SeatId, at: Voxel) -> Shown {
        if self.filter.ground_visible(self.viewer, Some(owner), &at) {
            return Shown::Live;
        }
        match (self.every, self.viewer) {
            (Some(every), Viewer::Seat(seat))
                if every
                    .ground_shown_from(seat, at.x, at.y)
                    .is_some_and(|floor| at.z >= floor) =>
            {
                Shown::Unreported
            }
            _ => Shown::Hidden,
        }
    }

    /// `listed`, given its last field, `unreported`, where `shown` says so.
    ///
    /// # Errors
    ///
    /// As [`extend`].
    fn marked(mut listed: Json, shown: Shown) -> Result<Json, Error> {
        if shown == Shown::Unreported {
            extend(
                &mut listed,
                vec![(String::from("unreported"), Json::Bool(true))],
            )?;
        }
        Ok(listed)
    }

    /// `listed`, a thing drawn at its last report, on `tick`, given its age.
    ///
    /// # Errors
    ///
    /// As [`extend`] and [`age_ms`].
    fn reported(&self, mut listed: Json, tick: u32) -> Result<Json, Error> {
        let age = age_ms(self.now.raw(), tick)?;
        let mut fields = vec![(String::from("last_report_age_ms"), wire_age(age)?)];
        push_step(age, &mut fields);
        extend(&mut listed, fields)?;
        Ok(listed)
    }

    /// The marks this viewer is told of, in the order they were posted, each
    /// with the row of its Stake: only to the seat whose marks they are, and to
    /// a spectator with no fog (S4's slice 3). A mark whose Stake is gone names
    /// nothing: the sim drops it at its next beat.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a mark whose Stake is another
    /// seat's: a live poster is always the mark's own seat's.
    fn marks(&self) -> Result<Vec<(MarkRow, usize)>, Error> {
        let beacons = self.world.beacons();
        let mut marks = Vec::new();
        for mark in self.world.marks().rows() {
            if !private_to(self.viewer, Some(mark.seat)) {
                continue;
            }
            let Ok(row) = beacons.row_of(mark.poster) else {
                continue;
            };
            if beacons.seats().get(row.index()) != Some(&mark.seat) {
                return Err(Error::internal(said!(
                    "seat {}'s mark names beacon {} of another seat as its Stake",
                    mark.seat,
                    mark.poster.raw()
                )));
            }
            marks.push((*mark, row.index()));
        }
        Ok(marks)
    }

    /// [`Reading::marks`], less those a seat has had no news of: the marks of
    /// its Stakes out of touch, in every phase. In a Lull a seat knows its own
    /// Stakes as they stand, and still not what one out of touch saw
    /// (decisions-log item 351 (4)). Every mark where the seat's fog is lifted,
    /// and for a spectator.
    ///
    /// # Errors
    ///
    /// As [`Reading::marks`].
    fn marks_heard(&self) -> Result<Vec<(MarkRow, usize)>, Error> {
        let mut marks = self.marks()?;
        if let Viewer::Seat(seat) = self.viewer
            && !self.filter.policy().unfogged(seat)
        {
            marks.retain(|(_, row)| own::stake_out(self.world, *row).is_none());
        }
        Ok(marks)
    }
}

/// The listing a page belongs to: its view and its two stamps.
#[derive(Clone, Copy)]
struct Listing {
    view_id: u64,
    from_seq: u64,
    to_seq: u64,
}

/// The entity list a page is cut from: the list, where the page starts in
/// it, and the serial it is held by when it is a held one.
struct Entities {
    list: EntityList,
    offset: u32,
    held: Option<u64>,
}

/// How many of `rest` fit a page that has `spent` of [`VIEW_PAGE_BYTES`]
/// already, each measured as the wire spells it where it sits
/// ([`crate::viewfeed::listed_bytes`]). The first item of a page always goes
/// through, as a chunk does, so a page is never empty while items wait.
fn entities_that_fit(rest: &[Json], spent: usize, page_empty: bool) -> usize {
    let mut spent = spent;
    let mut taken: usize = 0;
    for entity in rest {
        let cost = crate::viewfeed::listed_bytes(entity);
        let first = page_empty && taken == 0;
        if !first && spent.saturating_add(cost) > VIEW_PAGE_BYTES {
            break;
        }
        spent = spent.saturating_add(cost);
        taken = taken.saturating_add(1);
    }
    taken
}

/// The page whose chunks are `page`'s and whose entities, and what the seat
/// remembers after them, are the items of `list` from `offset` that fit after
/// the chunks (S3's `outcap`). The last page
/// of the list completes the listing and lets go of a held list; any other
/// holds the list, if it was fresh, and hands back an entity cursor.
///
/// # Errors
///
/// [`crate::error::Code::InvalidArgument`] for an offset past the list's
/// end, and [`crate::error::Code::Internal`] for a list longer than a cursor
/// can count.
fn entity_page(
    views: &mut ViewFeed,
    viewer: Viewer,
    listing: Listing,
    page: &crate::viewfeed::ViewPage,
    at_ms: i32,
    entities: Entities,
) -> Result<Json, Error> {
    let Entities { list, offset, held } = entities;
    let past_the_end = || Error::invalid("that cursor pages past the end of its entity list");
    let start = usize::try_from(offset).map_err(|_| past_the_end())?;
    let total = list.items().len();
    let rest = list.items().get(start..).ok_or_else(past_the_end)?;
    let taken = entities_that_fit(rest, page.spent, page.chunks.is_empty());
    let end = start.saturating_add(taken);
    let shown = list
        .split(start, end)
        .ok_or_else(|| Error::internal("a page took more entities than its list holds"))?;
    if end == total {
        // The listing's end: a held list is let go, and the cursor is the
        // listing's end, as a page with no entities to page leaves it.
        if let Some(serial) = held {
            views.release_entities(viewer, serial);
        }
        let seen = views.seen_cells(viewer)?;
        return Ok(render(
            at_ms,
            &page.chunks,
            shown,
            page.next,
            true,
            Some(seen),
        ));
    }
    let next_offset = u32::try_from(end)
        .map_err(|_| Error::internal(said!("an entity list of {} entities", total)))?;
    let place = match held {
        Some(serial) => crate::feed::EntityPlace {
            list: serial,
            offset: next_offset,
        },
        None => views.hold_entities(
            viewer,
            listing.from_seq,
            listing.to_seq,
            list.clone(),
            next_offset,
        ),
    };
    let next = ViewCursor {
        view_id: listing.view_id,
        from_seq: listing.from_seq,
        to_seq: listing.to_seq,
        index: 0,
        entities: Some(place),
    };
    Ok(render(at_ms, &page.chunks, shown, next, false, None))
}

/// One byte per kind of sensor, so that a sphere and a unit's vision of the
/// same radius at the same place still digest apart.
const fn sensor_tag(kind: SensorKind) -> u8 {
    match kind {
        SensorKind::Sphere => 0,
        SensorKind::Unit(_) => 1,
        SensorKind::Structure(_) => 2,
    }
}

/// True for a viewer the world is shown to at all.
///
/// [`crate::fog`]'s table in one line: a seat sees its own world, a spectator
/// sees it only with `spectate.nofog`, and `admin` sees announcements and
/// nothing else.
const fn watches_the_world(viewer: Viewer) -> bool {
    match viewer {
        Viewer::Seat(_) => true,
        Viewer::Spectator { nofog } => nofog,
        Viewer::Admin => false,
    }
}

/// What one listed entity carries beyond where it is and what it is: S2's
/// plan, decision 5, ruled by decisions-log item 144 (11) (the register's
/// S2-11). Everything the list holds is live vision, so every field is a
/// live one.
///
/// From S3's `probw`, a structure's look on every structure and wall, and two
/// facts told only where [`private_to`] holds -- the viewer's own asset, or
/// any asset for a spectator with `spectate.nofog` -- a beacon's sphere and a
/// structure going up (S2's plan's decision 5; the owner's "Own seat only",
/// decisions-log item 168 (11)).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Condition {
    /// Hit points now and at full condition, whole HP, or `None` for a thing
    /// that shows none.
    hp: Option<(u32, u32)>,
    /// A unit's heading, or the way a Sentry faces, in the sim's own units,
    /// 65 536 to the turn.
    heading: Option<u32>,
    /// True on a structure going up, where the viewer may be told it.
    building: bool,
    /// A Sentry's reach, whole voxels, set exactly where its facing is
    /// (decisions-log item 256).
    arc_reach: Option<u32>,
    /// A gun with no arc's reach, whole voxels, and its shell's blast where
    /// it bursts one: on a standing or going-up autocannon or mortar, and on
    /// a seat's core (decisions-log items 299 and 307).
    reach: Option<(u32, Option<u32>)>,
    /// How far a Sensor Spire's pulse reaches, whole voxels, on one that stands
    /// or is going up (M7's `sense1d-pulse`).
    pulse_reach: Option<u32>,
    /// How a structure or a wall is drawn.
    look: Option<Look>,
    /// A beacon's holdfast, as this viewer is told it (S4's slice 2).
    holdfast: Option<Holdfast>,
}

/// A beacon's holdfast on the view feed (S4's slice 2;
/// `docs/design/holdfast.md`, section 13): the grade in force, which every
/// viewer that sees the beacon is told; and, to the beacon's own seat alone,
/// the pressed record's grade where it is higher (the hollow mark) and
/// whether the Ledger has entered it while no hand has vouched it (the pip).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Holdfast {
    in_force: pharmakos_sim::holdfast::Grade,
    pressed: Option<pharmakos_sim::holdfast::Grade>,
    entered: Option<bool>,
}

/// A grade's proto name, the wire spelling's source.
pub(super) const fn grade_proto_name(grade: pharmakos_sim::holdfast::Grade) -> &'static str {
    match grade {
        pharmakos_sim::holdfast::Grade::Unkeyed => "UNKEYED",
        pharmakos_sim::holdfast::Grade::Vouched => "VOUCHED",
        pharmakos_sim::holdfast::Grade::Commissioned => "COMMISSIONED",
    }
}

/// One `gp.api.v1.ViewEntity.Look`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Look {
    shape: view::Shape,
    /// Whole voxels, `[x, y, z]`.
    size: [u32; 3],
}

impl Look {
    /// How a structure of `kind` is drawn.
    const fn of_structure(kind: StructureKind) -> Look {
        Look {
            shape: view::structure_shape(kind),
            size: view::STRUCTURE_SIZE,
        }
    }

    /// The message.
    fn json(self) -> Json {
        let [x, y, z] = self.size;
        Json::Object(vec![
            (
                String::from("shape"),
                Json::String(pharmakos_proto::scope::wire_name(
                    view::SHAPE_ENUM,
                    self.shape.proto_name(),
                )),
            ),
            (String::from("x"), Json::Number(x.to_string())),
            (String::from("y"), Json::Number(y.to_string())),
            (String::from("z"), Json::Number(z.to_string())),
        ])
    }
}

/// Whether this viewer is told an asset's private facts -- a beacon's sphere,
/// a structure going up -- which S2's plan's decision 5 shows only on a seat's
/// own assets (the owner's "Own seat only", decisions-log item 168 (11)): its
/// own, for a seat, whatever the match's fog policy (the policy decides which
/// entities are listed, not what each carries); every asset, for a spectator
/// with `spectate.nofog`; nothing, for anybody else.
const fn private_to(viewer: Viewer, owner: Option<u8>) -> bool {
    match (viewer, owner) {
        (Viewer::Seat(seat), Some(owner)) => seat.raw() == owner,
        (Viewer::Seat(_), None) | (Viewer::Admin, _) => false,
        (Viewer::Spectator { nofog }, _) => nofog,
    }
}

/// The view's names for structure kinds: plan-core's blueprint titles, the
/// words the vocabulary shows a player, read once per listing.
struct Titles {
    blueprints: Vec<pharmakos_plan_core::vocabulary::Blueprint>,
}

impl Titles {
    fn new() -> Titles {
        Titles {
            blueprints: pharmakos_plan_core::vocabulary::blueprints_by_slot(),
        }
    }

    /// `kind`'s name in the player's words.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a kind plan-core's list does not
    /// hold, which is the two crates disagreeing about the sim's kinds.
    fn structure(&self, kind: StructureKind) -> Result<&'static str, Error> {
        self.blueprints
            .iter()
            .find(|blueprint| blueprint.kind == kind)
            .map(|blueprint| blueprint.title)
            .ok_or_else(|| {
                Error::internal(said!(
                    "plan-core lists no blueprint for structure kind {}",
                    kind.id()
                ))
            })
    }
}

/// The complete list of entities this viewer may see.
///
/// Row by row through the existing [`FogFilter`], in one fixed order --
/// beacons, then units, then structures, then wrecks, each ascending by table
/// row, which is ascending by id, then shells in firing order, then the
/// viewer's own cables in the order the sim named them (S4's slice 3). The first three
/// are
/// ascending by id. After the units that are shown as they stand come the
/// viewer's own at their last reports, ascending by id ([`reported_units`]),
/// and after the structures likewise ([`reported_structures`]).
/// Built by inclusion: a row the filter refuses is simply not
/// here, and nothing counts what was refused.
///
/// A destroyed asset is not listed: a thing with no hit points left is gone.
/// A listed asset carries its kind, its place, its hit points with their
/// maximum, and a unit its heading, whoever owns it, because the list is live
/// vision and decision 5 shows exactly that in live vision -- exact HP on
/// everything that has them, a structure still going up included, as
/// `gateway.proto`'s `ViewEntity.hp` says (the main session's ruling R2 on
/// the reviews of #128). A ruin is nobody's and shows none; a wall has none of
/// its own.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when a table row lacks a column the
/// table's own constructor gives every row, or a hit-point figure does not fit
/// the wire's `uint32`.
///
/// `drawn` is given every beacon, unit and structure listed as it stands, by its
/// raw asset id, so that no list of what is remembered names one of them
/// ([`remembered`]).
fn visible_entities<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    titles: &Titles,
    drawn: &mut BTreeSet<u32>,
) -> Result<Vec<Json>, Error> {
    let mut out: Vec<Json> = Vec::new();
    views.begin_listing(reading.viewer)?;
    visible_beacons(views, reading, drawn, &mut out)?;
    visible_units(views, reading, drawn, &mut out)?;
    visible_structures(views, reading, titles, drawn, &mut out)?;
    visible_walls(views, reading, titles, &mut out)?;
    visible_wrecks(views, reading, &mut out)?;
    visible_shells(views, reading, &mut out)?;
    visible_cables(views, reading, titles, &mut out)?;
    views.end_listing(reading.viewer, reading.now)?;
    Ok(out)
}

/// What one listing of the viewer's pages: every entity it may see
/// ([`visible_entities`]), after them every contact it remembers and does not see
/// ([`remembered`]), and last what it heard ([`heard()`]).
///
/// # Errors
///
/// As [`visible_entities`], [`remembered`] and [`heard()`].
fn listed<V: Vision>(views: &mut ViewFeed, reading: &Reading<'_, V>) -> Result<EntityList, Error> {
    let titles = Titles::new();
    let mut drawn = BTreeSet::new();
    let entities = visible_entities(views, reading, &titles, &mut drawn)?;
    let remembered = remembered(views, reading, &titles, &drawn)?;
    Ok(EntityList::new(entities, remembered, heard(reading)?))
}

/// `GetViewResponse.heard` (M8's `ears3`): where the seat heard gunfire
/// ([`heard::heard_by`]). Its own rows; in a Push what its commander hears itself
/// too; and with the test switch on what its other machines hold, marked. None for
/// a spectator or a seat whose fog is lifted, as [`remembered`].
///
/// # Errors
///
/// As [`heard::heard_by`].
fn heard<V: Vision>(reading: &Reading<'_, V>) -> Result<Vec<Json>, Error> {
    let Viewer::Seat(seat) = reading.viewer else {
        return Ok(Vec::new());
    };
    if reading.filter.policy().unfogged(seat) {
        return Ok(Vec::new());
    }
    let told = match (reading.in_push, reading.every) {
        (false, _) => heard::Told::Reported,
        (true, None) => heard::Told::InAPush,
        (true, Some(_)) => heard::Told::Everything,
    };
    let rows = heard::heard_by(reading.world, seat, reading.now, told)?;
    Ok(rows.iter().map(heard::HeardPatch::json).collect())
}

/// `GetViewResponse.remembered` (M7's `sense2-seen`): the contacts of other
/// seats the seat's picture holds and does not have in sight, and those a Stake
/// of its own holds a mark of, freshest first.
///
/// `drawn` is every beacon, unit and structure the entities list, and none of
/// them is here, so a contact is in one list or the other: in the test switch's
/// view too, whose entities hold what the seat was not told. A unit the seat
/// remembers is left out for no other reason: a place in sight with nobody in
/// it says nothing of where the unit went (decisions-log item 351 (6)). A Stake
/// or a structure stands still, so it is also left out where its place is in
/// sight, and what stands there, if anything does, is an entity
/// ([`super::seen::out_of_sight`]).
///
/// **A mark is a report as a look is**, so a contact the seat holds both of is
/// told by the fresher ([`fresher`]), and names its Stakes either way. Only the
/// marks of Stakes in touch ([`Reading::marks_heard`]), with the test switch on
/// too: what is remembered is what the seat was told. A mark no later than the
/// tick the seat saw its contact's place empty is answered as a look is, and
/// tells nothing (decisions-log item 372 (7)).
///
/// In an order that is a function of the rows' own fields, so that neither it
/// nor a handle first given here says more than they do.
///
/// # Errors
///
/// As [`super::seen::out_of_sight`], and [`crate::error::Code::Internal`] for
/// an age past the wire's `int32`.
fn remembered<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    titles: &Titles,
    drawn: &BTreeSet<u32>,
) -> Result<Vec<Json>, Error> {
    let Reading { world, viewer, .. } = *reading;
    let Viewer::Seat(seat) = viewer else {
        return Ok(Vec::new());
    };
    // Fog lifted shows the seat all that stands, so what it does not see is
    // gone.
    if reading.filter.policy().unfogged(seat) {
        return Ok(Vec::new());
    }
    let mut marks: BTreeMap<u32, Vec<(MarkRow, usize)>> = BTreeMap::new();
    for (mark, row) in reading.marks_heard()? {
        let contact = pharmakos_sim::knowledge::AssetId::new(mark.contact);
        let unconfirmed = world.beacons().is_in_doubt(mark.poster);
        if world
            .struck_off(seat, contact, unconfirmed)
            .is_some_and(|struck| mark.seen <= struck)
        {
            continue;
        }
        marks.entry(mark.contact).or_default().push((mark, row));
    }
    let mut looks = sightings_of(world, seat)?;
    for (contact, marks) in &marks {
        let Some(best) = best_mark(world, marks) else {
            continue;
        };
        let marked = marked_look(world, reading.now, best)?;
        match looks.iter_mut().find(|look| look.asset.raw() == *contact) {
            Some(look) => *look = fresher(*look, marked),
            None => looks.push(marked),
        }
    }
    let mut contacts = super::seen::out_of_sight(world, &reading.filter, seat, looks)?;
    contacts.retain(|look| !drawn.contains(&look.asset.raw()));
    contacts.sort_unstable_by_key(|look| {
        (
            look.age_ms,
            look.owner.raw(),
            (look.at.x, look.at.y, look.at.z),
            look.kind.id(),
            look.asset.raw(),
        )
    });
    contacts
        .iter()
        .map(|look| {
            let contact = look.asset.raw();
            let marked_by = match marks.get(&contact) {
                Some(marks) => stakes_of(views, reading, marks)?.0,
                None => Vec::new(),
            };
            remembered_contact(views, viewer, titles, look, marked_by)
        })
        .collect()
}

/// Of the seat's own look at a contact and the mark of it, `marked`, the one the
/// view tells, whole: its place, its ages and its word together, so that no
/// row dates one report by another. By the picture's own rule
/// (`docs/design/sensing.md`, section 3.3), so the view and the briefing's known
/// guns and Stakes tell one look: the fresher, by when it was seen, and of two
/// as fresh the trusted one, so a doubtful mark takes nothing from a trusted
/// look as fresh. Of two alike in both, the mark, whose place its machine has
/// followed since, and the look where the places are one, since it says when
/// the seat was told.
fn fresher(look: Remembered, marked: Remembered) -> Remembered {
    let by = |told: &Remembered| (told.age_ms, told.unconfirmed);
    match by(&look).cmp(&by(&marked)) {
        std::cmp::Ordering::Less => look,
        std::cmp::Ordering::Equal if look.at == marked.at => look,
        std::cmp::Ordering::Equal | std::cmp::Ordering::Greater => marked,
    }
}

/// Of the marks the seat's Stakes hold of one contact, the one that speaks for
/// them: one of a Stake not in doubt before any other, as a gun takes no other
/// (decisions-log item 368 (1)), then the last marked, then the first posted.
/// `None` for no marks.
fn best_mark<'a>(world: &World, marks: &'a [(MarkRow, usize)]) -> Option<&'a MarkRow> {
    marks.iter().map(|(mark, _)| mark).min_by_key(|mark| {
        (
            world.beacons().is_in_doubt(mark.poster),
            std::cmp::Reverse(mark.seen),
        )
    })
}

/// What the mark `mark` says of its contact, as a look: what it is and whose,
/// where the machine that marked it last saw it, when it was last marked, and
/// unconfirmed where its Stake is in doubt. A Stake in touch tells what it marks
/// as it marks it.
///
/// # Errors
///
/// As [`age_ms`].
fn marked_look(world: &World, now: Tick, mark: &MarkRow) -> Result<Remembered, Error> {
    use pharmakos_sim::knowledge::{AssetId, AssetKind};
    let age_ms = age_ms(now.raw(), mark.seen)?;
    let (kind, blueprint, unit) = match mark.kind {
        ContactKind::Unit(UnitKind::Commander) => (AssetKind::Commander, None, None),
        ContactKind::Unit(kind) => (AssetKind::Unit, None, Some(kind)),
        ContactKind::Structure(kind) => (AssetKind::Structure, Some(kind), None),
        ContactKind::Stake => (AssetKind::Beacon, None, None),
    };
    Ok(Remembered {
        asset: AssetId::new(mark.contact),
        kind,
        blueprint,
        unit,
        owner: SeatId::new(mark.contact_seat),
        at: view::voxel_of(mark.at),
        age_ms,
        told: Tick::new(mark.seen),
        told_age_ms: age_ms,
        unconfirmed: world.beacons().is_in_doubt(mark.poster),
    })
}

/// One `gp.api.v1.RememberedContact`: `look`, marked by the Stakes `marked_by`.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a look of a structure of no kind or of
/// a thing that is no unit, Stake or structure, and for an age past the wire's
/// `int32`.
fn remembered_contact(
    views: &mut ViewFeed,
    viewer: Viewer,
    titles: &Titles,
    look: &Remembered,
    marked_by: Vec<String>,
) -> Result<Json, Error> {
    use pharmakos_sim::knowledge::AssetKind;
    let id = look.asset.index();
    let of_unit = |kind: UnitKind| (view::unit_subtype(kind), strings::unit_title(kind));
    let (handle, name, words, drawn) =
        match look.kind {
            AssetKind::Commander => (
                views.unit_handle(viewer, id)?,
                "UNIT",
                of_unit(UnitKind::Commander),
                None,
            ),
            AssetKind::Unit => (
                views.unit_handle(viewer, id)?,
                "UNIT",
                of_unit(look.unit.ok_or_else(|| {
                    Error::internal("a seat remembers a unit and not what it was")
                })?),
                None,
            ),
            AssetKind::Beacon => (
                views.seen_beacon_name(viewer, super::knowledge::beacon_of(look)?)?,
                "BEACON",
                ("", strings::VIEW_BEACON),
                None,
            ),
            AssetKind::Structure => {
                let kind = look.blueprint.ok_or_else(|| {
                    Error::internal("a seat remembers a structure and not what it was")
                })?;
                (
                    views.structure_handle(viewer, id)?,
                    "STRUCTURE",
                    (view::structure_subtype(kind), titles.structure(kind)?),
                    Some(Look::of_structure(kind)),
                )
            }
            AssetKind::Wreck | AssetKind::Unknown => {
                return Err(Error::internal(
                    "a seat remembers a contact that is no unit, Stake or structure",
                ));
            }
        };
    let (subtype, title) = words;
    let text = |value: &str| Json::String(value.to_owned());
    let mut fields = vec![
        (String::from("id"), Json::String(handle)),
        (
            String::from("kind"),
            Json::String(pharmakos_proto::scope::wire_name(KIND_ENUM, name)),
        ),
        (String::from("subtype"), text(subtype)),
        (
            String::from("owner"),
            Json::String(view::owner_text(look.owner)),
        ),
        (String::from("at"), voxel(look.at)),
        (String::from("title"), text(title)),
    ];
    fields.extend(drawn.map(|look| (String::from("look"), look.json())));
    let held = look.held();
    fields.push((String::from("seen_age_ms"), wire_age(held.seen_ms)?));
    if let Some(told) = held.told_later() {
        fields.push((String::from("told_age_ms"), wire_age(told)?));
    }
    push_step(held.seen_ms, &mut fields);
    // Written only where true, as `ViewEntity`'s is.
    if held.unconfirmed {
        fields.push((String::from("unconfirmed"), Json::Bool(true)));
    }
    if !marked_by.is_empty() {
        fields.push((
            String::from("marked_by"),
            Json::Array(marked_by.into_iter().map(Json::String).collect()),
        ));
    }
    Ok(Json::Object(fields))
}

/// A listed beacon's trust (S4's slice 2; `holdfast.md`, section 13): its
/// grade in force to every viewer, and the hollow mark and the pip to its own
/// seat alone.
///
/// # Errors
///
/// `INTERNAL` when the sim has no grade or pressed record for a beacon the
/// view lists, or names no seat of the match for it.
fn holdfast_of(
    world: &World,
    viewer: Viewer,
    owner: u8,
    beacon: BeaconId,
) -> Result<Holdfast, Error> {
    let in_force = world
        .grade_in_force(beacon)
        .ok_or_else(|| Error::internal("a beacon the view lists has no grade in force"))?;
    // The hollow mark and the pip are the beacon's own seat's alone; an
    // enemy is told the grade in force and nothing else of its trust.
    let (pressed, entered) = if private_to(viewer, Some(owner)) {
        let record = world
            .pressed_grade(beacon)
            .ok_or_else(|| Error::internal("a beacon the view lists has no pressed record"))?;
        let entered = if record >= pharmakos_sim::holdfast::Grade::Vouched {
            None
        } else {
            Some(world.is_entered(beacon).ok_or_else(|| {
                Error::internal("a beacon the view lists names no seat of the match")
            })?)
        };
        ((record > in_force).then_some(record), entered)
    } else {
        (None, None)
    };
    Ok(Holdfast {
        in_force,
        pressed,
        entered,
    })
}

/// What the beacon's own seat is told of a Stake's surety (M4, `sur0`;
/// decisions-log item 314 (5)): `underwritten` on a guarantor, and on a ward
/// the guarantors that cover it, by the viewer's own names.
///
/// # Errors
///
/// `INTERNAL` when the sim names a guarantor with no beacon row, or as
/// [`ViewFeed::beacon_name`].
fn surety_fields(
    views: &mut ViewFeed,
    world: &World,
    viewer: Viewer,
    beacon: BeaconId,
) -> Result<Vec<(String, Json)>, Error> {
    let mut surety = Vec::new();
    if world.is_guarantor(beacon) {
        surety.push((String::from("underwritten"), Json::Bool(true)));
    }
    let guarantors = world.guarantors_of(beacon);
    if !guarantors.is_empty() {
        let mut names = Vec::with_capacity(guarantors.len());
        for guarantor in guarantors {
            let row = world
                .beacons()
                .row_of(guarantor)
                .map_err(|_| Error::internal("the sim named a guarantor with no beacon row"))?;
            names.push(Json::String(views.beacon_name(
                viewer,
                world,
                row.index(),
            )?));
        }
        surety.push((String::from("guarantors"), Json::Array(names)));
    }
    Ok(surety)
}

/// What a Stake's own seat is told of its study (M5's `study4`;
/// `StakeStudy`): the sim's own read of it ([`World::stake_study`]), the
/// Push's facts only in a Push (the Ledger clears them at the settlement),
/// and the proof on each bench in the line's order. `None` for a Stake with
/// no bench.
///
/// # Errors
///
/// `INTERNAL` for a run past the wire's `int32` of milliseconds.
fn study_field(
    views: &ViewFeed,
    world: &World,
    owner: u8,
    beacon: BeaconId,
    in_push: bool,
) -> Result<Option<Json>, Error> {
    let Some(study) = world.stake_study(beacon) else {
        return Ok(None);
    };
    let wide = |value: u64| Json::String(value.to_string());
    let mut fields: Vec<(String, Json)> = Vec::new();
    if let Some(run) = study.run {
        let run_ms = run
            .checked_mul(u64::from(
                pharmakos_sim::math::quantity::MS_PER_TICK.unsigned_abs(),
            ))
            .and_then(|ms| i32::try_from(ms).ok())
            .ok_or_else(|| {
                Error::internal(said!(
                    "a Stake's run of {} ticks is past the wire's milliseconds",
                    run
                ))
            })?;
        fields.push((String::from("run_ms"), Json::Number(run_ms.to_string())));
    }
    fields.extend([
        (String::from("online"), Json::Bool(study.standing.online())),
        (
            String::from("witnessed"),
            Json::Bool(study.standing == pharmakos_sim::study::StakeStanding::Witnessed),
        ),
    ]);
    if in_push {
        let book = match study.book {
            pharmakos_sim::study::StakeBook::NotYet => "NOT_YET",
            pharmakos_sim::study::StakeBook::Due => "DUE",
            pharmakos_sim::study::StakeBook::Marked => "MARKED",
        };
        fields.extend([
            (
                String::from("countersigned"),
                Json::Bool(study.countersigned),
            ),
            (
                String::from("book"),
                Json::String(pharmakos_proto::scope::wire_name(
                    "gp.api.v1.StakeStudy.Book",
                    book,
                )),
            ),
            (
                String::from("challenges_passed"),
                Json::Number(views.challenges_passed(beacon.raw()).to_string()),
            ),
        ]);
    }
    let mut proof = Vec::new();
    for line in pharmakos_sim::study::Line::ALL {
        if let Some(bench) = world.study().bench(owner, beacon.raw(), line) {
            proof.push(Json::Object(vec![
                (
                    String::from("line"),
                    Json::String(pharmakos_proto::scope::wire_name(
                        "gp.v1.BuildTarget.Line",
                        crate::surface::knowledge::line_proto_name(line),
                    )),
                ),
                (String::from("kept"), wide(bench.kept)),
                (String::from("loose"), wide(bench.loose)),
            ]));
        }
    }
    fields.push((String::from("proof"), Json::Array(proof)));
    Ok(Some(Json::Object(fields)))
}

/// A Proving House's line (M5's `study4`), told to its own seat alone, as a
/// Stake's study is; a ruin is nobody's, and is told none.
///
/// # Errors
///
/// `INTERNAL` for a House the sim holds no line for.
fn house_line_field(world: &World, id: u32) -> Result<(String, Json), Error> {
    let line = world.study().house_line(id).ok_or_else(|| {
        Error::internal(said!("Proving House {} studies no line the sim names", id))
    })?;
    Ok((
        String::from("line"),
        Json::String(pharmakos_proto::scope::wire_name(
            "gp.v1.BuildTarget.Line",
            crate::surface::knowledge::line_proto_name(line),
        )),
    ))
}

/// The beacons of [`visible_entities`], in table order, and after them the
/// viewer's own at their last reports ([`reported_beacons`]).
///
/// # Errors
///
/// As [`visible_entities`].
fn visible_beacons<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    drawn: &mut BTreeSet<u32>,
    out: &mut Vec<Json>,
) -> Result<(), Error> {
    let Reading { world, viewer, .. } = *reading;
    let beacons = world.beacons();
    let mut at_last_report = Vec::new();
    for row in 0..beacons.ids().len() {
        let hp = column(beacons.hit_points().get(row), "beacon", "hit-point")?;
        if column(beacons.frees().get(row), "beacon", "free")? || !hp.is_alive() {
            continue;
        }
        let owner = column(beacons.seats().get(row), "beacon", "seat")?;
        let at = view::voxel_of(column(beacons.positions().get(row), "beacon", "position")?);
        let top = world.rules().beacon_row().heights.top;
        let shown = reading.shown(Some(owner), at, top, own::stake_out(world, row));
        if shown == Shown::Hidden {
            continue;
        }
        if let Shown::LastReport(tick) = shown {
            at_last_report.push((row, tick));
            continue;
        }
        let id = column(beacons.ids().get(row), "beacon", "id")?;
        let max = world.beacon_max_hp(BeaconId::new(id));
        // The sim's one radius, as `list_beacons` reads it, on the viewer's own
        // beacons only (S3's `probw`, item 1).
        let sphere_radius = if private_to(viewer, Some(owner)) {
            let radius = world.sphere_radius_voxels_of(BeaconId::new(id));
            Some(u32::try_from(radius).map_err(|_| {
                Error::internal(said!("a beacon's sphere radius is {} voxels", radius))
            })?)
        } else {
            None
        };
        let beacon = BeaconId::new(id);
        let holdfast = holdfast_of(world, viewer, owner, beacon)?;
        // A seat's core is its one armed beacon (`beacon.core_weapon`), a
        // gun with no arc whose reach every viewer that sees it is told
        // (decisions-log items 299 and 307).
        let armed =
            crate::surface::knowledge::core_beacon_of(world, SeatId::new(owner)) == Some(id);
        let condition = Condition {
            hp: Some((view::hp_wire(hp)?, view::hp_wire(max)?)),
            reach: if armed {
                Some(view::core_reach(world.rules())?)
            } else {
                None
            },
            holdfast: Some(holdfast),
            ..Condition::default()
        };
        // The viewer's own name for it: a seat's own `b_NN`, anybody else's
        // `e_NN` (decisions-log item 127 (13)).
        let name = views.beacon_name(viewer, world, row)?;
        let mut listed = entity(
            &name,
            "BEACON",
            ("", strings::VIEW_BEACON),
            Some(owner),
            at,
            condition,
        );
        // Written here, the one reader of the sphere in this module, so the
        // sim's census of sphere readers (`crates/sim/tests/spire.rs`) names
        // one function of the view: before the title, in field order.
        if let (Some(radius), Json::Object(entries)) = (sphere_radius, &mut listed) {
            let before_title = entries
                .len()
                .checked_sub(1)
                .ok_or_else(|| Error::internal("a view entity was written with no title"))?;
            entries.insert(
                before_title,
                (
                    String::from("sphere_radius_voxels"),
                    Json::Number(radius.to_string()),
                ),
            );
        }
        // Surety (M4; `holdfast.md`, section 7): a guarantor's mark and a
        // ward's guarantors are the beacon's own seat's alone, as the hollow
        // mark is.
        if private_to(viewer, Some(owner)) {
            let surety = surety_fields(views, world, viewer, beacon)?;
            // Study (M5's `study4`): a Stake's run, witnesses and proof are
            // its own seat's alone, as its surety is.
            let study = study_field(views, world, owner, beacon, reading.in_push)?;
            // Doubt, and a core's own gun stripped (M6's `tamp4a`): told to
            // the Stake's own seat alone, and never written false. The test
            // switch's view shows a doubt before its seat is told of it.
            let doubt = if reading.every.is_some() {
                beacons.is_in_doubt(beacon)
            } else {
                reading.held.tells_doubt(world, beacon)
            };
            let told = [
                ("in_doubt", doubt),
                (
                    "stripped",
                    column(beacons.stripped().get(row), "beacon", "strip")?,
                ),
            ];
            if let Json::Object(entries) = &mut listed {
                entries.extend(surety);
                entries.extend(study.map(|study| (String::from("study"), study)));
                entries.extend(
                    told.into_iter()
                        .filter(|(_, on)| *on)
                        .map(|(name, on)| (String::from(name), Json::Bool(on))),
                );
            }
        }
        let contact = asset_of(pharmakos_sim::knowledge::AssetId::of_beacon(beacon))?;
        drawn.insert(contact.raw());
        extend(&mut listed, marks_of(views, reading, contact)?)?;
        let asset = armed.then_some(contact);
        let fired = fire_slot(world, asset)?;
        tell_fired(views, reading, fired, &mut listed)?;
        out.push(Reading::<V>::marked(listed, shown)?);
    }
    reported_beacons(reading, at_last_report, out)
}

/// The viewer's own Stakes at their last reports: `standing`, the rows of those
/// that stand out of touch and are not drawn as they stand, each with the tick
/// of its report, and every one that fell so and
/// whose loss the viewer was not told ([`own::LastTold::fallen_stakes_of`]). In
/// the order of their ids, the fallen among the standing, so that no order and
/// no field says which is which.
///
/// # Errors
///
/// As [`visible_entities`].
fn reported_beacons<V: Vision>(
    reading: &Reading<'_, V>,
    standing: Vec<(usize, u32)>,
    out: &mut Vec<Json>,
) -> Result<(), Error> {
    let mut told = BTreeMap::new();
    for (row, reported) in standing {
        let held = reading.last_told.stake(row).ok_or_else(|| {
            Error::internal("a Stake drawn at its last report is one its seat was never told")
        })?;
        told.insert(held.id, (*held, reported));
    }
    if let (true, None, Viewer::Seat(seat)) = (reading.by_report, reading.every, reading.viewer) {
        for (held, reported) in reading.last_told.fallen_stakes_of(reading.world, seat) {
            told.insert(held.id, (held, reported));
        }
    }
    for (held, reported) in told.into_values() {
        let listed = reported_beacon(reading.world, &held)?;
        out.push(reading.reported(listed, reported)?);
    }
    Ok(())
}

/// The viewer's own Stake `held` at its last report: its name, that it is a
/// Stake and whose, where it stands, and what its pressed record holds, which
/// only the seat's own commander writes, by hand (`ViewEntity.grade`). The
/// grade in force, which the seat's roll moves, is not told.
///
/// # Errors
///
/// As [`visible_entities`].
fn reported_beacon(world: &World, held: &own::ToldStake) -> Result<Json, Error> {
    let owner = SeatId::new(held.seat);
    let armed = crate::surface::knowledge::core_beacon_of(world, owner) == Some(held.id);
    let condition = Condition {
        reach: if armed {
            Some(view::core_reach(world.rules())?)
        } else {
            None
        },
        holdfast: Some(Holdfast {
            in_force: held.pressed,
            pressed: None,
            entered: None,
        }),
        ..Condition::default()
    };
    Ok(entity(
        &pharmakos_sim::tables::own_beacon_name(held.ordinal),
        "BEACON",
        ("", strings::VIEW_BEACON),
        Some(held.seat),
        view::voxel_of(held.at),
        condition,
    ))
}

/// The viewer's own units at their last reports: every one out of touch, less
/// those `drawn` as they stand, which a sensor that tells the viewer sees, and
/// those whose fall it was told. In the order of their ids, the fallen among
/// the standing, so that no order and no field says which is which.
///
/// # Errors
///
/// As [`visible_entities`].
fn reported_units<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    drawn: &BTreeSet<u32>,
    out: &mut Vec<Json>,
) -> Result<(), Error> {
    let (true, None, Viewer::Seat(seat)) = (reading.by_report, reading.every, reading.viewer)
    else {
        return Ok(());
    };
    for report in own::units_out_of(reading.world, seat) {
        if drawn.contains(&report.unit) || reading.last_told.told_lost(report.unit) {
            continue;
        }
        let kind = unit_kind(report.kind)?;
        let handle = views.unit_handle(reading.viewer, report.unit)?;
        let listed = entity(
            &handle,
            "UNIT",
            (view::unit_subtype(kind), strings::unit_title(kind)),
            Some(report.seat),
            view::voxel_of(report.at),
            Condition::default(),
        );
        out.push(reading.reported(listed, report.reported)?);
    }
    Ok(())
}

/// The unit kind a sim row holds as `raw`.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a kind this build does not name.
fn unit_kind(raw: u8) -> Result<UnitKind, Error> {
    UnitKind::from_id(raw).ok_or_else(|| {
        Error::internal(said!(
            "a unit row holds kind {}, which this build does not name",
            raw
        ))
    })
}

/// The units of [`visible_entities`], in table order, and after them the
/// viewer's own at their last reports ([`reported_units`]).
///
/// # Errors
///
/// As [`visible_entities`].
fn visible_units<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    drawn: &mut BTreeSet<u32>,
    out: &mut Vec<Json>,
) -> Result<(), Error> {
    let Reading { world, viewer, .. } = *reading;
    let units = world.units();
    for row in 0..units.ids().len() {
        let hp = column(units.hit_points().get(row), "unit", "hit-point")?;
        if column(units.frees().get(row), "unit", "free")? || !hp.is_alive() {
            continue;
        }
        let owner = column(units.seats().get(row), "unit", "seat")?;
        let at = view::voxel_of(column(units.positions().get(row), "unit", "position")?);
        let kind = unit_kind(column(units.kinds().get(row), "unit", "kind")?)?;
        let top = world.rules().unit(kind).heights.top;
        let id = column(units.ids().get(row), "unit", "id")?;
        let report = own::unit_out(world, UnitId::new(id)).map(|report| report.reported);
        let shown = reading.shown(Some(owner), at, top, report);
        if matches!(shown, Shown::Hidden | Shown::LastReport(_)) {
            continue;
        }
        drawn.insert(id);
        let heading = column(units.headings().get(row), "unit", "heading")?;
        let condition = Condition {
            hp: Some((
                view::hp_wire(hp)?,
                view::hp_wire(world.rules().unit(kind).hp)?,
            )),
            heading: Some(u32::from(heading.raw())),
            ..Condition::default()
        };
        let handle = views.unit_handle(viewer, id)?;
        let mut listed = entity(
            &handle,
            "UNIT",
            (view::unit_subtype(kind), strings::unit_title(kind)),
            Some(owner),
            at,
            condition,
        );
        let contact = asset_of(pharmakos_sim::knowledge::AssetId::of_unit(UnitId::new(id)))?;
        extend(&mut listed, marks_of(views, reading, contact)?)?;
        if kind == UnitKind::Commander
            && private_to(viewer, Some(owner))
            && let Some(work) = hand_work_field(views, world, viewer, SeatId::new(owner))?
        {
            extend(&mut listed, vec![(String::from("hand_work"), work)])?;
        }
        if let Some(out_ms) = out_ms(reading, owner, UnitId::new(id))? {
            extend(&mut listed, vec![(String::from("out_ms"), out_ms)])?;
        }
        let asset = world.rules().unit(kind).weapon.is_some().then_some(contact);
        let fired = fire_slot(world, asset)?;
        tell_fired(views, reading, fired, &mut listed)?;
        out.push(Reading::<V>::marked(listed, shown)?);
    }
    reported_units(views, reading, drawn, out)
}

/// `ViewEntity.out_ms` (M7's `sense2-seen`): how long the viewer's own living
/// unit `unit` has been out in a Lull, counted as the briefing's `units_out`
/// counts it, from the last tick it stood at a Stake that speaks for its seat.
/// `None` for one that is not out, for a commander, which has no last report,
/// for another seat's, and in every other phase.
///
/// # Errors
///
/// As [`age_ms`] and [`wire_age`].
fn out_ms<V: Vision>(
    reading: &Reading<'_, V>,
    owner: u8,
    unit: UnitId,
) -> Result<Option<Json>, Error> {
    if !reading.in_lull || !reading.is_own(Some(owner)) {
        return Ok(None);
    }
    let now = reading.now.raw();
    reading
        .world
        .last_reports()
        .of(unit)
        .filter(|report| report.left < now)
        .map(|report| wire_age(age_ms(now, report.left)?))
        .transpose()
}

/// The work `owner`'s commander has under way at an enemy's gun or key-core
/// (M6's `tamp4a`; `gp.api.v1.HandWork`), read through the sim's own
/// `World::hand_at_work`, or `None` while it does none. For the commander's
/// own seat and a spectator with no fog alone: the enemy is never told the
/// clock.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for work at a beacon the table does not
/// hold, or a time past the wire's milliseconds, and as [`visible_entities`].
fn hand_work_field(
    views: &mut ViewFeed,
    world: &World,
    viewer: Viewer,
    owner: SeatId,
) -> Result<Option<Json>, Error> {
    use pharmakos_proto::gp::v1::tamper_row::Act;
    use pharmakos_sim::tamper::Stripped;
    let Some(hand) = world.hand_at_work(owner) else {
        return Ok(None);
    };
    let row = world
        .beacons()
        .row_of(hand.beacon)
        .map_err(|_| Error::internal("a commander works at a Stake the beacon table lacks"))?;
    let stake = views.beacon_name(viewer, world, row.index())?;
    let act = match hand.strips {
        Stripped::Machine(_) => Act::StripMachine,
        Stripped::Stake => Act::StripStake,
    };
    let left_ms = i32::try_from(hand.left)
        .ok()
        .and_then(|ticks| ticks.checked_mul(pharmakos_sim::math::quantity::MS_PER_TICK))
        .ok_or_else(|| {
            Error::internal(said!(
                "a commander's work has {} ticks left, past the wire's milliseconds",
                hand.left
            ))
        })?;
    let at = view::voxel_of(hand.at);
    let number = |value: i32| Json::Number(value.to_string());
    Ok(Some(Json::Object(vec![
        (String::from("beacon_id"), Json::String(stake)),
        (
            String::from("at"),
            Json::Object(vec![
                (String::from("x"), number(at.x)),
                (String::from("y"), number(at.y)),
                (String::from("z"), number(at.z)),
            ]),
        ),
        (
            String::from("act"),
            Json::String(pharmakos_proto::scope::wire_name(
                crate::surface::planning::TAMPER_ACT_ENUM,
                act.as_str_name(),
            )),
        ),
        (String::from("working"), Json::Bool(hand.working)),
        (String::from("left_ms"), number(left_ms)),
        (
            String::from("title"),
            Json::String(strings::hand_work_title(hand.strips, hand.working)),
        ),
    ])))
}

/// An asset's id, for [`tell_fired`] and [`marks_of`]; a row whose id makes no asset id is the
/// sim and the gateway disagreeing about its tables.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for an id that makes no asset id.
fn asset_of(
    asset: Result<pharmakos_sim::knowledge::AssetId, pharmakos_sim::ids::IdError>,
) -> Result<pharmakos_sim::knowledge::AssetId, Error> {
    asset.map_err(|_| Error::internal("a row the view lists has no asset id"))
}

/// The asset id of structure `id`, of `kind`, when it has a weapon to tell `fired` of, for
/// [`tell_fired`]: `None` for a ruin, which fires nothing, and for a kind with no weapon.
///
/// # Errors
///
/// As [`asset_of`].
fn structure_asset(
    world: &World,
    kind: StructureKind,
    ruined: bool,
    id: u32,
) -> Result<Option<pharmakos_sim::knowledge::AssetId>, Error> {
    let armed = world
        .rules()
        .structure(kind)
        .is_some_and(|row| row.weapon.is_some());
    if ruined || !armed {
        return Ok(None);
    }
    asset_of(pharmakos_sim::knowledge::AssetId::of_structure(
        pharmakos_sim::tables::StructureId::new(id),
    ))
    .map(Some)
}

/// Writes `ViewEntity.fired` on `listed` for an armed asset (`fired`, its slot and id, `None`
/// for one with no weapon): `true`, in a Push, when the viewer may be told it fired since its
/// last complete listing ([`ViewFeed::fired`]): at a tick when the gun was its own and in touch,
/// or a sensor that tells it what it sees covered the gun (M7's `sense2-told` and
/// `sense2-push`), or its fog was lifted (decisions-log item 289, which replaced item 283's
/// window). It goes out with the asset, under the fog that lets the asset out.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the feed loses the viewer's slot.
fn tell_fired<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    fired: Option<(usize, u32)>,
    listed: &mut Json,
) -> Result<(), Error> {
    let Some(gun) = fired else {
        return Ok(());
    };
    if reading.in_push && views.fired(reading.viewer, gun, reading.filter.policy())? {
        extend(listed, vec![(String::from("fired"), Json::Bool(true))])?;
    }
    Ok(())
}

/// An armed asset's slot in the Push's shot table and its id, for [`tell_fired`], or `None`
/// for an asset with no weapon.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for an armed asset with no slot: the sim and the gateway
/// disagreeing about its rows.
fn fire_slot(
    world: &World,
    asset: Option<pharmakos_sim::knowledge::AssetId>,
) -> Result<Option<(usize, u32)>, Error> {
    let Some(asset) = asset else {
        return Ok(None);
    };
    world
        .shot_slot(asset)
        .map(|slot| Some((slot, asset.raw())))
        .ok_or_else(|| Error::internal("an armed asset the view lists has no shot slot"))
}

/// `fields` written after what [`entity`] wrote, in field order.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when `listed` is not the object
/// [`entity`] writes, so no field is dropped unsaid.
fn extend(listed: &mut Json, fields: Vec<(String, Json)>) -> Result<(), Error> {
    let Json::Object(entries) = listed else {
        return Err(Error::internal("a view entity was written as no object"));
    };
    entries.extend(fields);
    Ok(())
}

/// `marked_by` and `unconfirmed` for the unit, structure or Stake `contact`,
/// which the entities list (S4's slice 3 and M6's `tamp4a`; a structure's and a
/// Stake's from M7's `sense2-seen`): the Stakes whose machines hold a mark of it
/// now ([`Reading::marks_heard`]), and whether every one of them is in doubt.
/// Nothing where none does. A mark whose Stake is out of touch is no news its
/// seat has had, in a Push or a Lull, and is left out of a fogged seat's every
/// view but the test switch's (M7's `sense2-push`).
///
/// # Errors
///
/// As [`Reading::marks`] and [`visible_entities`].
fn marks_of<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    contact: pharmakos_sim::knowledge::AssetId,
) -> Result<Vec<(String, Json)>, Error> {
    let mut marks = if reading.every.is_some() {
        reading.marks()?
    } else {
        reading.marks_heard()?
    };
    marks.retain(|(mark, _)| mark.contact == contact.raw());
    let (marked_by, confirmed) = stakes_of(views, reading, &marks)?;
    let mut fields = Vec::new();
    if !marked_by.is_empty() {
        fields.push((
            String::from("marked_by"),
            Json::Array(marked_by.into_iter().map(Json::String).collect()),
        ));
        if !confirmed {
            fields.push((String::from("unconfirmed"), Json::Bool(true)));
        }
    }
    Ok(fields)
}

/// The Stakes that hold `marks`, by this viewer's names, each once in the order
/// the marks were posted; and whether one of them is not in doubt, so that the
/// contact counts for a card.
///
/// # Errors
///
/// As [`ViewFeed::beacon_name`].
fn stakes_of<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    marks: &[(MarkRow, usize)],
) -> Result<(Vec<String>, bool), Error> {
    let mut names: Vec<String> = Vec::new();
    let mut confirmed = false;
    for (mark, row) in marks {
        confirmed |= !reading.world.beacons().is_in_doubt(mark.poster);
        let name = views.beacon_name(reading.viewer, reading.world, *row)?;
        if !names.contains(&name) {
            names.push(name);
        }
    }
    Ok((names, confirmed))
}

/// The cables of [`visible_entities`] (S4's slice 3): the viewer's own, or
/// every one for a spectator with no fog, in the order the sim named them,
/// each with its two Stakes in walk order, whether it is whole, and where it
/// is first cut. A cable is the seat's own knowledge, as its wall targets
/// are: it is listed wherever its Stakes stand, as the seat's own voxels
/// draw it, and whether it joins its Stakes is its network's link state,
/// told wherever it lies. Where it is missing is told at the first bare column
/// the viewer sees now, by the fog filter's test for a place in the world at
/// the ground's top there (decisions-log item 288): with every one out of
/// sight, the seat knows only that the link is down, and a second cut nobody
/// saw takes nothing from the one it sees (M7's `sense1c-reads`). This holds
/// for a cable never yet whole as well, whose first gap is where laying
/// stands.
///
/// A cable that went with a Stake whose fall the viewer was not told
/// ([`own::LastTold::fallen_cables_of`]) is listed as it was, since its going
/// would tell the fall. Where a seat is told its own things by their last
/// reports, its cables are listed in the order of their ends, so that no order
/// says which one that is.
///
/// # Errors
///
/// As [`visible_entities`].
fn visible_cables<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    titles: &Titles,
    out: &mut Vec<Json>,
) -> Result<(), Error> {
    let Reading { world, viewer, .. } = *reading;
    let kind = pharmakos_sim::tables::StructureKind::Cable;
    let mut listed: Vec<(Option<usize>, u8, [BeaconId; 2])> = world
        .cables()
        .rows()
        .iter()
        .enumerate()
        .filter(|(_, cable)| private_to(viewer, Some(cable.seat)))
        .map(|(at, cable)| (Some(at), cable.seat, cable.ends))
        .collect();
    if let (true, None, Viewer::Seat(seat)) = (reading.by_report, reading.every, viewer) {
        for cable in reading.last_told.fallen_cables_of(seat) {
            if listed.iter().all(|(_, _, ends)| *ends != cable.ends) {
                listed.push((None, seat.raw(), cable.ends));
            }
        }
        // item 62: a seat names one cable between two Stakes, and one kept
        // twice is listed once, so the key is total.
        listed.sort_unstable_by_key(|(_, _, ends)| *ends);
        listed.dedup_by_key(|(_, _, ends)| *ends);
    }
    for (row, owner, ends) in listed {
        let mut names: Vec<String> = Vec::with_capacity(2);
        let mut places: Vec<[pharmakos_sim::math::fixed::Fx; 3]> = Vec::with_capacity(2);
        for end in ends {
            if let Some((name, at)) = cable_end(views, reading, end, row.is_none())? {
                names.push(name);
                places.push(at);
            }
        }
        // A cable one of whose ends is gone joins nothing, and the sim
        // forgets it at the tick's end.
        let ([from, to], 2) = (places.as_slice(), names.len()) else {
            continue;
        };
        let column_of = pharmakos_sim::targeting::column_of;
        let run = [column_of(*from), column_of(*to)];
        let laid_by = SeatId::new(owner);
        let gap = pharmakos_sim::cable::first_gap(world.voxels(), laid_by, run[0], run[1]);
        // One the world holds no more is read off its run alone.
        let whole = match row {
            Some(at) => world.is_cable_whole(at),
            None => gap.is_none(),
        };
        // The column is what is told, at the first end's height: the ground's
        // height there may lie under the seat's fog, which no answer tells.
        // The network is read from the voxels at a tick's end, and nothing
        // edits them between ticks, so the two always agree.
        let first = view::voxel_of(*from);
        let (cut_at, shown) = match (whole, gap) {
            (true, None) => (None, Shown::Live),
            (false, Some(_)) => pharmakos_sim::cable::laid_columns(run[0], run[1])
                .filter(|column| {
                    !pharmakos_sim::cable::column_holds(world.voxels(), laid_by, *column)
                })
                .find_map(|[x, y]| {
                    let ground = view::voxel_of(world.standing_point([x, y, 0]));
                    let shown = reading.shown(None, ground, Height::PLACE, None);
                    (shown != Shown::Hidden).then_some((Some(Voxel { x, y, z: first.z }), shown))
                })
                .unwrap_or((None, Shown::Hidden)),
            (true, Some(_)) | (false, None) => {
                return Err(Error::internal(said!(
                    "the network reads a cable of seat {} as {} and its run says otherwise",
                    owner,
                    if whole { "whole" } else { "cut" }
                )));
            }
        };
        let handle = views.cable_handle(viewer, ends)?;
        let mut listed = entity(
            &handle,
            "CABLE",
            (view::structure_subtype(kind), titles.structure(kind)?),
            Some(owner),
            first,
            Condition::default(),
        );
        let mut fields = vec![
            (
                String::from("cable_ends"),
                Json::Array(names.iter().cloned().map(Json::String).collect()),
            ),
            (String::from("whole"), Json::Bool(whole)),
        ];
        if let Some(cut) = cut_at {
            fields.push((String::from("cut_at"), voxel(cut)));
        }
        extend(&mut listed, fields)?;
        out.push(Reading::<V>::marked(listed, shown)?);
    }
    Ok(())
}

/// One end of a cable [`visible_cables`] lists: its viewer's name for the Stake
/// and where that stands, or, of a cable `kept` past a fall its seat was not
/// told, where the seat was last told it does; `None` for a Stake that is gone.
///
/// # Errors
///
/// As [`visible_entities`].
fn cable_end<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    end: BeaconId,
    kept: bool,
) -> Result<Option<(String, [pharmakos_sim::math::fixed::Fx; 3])>, Error> {
    let Reading { world, viewer, .. } = *reading;
    if kept {
        let known = reading.last_told.known_stake(end);
        return Ok(known.map(|held| {
            (
                pharmakos_sim::tables::own_beacon_name(held.ordinal),
                held.at,
            )
        }));
    }
    match world.beacons().row_of(end) {
        Ok(row) => {
            let row = row.index();
            let at = column(world.beacons().positions().get(row), "beacon", "position")?;
            Ok(Some((views.beacon_name(viewer, world, row)?, at)))
        }
        // Its Stake is gone.
        Err(_) => Ok(None),
    }
}

/// What [`ranges_of`] answers: the fields of [`Condition`] a gun fills, and the
/// one a Sensor Spire does.
#[derive(Clone, Copy, Default)]
struct Ranges {
    heading: Option<u32>,
    arc_reach: Option<u32>,
    reach: Option<(u32, Option<u32>)>,
    pulse_reach: Option<u32>,
}

/// What a seat sees of a structure's gun: a Sentry's facing as the wire's
/// heading and its arc's reach beside it (S4's slice 1; decisions-log item
/// 256), and a gun with no arc's reach and blast (decisions-log items 299
/// and 307), standing or going up, the viewer's own or another seat's in
/// live vision alike, as a heading is of a unit (S2's plan's decision 5).
/// Each is the rules table's or the sim's own, and says nothing of the rote
/// the gun runs. A Sensor Spire's pulse's reach is told the same way (M7's
/// `sense1d-pulse`). A ruin has none: it faces nowhere and fires on nothing.
///
/// # Errors
///
/// As [`visible_entities`].
fn ranges_of(world: &World, rotation: u8, kind: StructureKind) -> Result<Ranges, Error> {
    if kind == StructureKind::Sentry {
        let heading = view::facing_heading(rotation)?;
        return Ok(Ranges {
            heading: Some(heading),
            arc_reach: Some(view::sentry_reach(world.rules())?),
            ..Ranges::default()
        });
    }
    Ok(Ranges {
        reach: view::gun_reach(world.rules(), kind)?,
        pulse_reach: view::pulse_reach(world.rules(), kind),
        ..Ranges::default()
    })
}

/// Whether the structure in `row`, of seat `owner`, is a ruin. The sim marks a
/// ruin twice -- its tick in `ruined_at`, and a no-seat owner -- and the two
/// must agree.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] where they do not.
fn is_ruined(world: &World, row: usize, owner: Option<u8>) -> Result<bool, Error> {
    let ruined_at = column(
        world.structures().ruined_at().get(row),
        "structure",
        "ruined-at",
    )?;
    let ruined = ruined_at != NOT_RUINED;
    if ruined == owner.is_some() {
        return Err(Error::internal(said!(
            "structure row {} is {} by its ruined-at tick and {} by its seat",
            row,
            if ruined { "a ruin" } else { "standing" },
            if owner.is_some() {
                "a seat's"
            } else {
                "nobody's"
            }
        )));
    }
    Ok(ruined)
}

/// The structures of [`visible_entities`], in table order, and after them the
/// viewer's own at their last reports ([`reported_structures`]).
///
/// # Errors
///
/// As [`visible_entities`].
fn visible_structures<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    titles: &Titles,
    drawn: &mut BTreeSet<u32>,
    out: &mut Vec<Json>,
) -> Result<(), Error> {
    let Reading { world, viewer, .. } = *reading;
    let structures = world.structures();
    let mut at_last_report: BTreeMap<u32, (own::ToldStructure, u32)> = BTreeMap::new();
    for row in 0..structures.ids().len() {
        let hp = column(structures.hit_points().get(row), "structure", "hit-point")?;
        if column(structures.frees().get(row), "structure", "free")? || !hp.is_alive() {
            continue;
        }
        let raw_owner = column(structures.seats().get(row), "structure", "seat")?;
        // A ruin is nobody's (its seat is the sim's no-seat value), and it is
        // filtered and drawn as nobody's rather than as a seat's.
        let owner = SeatId::new(raw_owner).is_some().then_some(raw_owner);
        let at = view::voxel_of(column(
            structures.positions().get(row),
            "structure",
            "position",
        )?);
        let kind = structure_kind(column(structures.kinds().get(row), "structure", "kind")?)?;
        let top = pharmakos_sim::sight::structure_top(world.rules(), kind);
        let report = reading.last_told.structure_out(world, row);
        let shown = reading.shown(owner, at, top, report.map(|(_, reported)| reported));
        if let (Shown::LastReport(_), Some((told, reported))) = (shown, report) {
            at_last_report.insert(told.id, (told, reported));
            continue;
        }
        if shown == Shown::Hidden {
            continue;
        }
        let id = column(structures.ids().get(row), "structure", "id")?;
        let hp = match world.structure_max_hp(kind) {
            Some(max) if owner.is_some() => Some((view::hp_wire(hp)?, view::hp_wire(max)?)),
            // A wall has no hit points of its own, and a ruin shows none.
            _ => None,
        };
        // A wall is voxels, never a row of this table (`visible_walls` lists
        // walls), so a row of the wall's kind is the sim and the gateway
        // disagreeing about what a structure row is.
        if kind == StructureKind::Wall {
            return Err(Error::internal(said!(
                "structure row {} is of the wall's kind, and a wall is never a structure row",
                row
            )));
        }
        let handle = views.structure_handle(viewer, id)?;
        // A ruin is listed as one (`ViewEntity.Kind.RUIN`), keeping the
        // subtype of the structure it was and the handle it had.
        let ruined = is_ruined(world, row, owner)?;
        // Going up: the sim's own column, told where the viewer may be told it
        // (S3's `probw`, item 2), and never on a ruin, which is nobody's.
        let building = !ruined
            && private_to(viewer, owner)
            && column(structures.building().get(row), "structure", "building")?;
        let name = titles.structure(kind)?;
        let title = if ruined {
            strings::ruined(name)
        } else if building {
            strings::going_up(name)
        } else {
            String::from(name)
        };
        let Ranges {
            heading,
            arc_reach,
            reach,
            pulse_reach,
        } = if ruined {
            Ranges::default()
        } else {
            let rotation = column(structures.rotations().get(row), "structure", "rotation")?;
            ranges_of(world, rotation, kind)?
        };
        let condition = Condition {
            hp,
            heading,
            building,
            arc_reach,
            reach,
            pulse_reach,
            look: Some(Look::of_structure(kind)),
            holdfast: None,
        };
        let mut listed = entity(
            &handle,
            if ruined { "RUIN" } else { "STRUCTURE" },
            (view::structure_subtype(kind), &title),
            owner,
            at,
            condition,
        );
        if !ruined && private_to(viewer, owner) {
            extend(&mut listed, own_structure_fields(world, row, kind, id)?)?;
        }
        let contact = asset_of(pharmakos_sim::knowledge::AssetId::of_structure(
            pharmakos_sim::tables::StructureId::new(id),
        ))?;
        drawn.insert(contact.raw());
        // A ruin is nobody's contact: a mark is of what stands.
        if !ruined {
            extend(&mut listed, marks_of(views, reading, contact)?)?;
        }
        let asset = structure_asset(world, kind, ruined, id)?;
        let fired = fire_slot(world, asset)?;
        tell_fired(views, reading, fired, &mut listed)?;
        out.push(Reading::<V>::marked(listed, shown)?);
    }
    reported_structures(views, reading, titles, at_last_report, out)
}

/// The viewer's own structures at their last reports: `standing`, those that
/// stand out of touch and are not drawn as they stand, and every one that fell
/// so and whose loss the viewer was not told ([`own::LastTold::fallen_of`]). In
/// the order of their ids, the fallen among the standing, so that no order and
/// no field says which is which. Each as the kind of thing it is, where it
/// stood and how it faced then, and nothing of how it is now.
///
/// # Errors
///
/// As [`visible_entities`].
fn reported_structures<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    titles: &Titles,
    standing: BTreeMap<u32, (own::ToldStructure, u32)>,
    out: &mut Vec<Json>,
) -> Result<(), Error> {
    let mut told = standing;
    if let (true, None, Viewer::Seat(seat)) = (reading.by_report, reading.every, reading.viewer) {
        for (held, reported) in reading.last_told.fallen_of(reading.world, seat) {
            told.insert(held.id, (held, reported));
        }
    }
    for (id, (held, reported)) in told {
        let kind = structure_kind(held.kind)?;
        let Ranges {
            heading,
            arc_reach,
            reach,
            pulse_reach,
        } = ranges_of(reading.world, held.rotation, kind)?;
        let handle = views.structure_handle(reading.viewer, id)?;
        let listed = entity(
            &handle,
            "STRUCTURE",
            (view::structure_subtype(kind), titles.structure(kind)?),
            Some(held.seat),
            view::voxel_of(held.at),
            Condition {
                heading,
                arc_reach,
                reach,
                pulse_reach,
                look: Some(Look {
                    shape: view::structure_shape(kind),
                    size: view::STRUCTURE_SIZE,
                }),
                ..Condition::default()
            },
        );
        out.push(reading.reported(listed, reported)?);
    }
    Ok(())
}

/// The structure kind a sim row holds as `raw`.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a kind this build does not name.
fn structure_kind(raw: u8) -> Result<StructureKind, Error> {
    StructureKind::from_id(raw).ok_or_else(|| {
        Error::internal(said!(
            "a structure row holds kind {}, which this build does not name",
            raw
        ))
    })
}

/// What only a standing structure's own seat and a spectator with no fog are
/// told of it, beyond its condition: a Proving House's line, and that a gun was
/// stripped by a hand (M6's `tamp4a`), never written false.
///
/// # Errors
///
/// As [`visible_entities`].
fn own_structure_fields(
    world: &World,
    row: usize,
    kind: StructureKind,
    id: u32,
) -> Result<Vec<(String, Json)>, Error> {
    let mut fields = Vec::new();
    if kind == StructureKind::ProvingHouse {
        fields.push(house_line_field(world, id)?);
    }
    if column(world.structures().stripped().get(row), "structure", "strip")? {
        fields.push((String::from("stripped"), Json::Bool(true)));
    }
    Ok(fields)
}

/// The walls of [`visible_entities`] (S3's `probw`, item 5, as its review's
/// fix pass 1 redesigned it).
///
/// A wall is voxels, not a row: the material of a wall voxel names the seat
/// that built it. Two readings, by who is asking:
///
/// * **Its own seat, and a no-fog spectator** ([`private_to`]): each wall
///   Build target with a voxel of its seat standing in its box is one entity,
///   at the box's lowest corner at its lowest standing voxel, a `SLAB` its
///   box's size up to its top; and every standing wall voxel of the seat that
///   no listed target's box holds -- a wall whose target was dropped, or whose
///   beacon is gone, still stands -- is grouped as below. Two targets with one
///   box and one top are one wall.
/// * **Any other viewer**: a wall is derived from the wall voxels **this
///   viewer sees** and nothing else -- never the owner's targets, boxes, tops
///   or beacons, which are its Build settings and its build progress (S2's
///   plan's decision 5; the owner's "Own seat only", decisions-log item 168
///   (11)). The seen voxels of each seat are grouped by face contact into
///   walls ([`wall_groups`]), each listed once, as the box around its voxels,
///   its handle carried over, within that seat's material, from the
///   lowest-numbered group this viewer was last shown that shares a voxel
///   with it ([`ViewFeed::wall_group_handles`]: a join keeps the lower
///   handle, a split keeps it on the part holding the least voxel). So
///   nothing in
///   the answer changes when the owner changes its settings and the voxels
///   the viewer sees do not. What the viewer can still infer is what its eyes
///   give it: a wall it sees crumble, grow or split, and how many separate
///   walls it sees.
///
/// Listed as `structure`, subtype `wall`, with no hit points, in seat order,
/// each seat's targets before its groups. Read-only: nothing here writes the
/// world.
///
/// # Errors
///
/// As [`visible_entities`], and [`crate::error::Code::Internal`] for a wall
/// target whose beacon names no live row (a beacon's targets go with it) or
/// whose size does not fit the wire's `uint32`.
fn visible_walls<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    titles: &Titles,
    out: &mut Vec<Json>,
) -> Result<(), Error> {
    let Reading { world, viewer, .. } = *reading;
    let title = titles.structure(StructureKind::Wall)?;
    let standing = views.standing_walls(world)?;
    let mut targets_of: Vec<(u8, Vec<WallTarget>)> = Vec::new();
    let mut groups: Vec<(u8, BTreeSet<[i32; 3]>)> = Vec::new();
    // The voxels only the test switch's view shows, each of one seat's wall.
    let mut untold: BTreeSet<[i32; 3]> = BTreeSet::new();
    for seat in seats_of(&standing) {
        let theirs = of_seat(&standing, seat).into_iter();
        if private_to(viewer, Some(seat)) {
            let mine: BTreeSet<[i32; 3]> = theirs.collect();
            let (held, orphans) = own_walls(reported_walls(reading, seat)?, &mine);
            targets_of.push((seat, held));
            groups.extend(wall_groups(&orphans).into_iter().map(|group| (seat, group)));
        } else {
            let seen: BTreeSet<[i32; 3]> = theirs
                .filter(|[x, y, z]| {
                    let at = Voxel {
                        x: *x,
                        y: *y,
                        z: *z,
                    };
                    let shown = reading.ground_shown(SeatId::new(seat), at);
                    if shown == Shown::Unreported {
                        untold.insert([*x, *y, *z]);
                    }
                    shown != Shown::Hidden
                })
                .collect();
            groups.extend(wall_groups(&seen).into_iter().map(|group| (seat, group)));
        }
    }
    let mut group_handles = views.wall_group_handles(viewer, &groups)?.into_iter();
    let mut pending = groups.into_iter().peekable();
    for seat in seats_of(&standing) {
        if let Some((_, held)) = targets_of.iter().find(|(owner, _)| *owner == seat) {
            for (key, low, high) in held {
                let handle = views.wall_handle(viewer, *key)?;
                out.push(wall_entity(&handle, title, seat, *low, *high)?);
            }
        }
        while let Some((_, group)) = pending.next_if(|(owner, _)| *owner == seat) {
            let handle = group_handles.next().ok_or_else(|| {
                Error::internal("the view feed named fewer walls than it was given")
            })?;
            let (low, high) =
                bounds(&group).ok_or_else(|| Error::internal("a wall group holds no voxel"))?;
            let shown = if group.is_disjoint(&untold) {
                Shown::Live
            } else {
                Shown::Unreported
            };
            let listed = wall_entity(&handle, title, seat, low, high)?;
            out.push(Reading::<V>::marked(listed, shown)?);
        }
    }
    Ok(())
}

/// One wall's `gp.api.v1.ViewEntity`: a `SLAB` from `low` to `high`, both
/// included, standing at `low`.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a span no `uint32` holds.
fn wall_entity(
    handle: &str,
    title: &str,
    seat: u8,
    low: [i32; 3],
    high: [i32; 3],
) -> Result<Json, Error> {
    let span = |low: i32, high: i32| {
        high.checked_sub(low)
            .and_then(|span| span.checked_add(1))
            .and_then(|span| u32::try_from(span).ok())
            .ok_or_else(|| {
                Error::internal(said!(
                    "a wall spans {} to {}, which no size holds",
                    low,
                    high
                ))
            })
    };
    let [x0, y0, z0] = low;
    let [x1, y1, z1] = high;
    let condition = Condition {
        look: Some(Look {
            shape: view::structure_shape(StructureKind::Wall),
            size: [span(x0, x1)?, span(y0, y1)?, span(z0, z1)?],
        }),
        ..Condition::default()
    };
    Ok(entity(
        handle,
        "STRUCTURE",
        (view::structure_subtype(StructureKind::Wall), title),
        Some(seat),
        Voxel {
            x: x0,
            y: y0,
            z: z0,
        },
        condition,
    ))
}

/// The wall voxels of `seat`'s material in `standing`: walls are grouped one
/// seat at a time, so one seat's voxels and another's that touch are never one
/// wall, and a handle never crosses between them.
fn of_seat(standing: &[(u8, [i32; 3])], seat: u8) -> BTreeSet<[i32; 3]> {
    standing
        .iter()
        .filter(|(owner, _)| *owner == seat)
        .map(|(_, at)| *at)
        .collect()
}

/// The seats `standing` holds a voxel of, ascending, each once.
fn seats_of(standing: &[(u8, [i32; 3])]) -> Vec<u8> {
    let mut seats: Vec<u8> = standing.iter().map(|(seat, _)| *seat).collect();
    seats.dedup();
    seats
}

/// One wall target as the view reads it: its key, its lowest corner and its
/// highest corner.
type WallTarget = (WallKey, [i32; 3], [i32; 3]);

/// `seat`'s wall Build targets, in table order: each one's key, its box's
/// lowest corner (z unset, 0) and its highest corner at its top.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a wall target whose beacon names no
/// live row, or a table row short of a column.
fn wall_targets(world: &World, seat: u8) -> Result<Vec<WallTarget>, Error> {
    let targets = world.targets();
    let build = pharmakos_sim::tables::TargetKind::Build.id();
    let mut out = Vec::new();
    for row in 0..targets.row_count() {
        let top = column(targets.wall_tops().get(row), "target", "wall top")?;
        if column(targets.kinds().get(row), "target", "kind")? != build
            || top == pharmakos_sim::tables::NO_WALL
        {
            continue;
        }
        let beacon = column(targets.beacons().get(row), "target", "beacon")?;
        let at_row = world.beacons().row_of(beacon).map_err(|_| {
            Error::internal(said!(
                "wall target row {} belongs to a beacon the table does not hold",
                row
            ))
        })?;
        if column(
            world.beacons().seats().get(at_row.index()),
            "beacon",
            "seat",
        )? != seat
        {
            continue;
        }
        let area = column(targets.areas().get(row), "target", "area")?;
        out.push(wall_target(seat, area, top));
    }
    Ok(out)
}

/// The wall `seat` ordered over `area`, up to `top`.
fn wall_target(seat: u8, area: pharmakos_sim::tables::ColumnBox, top: i16) -> WallTarget {
    let [lx, ly] = area.min_column();
    let [hx, hy] = area.max_column();
    (
        WallKey {
            seat,
            min: [lx, ly],
            max: [hx, hy],
            top,
        },
        [i32::from(lx), i32::from(ly), 0],
        [i32::from(hx), i32::from(hy), i32::from(top)],
    )
}

/// [`wall_targets`], and, where the viewer is told its own things by their last
/// reports, those of its Stakes whose fall it was not told: a wall that stands
/// is always drawn, and one drawn otherwise than before, its order gone, would
/// tell the fall. In the order of their boxes there, so that no order does
/// either.
///
/// # Errors
///
/// As [`wall_targets`].
fn reported_walls<V: Vision>(reading: &Reading<'_, V>, seat: u8) -> Result<Vec<WallTarget>, Error> {
    let mut targets = wall_targets(reading.world, seat)?;
    if let (true, None, Viewer::Seat(viewer)) = (reading.by_report, reading.every, reading.viewer)
        && viewer.raw() == seat
    {
        let fallen = reading.last_told.fallen_walls_of(viewer);
        targets.extend(fallen.map(|(area, top)| wall_target(seat, area, top)));
        // item 62: two targets with one box and one top are one wall.
        targets.sort_unstable_by_key(|(key, ..)| (key.min, key.max, key.top));
    }
    Ok(targets)
}

/// The owner's reading of its own walls (or a no-fog spectator's of any
/// seat's): of `targets`, each one with a voxel of `mine` standing in its box,
/// at its lowest standing voxel, two targets with one key listed once -- the
/// key is the seat, the box and the top, not the beacon, so two of the seat's
/// beacons writing one box are one wall and dropping either target leaves its
/// key as it was -- and every voxel of `mine` no listed box holds, to be
/// grouped. Pure: a function of the targets and the voxels.
fn own_walls(
    targets: Vec<WallTarget>,
    mine: &BTreeSet<[i32; 3]>,
) -> (Vec<WallTarget>, BTreeSet<[i32; 3]>) {
    let mut held: Vec<WallTarget> = Vec::new();
    let mut covered: BTreeSet<[i32; 3]> = BTreeSet::new();
    for (key, low, high) in targets {
        let ([lx, ly, _], [hx, hy, top]) = (low, high);
        let inside: Vec<[i32; 3]> = mine
            .iter()
            .filter(|[x, y, z]| (lx..=hx).contains(x) && (ly..=hy).contains(y) && *z <= top)
            .copied()
            .collect();
        covered.extend(inside.iter().copied());
        let Some(lowest) = inside.iter().map(|[_, _, z]| *z).min() else {
            continue;
        };
        if held.iter().any(|(listed, _, _)| *listed == key) {
            continue;
        }
        held.push((key, [lx, ly, lowest], high));
    }
    let orphans = mine.difference(&covered).copied().collect();
    (held, orphans)
}

/// `voxels` grouped into walls by face contact (two voxels sharing a face are
/// one wall), each group in the order of its least voxel, so the grouping is a
/// pure function of the set.
fn wall_groups(voxels: &BTreeSet<[i32; 3]>) -> Vec<BTreeSet<[i32; 3]>> {
    let mut left: BTreeSet<[i32; 3]> = voxels.clone();
    let mut groups: Vec<BTreeSet<[i32; 3]>> = Vec::new();
    while let Some(start) = left.pop_first() {
        let mut group: BTreeSet<[i32; 3]> = BTreeSet::new();
        let mut frontier: Vec<[i32; 3]> = vec![start];
        while let Some(at) = frontier.pop() {
            for next in face_neighbours(at) {
                if left.remove(&next) {
                    frontier.push(next);
                }
            }
            group.insert(at);
        }
        groups.push(group);
    }
    groups
}

/// The six voxels sharing a face with `at` (fewer only past `i32`'s range,
/// where no voxel of a map lies).
fn face_neighbours([x, y, z]: [i32; 3]) -> impl Iterator<Item = [i32; 3]> {
    [
        x.checked_sub(1).map(|x| [x, y, z]),
        x.checked_add(1).map(|x| [x, y, z]),
        y.checked_sub(1).map(|y| [x, y, z]),
        y.checked_add(1).map(|y| [x, y, z]),
        z.checked_sub(1).map(|z| [x, y, z]),
        z.checked_add(1).map(|z| [x, y, z]),
    ]
    .into_iter()
    .flatten()
}

/// The box around `voxels`: its lowest and highest corner, or `None` for an
/// empty set.
fn bounds(voxels: &BTreeSet<[i32; 3]>) -> Option<([i32; 3], [i32; 3])> {
    let mut iter = voxels.iter();
    let first = *iter.next()?;
    Some(
        iter.fold((first, first), |([ax, ay, az], [bx, by, bz]), [x, y, z]| {
            (
                [ax.min(*x), ay.min(*y), az.min(*z)],
                [bx.max(*x), by.max(*y), bz.max(*z)],
            )
        }),
    )
}

/// The wrecks of [`visible_entities`], in table order: nobody's, with no hit
/// points, shown where the viewer's live vision reaches them. A wreck the
/// viewer only remembers is not listed: `get_view` is live vision only, and
/// the sim's sightings of wrecks are read by no gateway surface yet.
///
/// # Errors
///
/// As [`visible_entities`].
fn visible_wrecks<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    out: &mut Vec<Json>,
) -> Result<(), Error> {
    let Reading { world, viewer, .. } = *reading;
    let wrecks = world.wrecks();
    for row in 0..wrecks.ids().len() {
        if column(wrecks.frees().get(row), "wreck", "free")? {
            continue;
        }
        let at = view::voxel_of(column(wrecks.positions().get(row), "wreck", "position")?);
        let shown = reading.shown(None, at, Height::PLACE, None);
        if shown == Shown::Hidden {
            continue;
        }
        let id = column(wrecks.ids().get(row), "wreck", "id")?;
        let handle = views.wreck_handle(viewer, id)?;
        let listed = entity(
            &handle,
            "WRECK",
            ("", strings::VIEW_WRECK),
            None,
            at,
            Condition::default(),
        );
        out.push(Reading::<V>::marked(listed, shown)?);
    }
    Ok(())
}

/// The shells in flight of [`visible_entities`], in the table's firing order:
/// the firer's seat as the owner, no hit points, drawn **where the shell is
/// now** -- the sim's own answer, [`pharmakos_sim::tables::ShellTable::position_at`]
/// at the world's tick, never its aim point and never a point the gateway
/// works out (S2's plan, `wgw`, amended by decisions-log item 148 (3) (h)).
///
/// The fog filter decides who is sent it, as for every other thing in the
/// world: the firing seat while the gun is in touch (it is that seat's; a shell
/// from a gun out of touch is no news it has had, and has no last report, so
/// it is told that one as anybody else's, M7's `sense2-push`), a seat or spectator the
/// fog hides nothing from always, and any other seat only while its live
/// vision covers the shell's **current** point. So an enemy sees a shell
/// crossing its sight and is never handed its aim (the main session's ruling,
/// open to the owner's veto). The flight is a straight line at a steady
/// pace, so a seat that sees a shell on two ticks can extrapolate its aim and
/// its launch point: that is the cost of drawing it in flight at all, and it
/// is bounded by the seat's own vision. The landing is a world event,
/// `shell_landed`, which the fog filter tells any seat that sees the place.
///
/// # Errors
///
/// As [`visible_entities`], and [`crate::error::Code::Internal`] for a shell
/// whose firer's seat is the sim's no-seat value (a shell is always some
/// seat's, `ViewEntity.owner`), a held row whose landing tick has come, or a
/// held row the sim gives no position for.
fn visible_shells<V: Vision>(
    views: &mut ViewFeed,
    reading: &Reading<'_, V>,
    out: &mut Vec<Json>,
) -> Result<(), Error> {
    let Reading { world, viewer, .. } = *reading;
    let tick = world.tick().raw();
    let shells = world.shells();
    let mut live: Vec<ShellKey> = Vec::new();
    for row in 0..shells.len() {
        let raw_owner = column(shells.seats().get(row), "shell", "seat")?;
        if !SeatId::new(raw_owner).is_some() {
            return Err(Error::internal(said!(
                "shell row {} was fired by the no-seat value, and a shell is always a seat's",
                row
            )));
        }
        let firer = column(shells.firers().get(row), "shell", "firer")?;
        let lands_at = column(shells.lands_at().get(row), "shell", "landing")?;
        let aim = column(shells.aims().get(row), "shell", "aim")?;
        let fired_at = column(shells.fired_at().get(row), "shell", "fire tick")?;
        let key = ShellKey {
            firer,
            fired_at,
            lands_at,
            aim: aim.map(pharmakos_sim::math::fixed::Fx::raw),
        };
        if tick >= lands_at {
            // The sim lands every shell on its landing tick, and a snapshot
            // holds none at or past it, so a held row here is the two
            // disagreeing; drawn, it would sit on its aim point.
            // The words name no row and no landing tick: the check runs
            // before the fog filter, so they may be about a shell this
            // viewer is never shown.
            return Err(Error::internal(said!(
                "a shell is held at tick {} past its landing tick",
                tick
            )));
        }
        live.push(key);
        let now = shells.position_at(row, tick).ok_or_else(|| {
            Error::internal(said!(
                "a shell is held and in flight, and the sim gives it no position at tick {}",
                tick
            ))
        })?;
        let at = view::voxel_of(now);
        let out_of_touch = reading
            .last_told
            .asset_out(world, pharmakos_sim::knowledge::AssetId::new(firer));
        let shown = reading.shown(
            Some(raw_owner),
            at,
            Height::PLACE,
            out_of_touch.then_some(tick),
        );
        if matches!(shown, Shown::Hidden | Shown::LastReport(_)) {
            continue;
        }
        let handle = views.shell_handle(viewer, key)?;
        let listed = entity(
            &handle,
            "SHELL",
            ("", strings::VIEW_SHELL),
            Some(raw_owner),
            at,
            Condition::default(),
        );
        out.push(Reading::<V>::marked(listed, shown)?);
    }
    views.forget_landed_shells(viewer, &live);
    Ok(())
}

/// One column's entry for a row the table holds, or the typed refusal that
/// says which column of which table came up short.
///
/// # Errors
///
/// [`crate::error::Code::Internal`]: the tables give every row every column,
/// so a missing one is the sim and the gateway disagreeing.
fn column<T: Copy>(value: Option<&T>, table: &str, name: &str) -> Result<T, Error> {
    value.copied().ok_or_else(|| {
        Error::internal(said!(
            "a {} row has no {} column",
            pharmakos_proto::json::grammar::quoted(table),
            pharmakos_proto::json::grammar::quoted(name)
        ))
    })
}

/// One row's audience: a thing of `owner`'s, `top` high, standing at `at`.
///
/// `None` is a thing nobody owns, and it stays `None` all the way into the
/// filter. A missing seat defaulted to zero would be filtered as seat 0's own
/// asset -- visible to that seat wherever it stood -- which is the one kind of
/// mistake a fog filter must not make quietly.
fn world_at(owner: Option<u8>, at: Voxel, top: Height) -> Audience {
    Audience::World {
        owner: owner.map(SeatId::new),
        at,
        top,
    }
}

/// One `gp.api.v1.ViewEntity`.
///
/// `owner` is empty for a thing nobody owns, which is what the field's own
/// comment in `gateway.proto` promises: a ruin, and from `fire` a wreck. An
/// unset optional field is left out, as proto3 JSON writes one, so a reader
/// can tell "no hit points shown" from a zero.
fn entity(
    id: &str,
    kind: &str,
    (subtype, title): (&str, &str),
    owner: Option<u8>,
    at: Voxel,
    condition: Condition,
) -> Json {
    let mut entries = vec![
        (String::from("id"), Json::String(id.to_owned())),
        (
            String::from("kind"),
            Json::String(pharmakos_proto::scope::wire_name(KIND_ENUM, kind)),
        ),
        (String::from("subtype"), Json::String(subtype.to_owned())),
        (
            String::from("owner"),
            Json::String(match owner {
                Some(seat) => view::owner_text(SeatId::new(seat)),
                None => String::new(),
            }),
        ),
        (String::from("at"), voxel(at)),
    ];
    if let Some((hp, max_hp)) = condition.hp {
        entries.push((String::from("hp"), Json::Number(hp.to_string())));
        entries.push((String::from("max_hp"), Json::Number(max_hp.to_string())));
    }
    if let Some(heading) = condition.heading {
        entries.push((String::from("heading"), Json::Number(heading.to_string())));
    }
    if let Some(reach) = condition.arc_reach {
        entries.push((
            String::from("arc_reach_voxels"),
            Json::Number(reach.to_string()),
        ));
    }
    if let Some((reach, blast)) = condition.reach {
        entries.push((
            String::from("reach_voxels"),
            Json::Number(reach.to_string()),
        ));
        if let Some(blast) = blast {
            entries.push((
                String::from("blast_voxels"),
                Json::Number(blast.to_string()),
            ));
        }
    }
    if let Some(reach) = condition.pulse_reach {
        entries.push((
            String::from("pulse_reach_voxels"),
            Json::Number(reach.to_string()),
        ));
    }
    if condition.building {
        entries.push((String::from("building"), Json::Bool(true)));
    }
    if let Some(look) = condition.look {
        entries.push((String::from("look"), look.json()));
    }
    entries.push((String::from("title"), Json::String(title.to_owned())));
    if let Some(holdfast) = condition.holdfast {
        entries.push((
            String::from("grade"),
            Json::String(pharmakos_proto::scope::wire_name(
                GRADE_ENUM,
                grade_proto_name(holdfast.in_force),
            )),
        ));
        if let Some(pressed) = holdfast.pressed {
            entries.push((
                String::from("pressed"),
                Json::String(pharmakos_proto::scope::wire_name(
                    GRADE_ENUM,
                    grade_proto_name(pressed),
                )),
            ));
        }
        if let Some(entered) = holdfast.entered {
            entries.push((String::from("entered"), Json::Bool(entered)));
        }
    }
    Json::Object(entries)
}

/// One `gp.v1.Voxel`.
fn voxel(at: Voxel) -> Json {
    Json::Object(vec![
        (String::from("x"), Json::Number(at.x.to_string())),
        (String::from("y"), Json::Number(at.y.to_string())),
        (String::from("z"), Json::Number(at.z.to_string())),
    ])
}

/// One `gp.api.v1.GetViewResponse`.
///
/// Each chunk is [`crate::viewfeed::chunk_json`], the shape the page's cut
/// measured it in ([`crate::viewfeed::listed_bytes`]). `remembered` and `heard` are
/// left out where the page holds none, as proto3 JSON writes an empty list. `seen` is the
/// completing page's.
fn render(
    at_ms: i32,
    chunks: &[(Voxel, Vec<u8>)],
    listed: Listed<'_>,
    next: ViewCursor,
    complete: bool,
    seen: Option<&SeenCells>,
) -> Json {
    let chunks: Vec<Json> = chunks
        .iter()
        .map(|(origin, bytes)| crate::viewfeed::chunk_json(*origin, bytes))
        .collect();
    let mut fields = vec![
        (String::from("at_ms"), Json::Number(at_ms.to_string())),
        (String::from("chunks"), Json::Array(chunks)),
        (
            String::from("entities"),
            Json::Array(listed.entities.to_vec()),
        ),
        (String::from("next_cursor"), Json::String(next.render())),
        (String::from("complete"), Json::Bool(complete)),
    ];
    for (name, rows) in [("remembered", listed.remembered), ("heard", listed.heard)] {
        if !rows.is_empty() {
            fields.push((String::from(name), Json::Array(rows.to_vec())));
        }
    }
    if let Some(seen) = seen {
        let cells = pharmakos_proto::json::base64::encode(&seen.cells);
        fields.push((
            String::from("seen_cells"),
            Json::Object(vec![
                (String::from("width"), Json::Number(seen.width.to_string())),
                (String::from("cells"), Json::String(cells)),
            ]),
        ));
    }
    Json::Object(fields)
}

#[cfg(test)]
mod tests {
    use super::{Titles, private_to};
    use crate::fog::Viewer;
    use crate::view::{self, Shape};
    use pharmakos_sim::tables::{SeatId, StructureKind, UnitKind};

    /// S3's `probw`, items 3 and 4, as table tests over the sim's own kinds:
    /// every structure kind has a shape, a title and a wire spelling the schema
    /// declares, the autocannon's look differs from the mortar's, a wall is a
    /// slab, and every unit kind has a title of its own.
    #[test]
    fn every_kind_has_a_look_and_a_name() {
        let titles = Titles::new();
        let mut named: Vec<&str> = Vec::new();
        for kind in StructureKind::ALL {
            let title = titles.structure(kind).expect("plan-core names every kind");
            assert!(!title.is_empty(), "{kind:?}");
            named.push(title);
            let shape = view::structure_shape(kind);
            let wire = pharmakos_proto::scope::wire_name(view::SHAPE_ENUM, shape.proto_name());
            assert_eq!(
                pharmakos_proto::scope::from_wire_name(view::SHAPE_ENUM, &wire).as_deref(),
                Some(shape.proto_name()),
                "{kind:?}: the schema declares its shape"
            );
        }
        named.sort_unstable();
        named.dedup();
        assert_eq!(named.len(), StructureKind::ALL.len(), "one name a kind");
        assert_ne!(
            view::structure_shape(StructureKind::Autocannon),
            view::structure_shape(StructureKind::Mortar)
        );
        assert_eq!(view::structure_shape(StructureKind::Wall), Shape::Slab);
        assert_eq!(
            titles.structure(StructureKind::Wall).expect("a wall"),
            "Wall"
        );

        let mut units: Vec<&str> = UnitKind::ALL
            .iter()
            .map(|kind| crate::strings::unit_title(*kind))
            .collect();
        assert!(units.iter().all(|title| !title.is_empty()));
        units.sort_unstable();
        units.dedup();
        assert_eq!(units.len(), UnitKind::ALL.len(), "one name a unit kind");
        assert_eq!(
            crate::strings::going_up("Mortar"),
            "Mortar, going up",
            "the gateway's going-up words"
        );
    }

    /// S3's `probw`, its last pass (item 6): two of the owner's beacons whose
    /// wall targets give one box and one top are one wall, under a key that
    /// does not name a beacon, so dropping either target leaves the wall and
    /// its key exactly as they were; and the owner's own voxels no box holds
    /// are left to be grouped.
    #[test]
    fn two_beacons_writing_one_box_are_one_wall_with_a_stable_key() {
        use super::own_walls;
        use crate::viewfeed::WallKey;
        use std::collections::BTreeSet;
        let key = WallKey {
            seat: 0,
            min: [357, 32],
            max: [360, 32],
            top: 37,
        };
        let target = (key, [357, 32, 0], [360, 32, 37]);
        let mine: BTreeSet<[i32; 3]> = [[357, 32, 36], [358, 32, 36], [358, 32, 37], [400, 9, 30]]
            .into_iter()
            .collect();
        let (both, orphans) = own_walls(vec![target, target], &mine);
        assert_eq!(both, vec![(key, [357, 32, 36], [360, 32, 37])], "one wall");
        assert_eq!(
            orphans,
            [[400, 9, 30]].into_iter().collect(),
            "the rest is grouped"
        );
        let (either, _) = own_walls(vec![target], &mine);
        assert_eq!(
            either, both,
            "either beacon's target dropped: the same wall and key"
        );
        let (none, all) = own_walls(Vec::new(), &mine);
        assert!(none.is_empty());
        assert_eq!(all, mine, "with no target, every voxel is grouped");
    }

    /// S3's `probw`, its last pass (item 3): a viewer's own wall voxels and
    /// another seat's that touch them are two walls, one per seat's material.
    #[test]
    fn touching_walls_of_two_seats_are_two_walls() {
        use super::{of_seat, seats_of, wall_groups};
        let standing = [
            (0, [10, 0, 0]),
            (0, [11, 0, 0]),
            (1, [12, 0, 0]),
            (1, [13, 0, 0]),
        ];
        let groups: Vec<(u8, usize)> = seats_of(&standing)
            .into_iter()
            .flat_map(|seat| {
                wall_groups(&of_seat(&standing, seat))
                    .into_iter()
                    .map(move |group| (seat, group.len()))
            })
            .collect();
        assert_eq!(groups, [(0, 2), (1, 2)]);
    }

    /// Who is told an asset's private facts: its own seat, and a no-fog
    /// spectator; never another seat, a plain spectator or the lobby, and
    /// nobody for a thing nobody owns but the no-fog spectator.
    #[test]
    fn private_facts_go_to_the_owner_and_the_no_fog_spectator_only() {
        let zero = Viewer::Seat(SeatId::new(0));
        assert!(private_to(zero, Some(0)));
        assert!(!private_to(zero, Some(1)));
        assert!(!private_to(zero, None));
        assert!(private_to(Viewer::Spectator { nofog: true }, Some(1)));
        assert!(private_to(Viewer::Spectator { nofog: true }, None));
        assert!(!private_to(Viewer::Spectator { nofog: false }, Some(0)));
        assert!(!private_to(Viewer::Admin, Some(0)));
    }

    /// What was heard is paged with the entities, however much there is: every page is
    /// under the cap and each row comes once, after the entities.
    #[test]
    fn what_was_heard_is_paged_under_the_cap() {
        use super::{EntityList, VIEW_PAGE_BYTES, entities_that_fit};
        use crate::viewfeed::listed_bytes;
        use pharmakos_proto::json::Json;
        let row = |n: usize| Json::String(format!("{n:0>200}"));
        let heard: Vec<Json> = (0..6_000).map(row).collect();
        let list = EntityList::new(vec![Json::Null], Vec::new(), heard.clone());
        let (mut at, mut pages, mut sent) = (0, 0, Vec::new());
        while at < list.items().len() {
            let taken = entities_that_fit(list.items().split_at(at).1, 0, true);
            assert!(taken > 0, "a page is never empty while rows wait");
            let page = list.split(at, at + taken).expect("a run of the list");
            assert_eq!(page.entities.len(), usize::from(at == 0));
            let bytes: usize = page.heard.iter().map(listed_bytes).sum();
            assert!(bytes <= VIEW_PAGE_BYTES);
            sent.extend_from_slice(page.heard);
            at += taken;
            pages += 1;
        }
        assert!(pages > 1, "more than a page holds");
        assert_eq!(sent, heard);
    }
}
