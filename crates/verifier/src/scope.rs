// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The seat's view of its own frozen planning snapshot.
//!
//! The gateway builds one of these per verification and hands it in with the
//! snapshot bytes. It is deliberately **small and flat**: everything the QUICK
//! stages need to resolve a reference and to judge placement, and nothing else.
//! It is not a second world model, it cannot be stepped, and it holds no other
//! seat's secrets — fog is the gateway's filter and this is what survives it
//! (AGENTS.md section 7).
//!
//! # Why this type exists at all
//!
//! `report_hash` is a pure function of five inputs, and the second of them is
//! "the snapshot". The verifier reads the seat's *view* of that snapshot rather
//! than the snapshot itself, so the view has to be hashed too or two different
//! views of the same bytes would produce the same hash for two different
//! reports. [`Scope::encode`] is that view's canonical encoding, and
//! `crate::report_hash` appends it directly after the snapshot bytes for exactly
//! this reason.
//!
//! # Voxels, not positions
//!
//! A beacon's place is a [`Voxel`] — whole numbers — and not the sim's Q16.16
//! [`Position`](pharmakos_sim::knowledge::Position). A playbook names voxels
//! (spec section 15, "Maths"), the checks here compare a playbook's voxel with a
//! beacon's, and the conversion from the sim's fixed point belongs at the
//! gateway's edge where the view is built. The economy comes straight across as
//! [`SeatEconomy`], which is already the seat's own view of its own money and
//! power.
//!
//! # Features and the commander (S1's targeting)
//!
//! From S1 the view also carries the map's vents and seams as the seat sees
//! them, and the commander's position (docs/design/targeting.md, "Surfaces":
//! "`Scope` gains the features (id, kind, grade, a live bit) and the
//! commander's position"). The verifier **checks** against them — that a name
//! exists, that a description has something to match, that a fixed site is not
//! beside a vent the seat already covers — and **never ranks** them: "nearest"
//! is the sim's and the gateway's, where the pathing graph is. A
//! [`KnownFeature`] therefore carries no travel and no cost. It does carry two
//! things beyond targeting.md's list, both of them facts the gateway already
//! computes for `get_map_summary.features` with the sim's own rules rather than
//! anything the verifier works out for itself: the anchor column (the name's
//! `<x>_<y>`, held as numbers so nothing here parses a name for geometry) and
//! which of the seat's own beacons covers it, which two of the three lints read
//! (S1's plan, task `tgtv`; the gateway fills both in task `tgtw`).
//!
//! A view with no features is legal and is what every gateway builds until
//! `tgtw`: it encodes as an empty list, a named feature then resolves to
//! nothing (`E0412`), and the lints that read the map have nothing to say.
//!
//! # Sightings and their ages (S2's Attack freshness)
//!
//! From S2 the view also carries the seat's own **sightings**: each enemy
//! beacon and each enemy commander the seat has seen, with the game
//! milliseconds since it last saw it (0 while it is in live vision). Spec
//! section 6: "Freshness is a qualification test at plan time only; the
//! target is pinned at the seal", and spec section 10 takes an Attack
//! target's freshness from the seat's one reach window,
//! `verifier.reach_memory_ms`. So one seat's commander as an Attack target
//! must rest on a sighting inside that window (`E0418`); an Attack target
//! named by id must rest on a sighting, warned past the window (`W0720`; M7's
//! `reach1`, decisions-log item 355 (1): a Stake stands still); the enemy
//! commander with no seat named, which the sim chooses at launch, is only
//! warned of without one (`W0708`), and the nearest known enemy beacon
//! without one (`W0709`) or with only looks past the window (`W0720`); at a
//! Stake that does not report to the seat, whose raid the sim chooses from
//! other looks than these, `W0721` stands in for those two and beside `W0708`
//! (M7's `sense2a`). An
//! enemy beacon's handle anywhere but an Attack target is `E0421` (S3's
//! `vfy6`, which retired `W0703`, the warning such a handle
//! resting on an old sighting had).
//! The verifier **reads ages and nothing else**: it never ranks the
//! sightings, never guesses where an asset went, and never models what an
//! enemy does (AGENTS.md section 3 rule 2).
//!
//! This is the layout; the gateway's `verifier_scope` fills it in S2's `wgw`
//! lane (the S1 pattern of `tgtw` filling what `tgtv` laid out). A view with
//! no sightings is legal and is what every gateway builds until then: an
//! Attack target then rests on nothing, and is refused as having no sighting,
//! which is the truth about that view.
//!
//! From M7's `sense2a` a look has a second age beside its own: how long ago
//! the seat was **told** of it, where that is later than it was taken
//! ([`Scope::set_told_age`]; `docs/design/sensing.md`, section 7). It is a
//! setter of its own, so [`Sighting`]'s fields and every literal stay as they
//! were. Every check compares the look's own age; the told one is only said.
//!
//! From M8's `rumour0` the view says too which things the seat holds only
//! **unconfirmed** looks of ([`Scope::set_unconfirmed`]; `sensing.md`, section
//! 3.3), by a setter of its own for the same reason. The view never says why:
//! whether the Stake that told it stands below Vouched or is in doubt, or it came by
//! radio, is no fact of the look. One check reads it, the warning on an Attack target that
//! rests on such a look alone (`W0724`), and it bars nothing.
//!
//! # Names of Stakes that are gone (M7's `sense2a`)
//!
//! A `b_NN` the seat placed stays a name it may write after its Stake is gone,
//! so the view lists it among the seat's own beacons, at a standing Stake's
//! place. [`Scope::set_gone`] marks it, for the one check that must tell it
//! from a Stake that stands: which Stake speaks for the seat (`W0721`). In a
//! Lull, when a playbook is judged, a seat knows all its own (decisions-log
//! item 351 (4)), so the mark tells it nothing new.
//!
//! # The height a feature stands at (M7's `sense2b`)
//!
//! A vent or a seam is named by its column, and a gun raised `on` one stands
//! on that column's ground. [`Scope::set_feature_height`] says how high the
//! seat believes that is, which may not be how the world has it: ground dug or
//! raised where the seat saw nothing is no fact of its view. A setter of its
//! own, so [`KnownFeature`]'s fields and every literal stay as they were.
//!
//! # Licences, grown spheres and standing Spires (S3's `vfy5`)
//!
//! From S3 the view carries three more facts, each through a setter of its
//! own, so that [`KnownBeacon`]'s fields and every literal that builds one
//! stay as they were (S3's plan, E3):
//!
//! * **The licences the seat holds** ([`Scope::grant_licence`]), as the frozen
//!   snapshot holds them (spec section 8; decisions-log item 153 (3)). A
//!   `queue_structure` row for a licensed blueprint the seat does not hold is
//!   `E0507`.
//! * **A beacon's grown sphere radius** ([`Scope::set_sphere_radius`]): the
//!   radius the gateway serves as `BeaconSummary.sphere_radius_voxels`, which
//!   the sim derives from the base row and a finished Resonance Spire (S3's
//!   plan, E3 and decision 6). A beacon with no entry has the rules table's
//!   base radius, `beacon.sphere_radius_voxels`: no Spire has grown it. The
//!   verifier reads the grown radius for the readers decision 6 grows — the
//!   sphere a new site must lie in (`E0403`) and the sphere a Build target's
//!   anchor and a wall's box must lie in (`E0416`) — and never works it out
//!   from the rules row's bonus itself.
//! * **The beacons a Spire stands at** ([`Scope::set_spire`]), as the sim's
//!   own rule for one Spire per beacon decides it, which the gateway reads off
//!   the frozen world: a route queuing a second one there is `E0513`.
//!
//! Each setter refuses, with a [`ScopeError`], a fact about a beacon the view
//! does not hold as one of the seat's own: no reader reads another seat's
//! sphere or Spire, and a fact nothing reads would still move `report_hash`.
//! A radius past the sim's `i16` load bound is refused when it is set, and
//! [`crate::Input::new`], which sees the rules table too, refuses through
//! [`Scope::check`] a radius at or below the base row (an unset radius is the
//! only way the view says "base", so one view has one encoding) and a fact
//! left behind for a beacon [`Scope::push_beacon`] has since replaced with
//! another seat's. Each is a `report_hash` input, and an empty one encodes as
//! an empty list.
//!
//! # Sighted enemy beacons (the register's S3-04)
//!
//! A seat's sighted enemy beacons join the view as [`KnownBeacon`]s with
//! [`Ownership::EnemyKnown`], each beside its [`Sighting`]: the field has been
//! here since S1 (the beacon) and S2 (the sighting), every check that names
//! an enemy beacon by its handle already reads it, and `report_hash` already
//! covers both. What S3-04 owes is the gateway filling it (S3's `gwr`); until
//! then a handle the view does not hold is `E0401`.

use core::num::NonZeroU32;

use pharmakos_proto::gp::v1::Licence;
use pharmakos_proto::gp::v1::Voxel;
use pharmakos_proto::gp::v1::beacon_filter::MandateKind;
use pharmakos_proto::gp::v1::by_richness::Richness;
use pharmakos_sim::encoding::Enc;
use pharmakos_sim::holdfast::Grade;
use pharmakos_sim::knowledge::SeatEconomy;
use pharmakos_sim::rote::Machine;
use pharmakos_sim::tables::{QuarterTurns, SeatId, StructureKind};

use crate::hash::{HashError, length};

/// Whose a beacon is, from this seat's point of view.
///
/// Two values, and no third. `gp.v1.BeaconFilter.Side` would fit the shape and
/// is deliberately **not** used here: its zero value is documented to read as
/// `OWN`, and `proto/gp/v1/playbook.proto`'s header scopes that exception to
/// `BeaconFilter` by name because "both of its enums are filter terms rather
/// than settings". A [`Scope`] is the gateway's *view*, not a filter, so the
/// filter enum's reading has no business leaking into it — a gateway that
/// forgot to set the field would otherwise have every enemy beacon counted as
/// the seat's own, silently, which is exactly the default the schema's "an
/// unset enum is a verifier error" rule exists to prevent.
///
/// The encoding in [`Scope::encode`] deliberately writes the same numbers
/// `BeaconFilter.Side` uses — `OWN = 1`, `ENEMY_KNOWN = 2` — so the view's
/// canonical bytes, and therefore every `report_hash`, are unchanged by holding
/// the distinction in a type of our own.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Ownership {
    /// The seat's own beacon. It can be interfaced with and it anchors a
    /// placement sphere.
    Own = 1,
    /// An enemy beacon the seat has seen. Seen is not readable: the seat may
    /// name it in a filter, and may change nothing there but by a `tamper`
    /// row (M6).
    EnemyKnown = 2,
}

impl Ownership {
    /// The number [`Scope::encode`] writes, which is the one
    /// `gp.v1.BeaconFilter.Side` uses for the same word.
    #[must_use]
    pub const fn as_i32(self) -> i32 {
        match self {
            Ownership::Own => 1,
            Ownership::EnemyKnown => 2,
        }
    }
}

/// One beacon the seat knows about, as the seat knows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KnownBeacon {
    /// The beacon's string id. A playbook's `beacon_id` is matched against this
    /// **exactly**: bindings are per match, and a near miss is a diagnostic
    /// rather than a guess.
    pub beacon_id: String,
    /// Which seat owns it.
    pub owner: SeatId,
    /// Which side it is on from this seat's point of view. There is no third
    /// reading: see [`Ownership`] for why this is not the schema's filter enum.
    pub side: Ownership,
    /// The writ it is on. `MANDATE_KIND_UNSPECIFIED` where the seat cannot see
    /// one, which is the ordinary case for an enemy beacon.
    pub mandate: MandateKind,
    /// The author labels it carries (`place_beacon.tags`). Own beacons only: an
    /// enemy beacon carries none of this seat's tags.
    pub tags: Vec<String>,
    /// Where it stands.
    pub at: Voxel,
    /// Whether it is the seat's pre-placed core. The core cannot be recycled
    /// (spec section 5), so the verifier has to be able to tell.
    pub is_core: bool,
}

/// Which kind of map feature a [`KnownFeature`] is.
///
/// The numbers are `gp.api.v1.MapFeature.Kind`'s for the same two words, so
/// the gateway's view and its `get_map_summary` answer spell one fact one way.
/// There is no unspecified value: a feature is always one or the other.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum FeatureKind {
    /// A heat vent: what a Generator stands on.
    Vent = 1,
    /// A scrap seam: what a Mine beacon digs.
    Seam = 2,
}

impl FeatureKind {
    /// The number [`Scope::encode`] writes, `gp.api.v1.MapFeature.Kind`'s.
    #[must_use]
    pub const fn as_i32(self) -> i32 {
        match self {
            FeatureKind::Vent => 1,
            FeatureKind::Seam => 2,
        }
    }
}

/// One vent or seam, as the seat's view holds it (docs/design/targeting.md,
/// "Names" and "Surfaces").
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KnownFeature {
    /// Its name, as a playbook writes it: `vent_<x>_<y>` or `seam_<x>_<y>`. A
    /// playbook's `feature_id` is matched against this **exactly**.
    pub feature_id: String,
    /// Vent or seam.
    pub kind: FeatureKind,
    /// Its grade, the map generator's richness.
    pub grade: Richness,
    /// The generation anchor column's x, the name's `<x>`.
    pub x: i32,
    /// The generation anchor column's y, the name's `<y>`.
    pub y: i32,
    /// False once it is lost: no exposed vent material left in a vent's
    /// footprint, no ore left in a seam's.
    pub live: bool,
    /// The seat's own living beacon whose sphere covers it, the lowest id when
    /// several do, as the sim decides coverage; `None` when it is UNCOVERED.
    /// Own beacons only: another seat's coverage is never in a seat's view.
    pub covered_by: Option<String>,
}

/// What a [`Sighting`] is of.
///
/// Ordered as declared, beacons first, then by the beacon's handle or the
/// seat's id, which is the order [`Scope::encode`] writes them in.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Sighted {
    /// An enemy beacon, by the handle the seat's view spells it (`e_NN`), the
    /// same string as its [`KnownBeacon::beacon_id`].
    Beacon(String),
    /// Another seat's commander.
    Commander(SeatId),
}

impl Sighted {
    /// The tag [`Scope::encode`] writes before the sighting's key.
    const fn tag(&self) -> u8 {
        match self {
            Sighted::Beacon(_) => 1,
            Sighted::Commander(_) => 2,
        }
    }

    /// What it is, for [`ScopeError`]'s words.
    fn said(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Sighted::Beacon(id) => write!(formatter, "beacon `{id}`"),
            Sighted::Commander(seat) => write!(formatter, "seat {}'s commander", seat.raw()),
        }
    }
}

/// One thing the seat has seen of another seat, and how long ago.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Sighting {
    /// What was seen.
    pub what: Sighted,
    /// Where the seat last saw it.
    pub at: Voxel,
    /// Game milliseconds since the seat last saw it, on match game time
    /// across Pushes; 0 while it is in live vision now. Unsigned, because an
    /// age below zero is not one: the gateway converts the sim's figure at its
    /// edge, with a typed error, rather than handing the verifier a value that
    /// could not be.
    pub age_ms: u32,
}

/// An enemy gun the seat has seen (M6's `tamp2`; `docs/design/study.md`,
/// section 4): what stood there, and where, from the seat's own live vision
/// or its own memory. It never says what rote the gun runs, which is its own
/// seat's sealed secret (AGENTS.md section 7).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KnownGun {
    /// The seat that owned it when it was seen.
    pub owner: SeatId,
    /// What it is: one of the machines a rote may name, each a gun.
    pub machine: Machine,
    /// Where it stands, or stood when it was last seen.
    pub at: Voxel,
    /// The way a Sentry in live vision faces. `None` for a Sentry remembered,
    /// whose facing no seat's memory holds, and for a gun with no arc.
    pub facing: Option<QuarterTurns>,
    /// Game milliseconds since the seat last saw it; 0 while it is in live
    /// vision now.
    pub age_ms: u32,
}

/// Why a fact could not join a [`Scope`] (S3's `vfy5`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ScopeError {
    /// `LICENCE_UNSPECIFIED` is the enum's sentinel, not a licence a seat can
    /// hold.
    UnspecifiedLicence,
    /// The view holds no beacon with this id: a per-beacon fact is added after
    /// the beacon it is about.
    UnknownBeacon(String),
    /// The view holds this beacon as another seat's: its sphere and its
    /// structures are no part of this seat's view.
    NotOwnBeacon(String),
    /// The view holds this beacon as the seat's own, and the fact is one the
    /// view holds only of an enemy's (M6's `tamp2`): an own Stake's grade is
    /// its [`StakeHoldfast`]'s.
    NotEnemyBeacon(String),
    /// A gun of the seat's own given as one of an enemy's it has seen (M6's
    /// `tamp2`).
    OwnGun,
    /// A facing on a gun with no arc, or on one that is only remembered: the
    /// one faces no way and the other is not known (M6's `tamp2`).
    FacingUnknown,
    /// A sphere radius past the sim's `i16` load bound, which no rules table
    /// the sim loads can grow a sphere to.
    RadiusPastBound {
        /// The beacon.
        beacon: String,
        /// The radius, in voxels.
        radius: u32,
    },
    /// The view holds no feature with this id: a feature's height is set after
    /// the feature it is about (M7's `sense2b`).
    UnknownFeature(String),
    /// The view holds no sighting of this: a told age (M7's `sense2a`) and an
    /// unconfirmed word (M8's `rumour0`) are set after the look they are about.
    NotSighted(Sighted),
    /// A look the seat was told of before it was taken, which nothing can be
    /// (M7's `sense2a`; `docs/design/sensing.md`, section 7): the age it was
    /// told at runs from no sooner than the age it was seen at.
    ToldBeforeSeen {
        /// What was seen.
        what: Sighted,
        /// How long ago it was seen, in game milliseconds.
        seen_age_ms: u32,
        /// How long ago the seat was said to have been told, in game
        /// milliseconds.
        told_age_ms: u32,
    },
    /// A cable whose two ends are one Stake, which the sim never names.
    CableToItself(String),
    /// A Stake named as its own guarantor, which the sim never names: a
    /// guarantor covers the Stakes in its holding other than itself (M4's
    /// `sur2`; `holdfast.md`, section 7).
    GuarantorOfItself(String),
    /// A Stake whose facts say it is a ward with no guarantor named for it,
    /// or one with guarantors whose facts say it is no ward: the sim works
    /// both out from one pass, so they never disagree.
    WardDisagrees(String),
    /// A sphere radius at or below the rules table's base radius: only a
    /// Spire grows a sphere, and the base is said by setting nothing.
    RadiusNotGrown {
        /// The beacon.
        beacon: String,
        /// The radius, in voxels.
        radius: u32,
        /// The base row, `beacon.sphere_radius_voxels`.
        base: i32,
    },
}

/// A scope refusal names a beacon of the seat's view, which the host built
/// from the world (`b_NN`, `e_NN`), and numbers (S3's `vfyq2`, fix pass 3,
/// item M2 (d)); nothing in it is read from a playbook.
impl pharmakos_proto::json::grammar::EngineWords for ScopeError {}
impl pharmakos_proto::json::grammar::door::EngineSeal for ScopeError {}

impl core::fmt::Display for ScopeError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ScopeError::UnspecifiedLicence => {
                write!(
                    formatter,
                    "LICENCE_UNSPECIFIED is not a licence a seat can hold"
                )
            }
            ScopeError::UnknownBeacon(id) => write!(
                formatter,
                "the view holds no beacon `{id}`, so it can carry no fact about one"
            ),
            ScopeError::UnknownFeature(id) => write!(
                formatter,
                "the view holds no feature `{id}`, so it can carry no height for one"
            ),
            ScopeError::NotOwnBeacon(id) => write!(
                formatter,
                "`{id}` is another seat's beacon in this view, and the view carries its sphere \
                 and its structures for the seat's own beacons only"
            ),
            ScopeError::NotEnemyBeacon(id) => write!(
                formatter,
                "`{id}` is the seat's own beacon in this view, and this fact is one the view \
                 holds of an enemy's only"
            ),
            ScopeError::OwnGun => write!(
                formatter,
                "a gun of the seat's own given as an enemy's it has seen"
            ),
            ScopeError::FacingUnknown => write!(
                formatter,
                "a facing on a gun that has none, or that is only remembered"
            ),
            ScopeError::RadiusPastBound { beacon, radius } => write!(
                formatter,
                "`{beacon}`'s sphere radius of {radius} voxels is past the {} the sim loads",
                i16::MAX
            ),
            ScopeError::NotSighted(what) => {
                write!(formatter, "the view holds no sighting of ")?;
                what.said(formatter)?;
                write!(formatter, ", so it can carry no time it was told of one")
            }
            ScopeError::ToldBeforeSeen {
                what,
                seen_age_ms,
                told_age_ms,
            } => {
                write!(formatter, "the look at ")?;
                what.said(formatter)?;
                write!(
                    formatter,
                    " was taken {seen_age_ms} ms ago and told {told_age_ms} ms ago, before it \
                     was taken"
                )
            }
            ScopeError::CableToItself(id) => write!(
                formatter,
                "a cable from `{id}` to itself, which the sim never names"
            ),
            ScopeError::GuarantorOfItself(id) => write!(
                formatter,
                "`{id}` named as its own guarantor, which the sim never names"
            ),
            ScopeError::WardDisagrees(id) => write!(
                formatter,
                "`{id}`'s facts and its guarantors disagree on whether it is a ward, which the \
                 sim works out once for both"
            ),
            ScopeError::RadiusNotGrown {
                beacon,
                radius,
                base,
            } => write!(
                formatter,
                "`{beacon}`'s sphere radius of {radius} voxels is not above the base row's \
                 {base}: a base sphere is said by setting no radius"
            ),
        }
    }
}

impl std::error::Error for ScopeError {}

/// What the frozen snapshot holds of one of the seat's own Stakes' holdfast
/// (S4's slices 2 and 3; `docs/design/holdfast.md`, sections 5, 6, 8 and 13):
/// whether its pressed record holds a hand vouch and the commission, whether
/// the Ledger has entered it, so a vouch may be pressed there, and whether
/// the seat's network joined it at the frozen tick. A Stake the view sets
/// nothing for is none of these: the state every Stake is driven in under
/// Cold start.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StakeHoldfast {
    /// Its pressed record holds a hand vouch, so Vouched is in force there.
    pub vouched: bool,
    /// The Ledger has entered it ([`pharmakos_sim::holdfast::may_vouch`]).
    pub entered: bool,
    /// Where it stands on the seat's roll (S4's slice 3).
    pub roll: Roll,
    /// A guarantor's holding covered it at the frozen tick, so it is a ward
    /// with Vouched in force though no hand has vouched it (M4, surety;
    /// `holdfast.md`, section 7; [`pharmakos_sim::holdfast::Wards`]).
    pub warded: bool,
    /// Whether it is in doubt at the frozen tick (M6).
    pub doubt: Doubt,
}

/// Whether one of the seat's own Stakes is in doubt at the frozen tick (M6;
/// `docs/design/study.md`, section 3.4).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Doubt {
    /// Nothing marked it, or a scan has cleared it since.
    #[default]
    Clear,
    /// Something marked it, and no scan has cleared it since.
    InDoubt,
}

/// Where one of the seat's own Stakes stands on its roll at the frozen tick
/// (S4's slice 3; `docs/design/holdfast.md`, section 8, the speaking rules).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Roll {
    /// Not on the roll: its record holds no commission.
    #[default]
    Off,
    /// On the roll and set apart: the network joins it to no other Stake on
    /// the roll ([`pharmakos_sim::cable::Network`]), so it works as Vouched.
    SetApart,
    /// On the roll and joined, so Commissioned is in force there.
    Joined,
}

impl StakeHoldfast {
    /// The grade in force the facts give, by the sim's own function
    /// ([`pharmakos_sim::holdfast::grade_in_force`]).
    #[must_use]
    pub const fn grade(self) -> pharmakos_sim::holdfast::Grade {
        pharmakos_sim::holdfast::grade_in_force(self.record(), self.joined(), self.warded)
    }

    /// Whether the network joined it to another Stake on the roll.
    #[must_use]
    pub const fn joined(self) -> bool {
        matches!(self.roll, Roll::Joined)
    }

    /// The pressed record the facts give, by the sim's own bits.
    #[must_use]
    pub const fn record(self) -> u8 {
        let vouched = if self.vouched {
            pharmakos_sim::holdfast::Pressed::VOUCHED
        } else {
            0
        };
        let commissioned = if matches!(self.roll, Roll::SetApart | Roll::Joined) {
            pharmakos_sim::holdfast::Pressed::COMMISSIONED
        } else {
            0
        };
        vouched | commissioned
    }
}

/// What one seat can see of its own frozen snapshot, for one verification.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Scope {
    seat: SeatId,
    economy: SeatEconomy,
    beacons: Vec<KnownBeacon>,
    features: Vec<KnownFeature>,
    /// The height the seat believes each feature stands at, in ascending
    /// `feature_id` order (M7's `sense2b`; [`Scope::set_feature_height`]).
    feature_heights: Vec<(String, i32)>,
    commander: Option<Voxel>,
    sightings: Vec<Sighting>,
    /// How long ago the seat was told each look it was told of later than the
    /// look was taken, in ascending [`Sighted`] order (M7's `sense2a`;
    /// [`Scope::set_told_age`]).
    told_ages: Vec<(Sighted, u32)>,
    /// What the seat holds only unconfirmed looks of, ascending (M8's
    /// `rumour0`; [`Scope::set_unconfirmed`]).
    unconfirmed: Vec<Sighted>,
    /// The seat's own names whose Stakes are gone, ascending (M7's `sense2a`;
    /// [`Scope::set_gone`]).
    gone: Vec<String>,
    licences: Vec<Licence>,
    sphere_radii: Vec<(String, NonZeroU32)>,
    spires: Vec<String>,
    /// The seat's own Stakes that are on the air, ascending (M8's `voice2a`).
    on_the_air: Vec<String>,
    /// Whether a finished Radio Mast of the seat's stands.
    has_a_mast: bool,
    holdfast: Vec<(String, StakeHoldfast)>,
    enters_at_once: bool,
    cables: Vec<KnownCable>,
    /// Each ward's guarantors at the frozen tick, by the ward's id, each list
    /// ascending (M4's `sur2`; [`Scope::set_guarantors`]).
    guarantors: Vec<(String, Vec<String>)>,
    /// The enemy guns the seat has seen, one a column, in ascending column
    /// order (M6's `tamp2`; [`Scope::push_known_gun`]).
    known_guns: Vec<KnownGun>,
    /// The grade in force at each enemy Stake in the seat's live vision, in
    /// ascending id order (M6's `tamp2`; [`Scope::set_enemy_grade`]).
    enemy_grades: Vec<(String, Grade)>,
}

/// One of the seat's own cables as the frozen world names it (S4's slice 3):
/// its run's two Stakes in the order the sim walks it, whether it was whole
/// when last reported, and the seat's own Stakes whose Build list lays it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KnownCable {
    /// The Stake the run is walked from: the lower id end
    /// (`pharmakos_sim::cable::ends_of`).
    pub from: String,
    /// The Stake the run is walked to.
    pub to: String,
    /// Whole when last reported.
    pub whole: bool,
    /// The seat's own Stakes whose Build list names it, ascending.
    pub laid_by: Vec<String>,
}

impl KnownCable {
    /// Whether it joins these two Stakes, in either order.
    #[must_use]
    pub fn joins(&self, one: &str, other: &str) -> bool {
        (self.from == one && self.to == other) || (self.from == other && self.to == one)
    }
}

impl Scope {
    /// An empty view for `seat`: no beacons, no features, no commander
    /// position, no sightings, no licences, no grown sphere and no Spire.
    #[must_use]
    pub const fn new(seat: SeatId, economy: SeatEconomy) -> Scope {
        Scope {
            seat,
            economy,
            beacons: Vec::new(),
            features: Vec::new(),
            feature_heights: Vec::new(),
            commander: None,
            sightings: Vec::new(),
            told_ages: Vec::new(),
            unconfirmed: Vec::new(),
            gone: Vec::new(),
            licences: Vec::new(),
            sphere_radii: Vec::new(),
            spires: Vec::new(),
            on_the_air: Vec::new(),
            has_a_mast: false,
            holdfast: Vec::new(),
            enters_at_once: false,
            cables: Vec::new(),
            guarantors: Vec::new(),
            known_guns: Vec::new(),
            enemy_grades: Vec::new(),
        }
    }

    /// Add an enemy gun the seat has seen (M6's `tamp2`), keeping the list in
    /// ascending column order.
    ///
    /// A column holds one structure, so the list holds one gun a column. Of
    /// two the freshest is kept, since the seat's knowledge is its latest
    /// look; of two as fresh, the lower machine id, then owner, height and
    /// facing, so the list never depends on the order the gateway added them
    /// in.
    ///
    /// # Errors
    ///
    /// [`ScopeError::OwnGun`] for one of the seat's own, and
    /// [`ScopeError::FacingUnknown`] for a facing on anything but a Sentry in
    /// live vision.
    pub fn push_known_gun(&mut self, gun: KnownGun) -> Result<(), ScopeError> {
        if gun.owner == self.seat {
            return Err(ScopeError::OwnGun);
        }
        let faces = gun.machine == Machine::Structure(StructureKind::Sentry) && gun.age_ms == 0;
        if gun.facing.is_some() && !faces {
            return Err(ScopeError::FacingUnknown);
        }
        let column = |known: &KnownGun| (known.at.x, known.at.y);
        match self
            .known_guns
            .binary_search_by(|held| column(held).cmp(&column(&gun)))
        {
            Ok(index) => {
                let key = |known: &KnownGun| {
                    (
                        known.age_ms,
                        known.machine.id(),
                        known.owner,
                        known.at.z,
                        known.facing,
                    )
                };
                if let Some(slot) = self.known_guns.get_mut(index)
                    && key(&gun) < key(slot)
                {
                    *slot = gun;
                }
            }
            Err(index) => self.known_guns.insert(index, gun),
        }
        Ok(())
    }

    /// The same, as a builder.
    ///
    /// # Errors
    ///
    /// As [`Scope::push_known_gun`].
    pub fn with_known_gun(mut self, gun: KnownGun) -> Result<Scope, ScopeError> {
        self.push_known_gun(gun)?;
        Ok(self)
    }

    /// The enemy guns the seat has seen, in ascending column order.
    #[must_use]
    pub fn known_guns(&self) -> &[KnownGun] {
        &self.known_guns
    }

    /// Record the grade in force at an enemy Stake in the seat's live vision,
    /// which every viewer that sees it is told (M6's `tamp2`). A second call
    /// for one Stake replaces the first.
    ///
    /// # Errors
    ///
    /// [`ScopeError::UnknownBeacon`] for a beacon the view does not hold, and
    /// [`ScopeError::NotEnemyBeacon`] for one of the seat's own.
    pub fn set_enemy_grade(&mut self, beacon_id: &str, grade: Grade) -> Result<(), ScopeError> {
        let known = self
            .beacon(beacon_id)
            .ok_or_else(|| ScopeError::UnknownBeacon(beacon_id.to_owned()))?;
        if known.side == Ownership::Own {
            return Err(ScopeError::NotEnemyBeacon(beacon_id.to_owned()));
        }
        match self
            .enemy_grades
            .binary_search_by(|(held, _)| held.as_str().cmp(beacon_id))
        {
            Ok(index) => {
                if let Some((_, slot)) = self.enemy_grades.get_mut(index) {
                    *slot = grade;
                }
            }
            Err(index) => self
                .enemy_grades
                .insert(index, (beacon_id.to_owned(), grade)),
        }
        Ok(())
    }

    /// The same, as a builder.
    ///
    /// # Errors
    ///
    /// As [`Scope::set_enemy_grade`].
    pub fn with_enemy_grade(mut self, beacon_id: &str, grade: Grade) -> Result<Scope, ScopeError> {
        self.set_enemy_grade(beacon_id, grade)?;
        Ok(self)
    }

    /// The grade in force at the enemy Stake `beacon_id`, when it is in the
    /// seat's live vision; `None` for one only remembered, whose grade may
    /// have changed since, and for any other.
    #[must_use]
    pub fn enemy_grade(&self, beacon_id: &str) -> Option<Grade> {
        self.enemy_grades
            .iter()
            .find(|(held, _)| held == beacon_id)
            .map(|(_, grade)| *grade)
    }

    /// Add a beacon, keeping the list in ascending `beacon_id` order.
    ///
    /// A beacon already in the list is **replaced**, which is what keeps the id
    /// unique and therefore makes the sort key total (AGENTS.md section 4.6,
    /// item 62). The order is part of [`Scope::encode`], so it is part of
    /// `report_hash`: two gateways that add the same beacons in different
    /// orders must produce the same bytes.
    pub fn push_beacon(&mut self, beacon: KnownBeacon) {
        match self
            .beacons
            .binary_search_by(|existing| existing.beacon_id.cmp(&beacon.beacon_id))
        {
            Ok(index) => {
                if let Some(slot) = self.beacons.get_mut(index) {
                    *slot = beacon;
                }
            }
            Err(index) => self.beacons.insert(index, beacon),
        }
    }

    /// The same, as a builder, so a fixture reads as one expression.
    #[must_use]
    pub fn with_beacon(mut self, beacon: KnownBeacon) -> Scope {
        self.push_beacon(beacon);
        self
    }

    /// Whose view this is.
    #[must_use]
    pub const fn seat(&self) -> SeatId {
        self.seat
    }

    /// The seat's own treasury and power.
    #[must_use]
    pub const fn economy(&self) -> SeatEconomy {
        self.economy
    }

    /// Every beacon the seat knows, in ascending `beacon_id` order.
    #[must_use]
    pub fn beacons(&self) -> &[KnownBeacon] {
        &self.beacons
    }

    /// The beacon with exactly this id, if the seat knows one.
    #[must_use]
    pub fn beacon(&self, beacon_id: &str) -> Option<&KnownBeacon> {
        self.beacons
            .binary_search_by(|existing| existing.beacon_id.as_str().cmp(beacon_id))
            .ok()
            .and_then(|index| self.beacons.get(index))
    }

    /// The seat's own beacons, in the same order.
    pub fn own_beacons(&self) -> impl Iterator<Item = &KnownBeacon> {
        self.beacons
            .iter()
            .filter(|beacon| beacon.side == Ownership::Own)
    }

    /// Add a feature, keeping the list in ascending `feature_id` order.
    ///
    /// A feature already in the list is **replaced**, for the reason
    /// [`Scope::push_beacon`] gives: the id stays unique, so the order is
    /// total and the encoding does not depend on the order the gateway added
    /// them in.
    pub fn push_feature(&mut self, feature: KnownFeature) {
        match self
            .features
            .binary_search_by(|existing| existing.feature_id.cmp(&feature.feature_id))
        {
            Ok(index) => {
                if let Some(slot) = self.features.get_mut(index) {
                    *slot = feature;
                }
            }
            Err(index) => self.features.insert(index, feature),
        }
    }

    /// The same, as a builder.
    #[must_use]
    pub fn with_feature(mut self, feature: KnownFeature) -> Scope {
        self.push_feature(feature);
        self
    }

    /// Say the height the seat believes a feature stands at (M7's `sense2b`;
    /// `docs/design/sensing.md`, section 5): the voxel a machine raised `on` it
    /// would stand in, one above the ground, as a named anchor's `z` is. It is
    /// what the seat was told of the column, never how the world has it now, so
    /// a playbook is judged by what its author could know. A feature nothing is
    /// said of has no height, and no check guesses one.
    ///
    /// # Errors
    ///
    /// [`ScopeError::UnknownFeature`] for a feature the view does not hold.
    pub fn set_feature_height(&mut self, feature_id: &str, z: i32) -> Result<(), ScopeError> {
        if self.feature(feature_id).is_none() {
            return Err(ScopeError::UnknownFeature(feature_id.to_owned()));
        }
        // item 62: the key is the feature id, unique in the list.
        match self
            .feature_heights
            .binary_search_by(|(held, _)| held.as_str().cmp(feature_id))
        {
            Ok(index) => {
                if let Some((_, slot)) = self.feature_heights.get_mut(index) {
                    *slot = z;
                }
            }
            Err(index) => self
                .feature_heights
                .insert(index, (feature_id.to_owned(), z)),
        }
        Ok(())
    }

    /// The same, as a builder.
    ///
    /// # Errors
    ///
    /// As [`Scope::set_feature_height`].
    pub fn with_feature_height(mut self, feature_id: &str, z: i32) -> Result<Scope, ScopeError> {
        self.set_feature_height(feature_id, z)?;
        Ok(self)
    }

    /// The height the seat believes a feature stands at, where the view says
    /// one ([`Scope::set_feature_height`]).
    #[must_use]
    pub fn feature_height(&self, feature_id: &str) -> Option<i32> {
        // item 62: the key is the feature id, unique in the list.
        self.feature_heights
            .binary_search_by(|(held, _)| held.as_str().cmp(feature_id))
            .ok()
            .and_then(|index| self.feature_heights.get(index))
            .map(|(_, z)| *z)
    }

    /// Every feature the seat knows, in ascending `feature_id` order.
    #[must_use]
    pub fn features(&self) -> &[KnownFeature] {
        &self.features
    }

    /// The feature with exactly this id, if the seat knows one.
    #[must_use]
    pub fn feature(&self, feature_id: &str) -> Option<&KnownFeature> {
        self.features
            .binary_search_by(|existing| existing.feature_id.as_str().cmp(feature_id))
            .ok()
            .and_then(|index| self.features.get(index))
    }

    /// Set where the commander stands in the frozen snapshot, as a voxel.
    pub fn set_commander(&mut self, at: Option<Voxel>) {
        self.commander = at;
    }

    /// The same, as a builder.
    #[must_use]
    pub fn with_commander(mut self, at: Voxel) -> Scope {
        self.commander = Some(at);
        self
    }

    /// Where the commander stands, if the view carries it. `covering`'s
    /// "nearest" measures from here at step start; the verifier carries it so
    /// that the hash covers it and never ranks from it.
    #[must_use]
    pub const fn commander(&self) -> Option<Voxel> {
        self.commander
    }

    /// Add a sighting, keeping the list in ascending [`Sighted`] order.
    ///
    /// One sighting per thing seen, so the order is total. A second sighting
    /// of something already in the list keeps **the freshest** of the two (the
    /// smaller age, and on a tie the one already held): the seat's knowledge is
    /// its latest look, and keeping the freshest is the only rule under which
    /// the encoding does not depend on the order the gateway added them in.
    /// The age a look was told at ([`Scope::set_told_age`]) and its word
    /// ([`Scope::set_unconfirmed`]) are that look's, so they go with it when a
    /// fresher one takes its place.
    pub fn push_sighting(&mut self, sighting: Sighting) {
        match self
            .sightings
            .binary_search_by(|existing| existing.what.cmp(&sighting.what))
        {
            Ok(index) => {
                if let Some(slot) = self.sightings.get_mut(index)
                    && sighting.age_ms < slot.age_ms
                {
                    if let Ok(told) = self
                        .told_ages
                        .binary_search_by(|(of, _)| of.cmp(&sighting.what))
                    {
                        self.told_ages.remove(told);
                    }
                    if let Ok(word) = self.unconfirmed.binary_search(&sighting.what) {
                        self.unconfirmed.remove(word);
                    }
                    *slot = sighting;
                }
            }
            Err(index) => self.sightings.insert(index, sighting),
        }
    }

    /// Say how long ago the seat was told of the look the view holds of
    /// `what`, in game milliseconds (M7's `sense2a`; `docs/design/sensing.md`,
    /// section 7): what a scout saw is told when it comes home, and what a
    /// group of Stakes cut off from the seat saw, when a cable joins it. A
    /// look nothing is said of was told as it was taken, and setting the two
    /// ages equal says just that, so one view has one encoding.
    ///
    /// The age every check compares is the look's own, from when it was taken;
    /// this one is only said beside it.
    ///
    /// # Errors
    ///
    /// [`ScopeError::NotSighted`] for a thing the view holds no sighting of,
    /// and [`ScopeError::ToldBeforeSeen`] for a telling older than the look.
    pub fn set_told_age(&mut self, what: &Sighted, told_age_ms: u32) -> Result<(), ScopeError> {
        let seen_age_ms = self
            .sighting(what)
            .ok_or_else(|| ScopeError::NotSighted(what.clone()))?
            .age_ms;
        if told_age_ms > seen_age_ms {
            return Err(ScopeError::ToldBeforeSeen {
                what: what.clone(),
                seen_age_ms,
                told_age_ms,
            });
        }
        let at = self.told_ages.binary_search_by(|(of, _)| of.cmp(what));
        match (at, told_age_ms == seen_age_ms) {
            (Ok(index), true) => {
                self.told_ages.remove(index);
            }
            (Ok(index), false) => {
                if let Some((_, slot)) = self.told_ages.get_mut(index) {
                    *slot = told_age_ms;
                }
            }
            (Err(_), true) => {}
            (Err(index), false) => self.told_ages.insert(index, (what.clone(), told_age_ms)),
        }
        Ok(())
    }

    /// The same, as a builder.
    ///
    /// # Errors
    ///
    /// As [`Scope::set_told_age`].
    pub fn with_told_age(mut self, what: &Sighted, told_age_ms: u32) -> Result<Scope, ScopeError> {
        self.set_told_age(what, told_age_ms)?;
        Ok(self)
    }

    /// How long ago the seat was told of the look `sighting`, in game
    /// milliseconds, where that is later than it was taken: `None` for one it
    /// was told of as it was taken.
    #[must_use]
    pub fn told_age_ms(&self, sighting: &Sighting) -> Option<u32> {
        self.told_ages
            .binary_search_by(|(of, _)| of.cmp(&sighting.what))
            .ok()
            .and_then(|index| self.told_ages.get(index))
            .map(|(_, told)| *told)
    }

    /// Say that the seat holds only unconfirmed looks of `what` (M8's
    /// `rumour0`; `docs/design/sensing.md`, section 3.3): the look the view
    /// holds is unconfirmed, and no confirmed one is kept beside it. A thing
    /// nothing is said of has a confirmed look. Saying it twice says it once.
    ///
    /// # Errors
    ///
    /// [`ScopeError::NotSighted`] for a thing the view holds no sighting of.
    pub fn set_unconfirmed(&mut self, what: &Sighted) -> Result<(), ScopeError> {
        if self.sighting(what).is_none() {
            return Err(ScopeError::NotSighted(what.clone()));
        }
        // item 62: the key is what was seen, unique in the list.
        if let Err(index) = self.unconfirmed.binary_search(what) {
            self.unconfirmed.insert(index, what.clone());
        }
        Ok(())
    }

    /// The same, as a builder.
    ///
    /// # Errors
    ///
    /// As [`Scope::set_unconfirmed`].
    pub fn with_unconfirmed(mut self, what: &Sighted) -> Result<Scope, ScopeError> {
        self.set_unconfirmed(what)?;
        Ok(self)
    }

    /// Whether the seat holds only unconfirmed looks of `what`
    /// ([`Scope::set_unconfirmed`]); `false` for a thing it holds none of.
    #[must_use]
    pub fn only_unconfirmed(&self, what: &Sighted) -> bool {
        self.unconfirmed.binary_search(what).is_ok()
    }

    /// The sighting the view holds of `what`.
    #[must_use]
    pub fn sighting(&self, what: &Sighted) -> Option<&Sighting> {
        self.sightings
            .binary_search_by(|held| held.what.cmp(what))
            .ok()
            .and_then(|index| self.sightings.get(index))
    }

    /// The same, as a builder.
    #[must_use]
    pub fn with_sighting(mut self, sighting: Sighting) -> Scope {
        self.push_sighting(sighting);
        self
    }

    /// Every sighting the seat holds, beacons first.
    #[must_use]
    pub fn sightings(&self) -> &[Sighting] {
        &self.sightings
    }

    /// The seat's sighting of the enemy beacon with exactly this handle.
    #[must_use]
    pub fn beacon_sighting(&self, beacon_id: &str) -> Option<&Sighting> {
        self.sightings
            .iter()
            .find(|sighting| matches!(&sighting.what, Sighted::Beacon(id) if id == beacon_id))
    }

    /// The seat's sightings of other seats' commanders. A sighting of the
    /// seat's own commander, which a gateway should never put in the view, is
    /// left out here, so it can never stand in for an enemy one.
    pub fn commander_sightings(&self) -> impl Iterator<Item = &Sighting> {
        let own = self.seat;
        self.sightings.iter().filter(
            move |sighting| matches!(sighting.what, Sighted::Commander(seat) if seat != own),
        )
    }

    /// Record that the seat holds `licence`, keeping the set in ascending
    /// order with no repeats, so the encoding does not depend on the order or
    /// the number of times the gateway added it.
    ///
    /// # Errors
    ///
    /// [`ScopeError::UnspecifiedLicence`] for the enum's sentinel.
    pub fn grant_licence(&mut self, licence: Licence) -> Result<(), ScopeError> {
        if licence == Licence::Unspecified {
            return Err(ScopeError::UnspecifiedLicence);
        }
        if let Err(index) = self.licences.binary_search(&licence) {
            self.licences.insert(index, licence);
        }
        Ok(())
    }

    /// The same, as a builder.
    ///
    /// # Errors
    ///
    /// As [`Scope::grant_licence`].
    pub fn with_licence(mut self, licence: Licence) -> Result<Scope, ScopeError> {
        self.grant_licence(licence)?;
        Ok(self)
    }

    /// Every licence the seat holds, in ascending order.
    #[must_use]
    pub fn licences(&self) -> &[Licence] {
        &self.licences
    }

    /// Whether the seat holds `licence`.
    #[must_use]
    pub fn holds(&self, licence: Licence) -> bool {
        self.licences.binary_search(&licence).is_ok()
    }

    /// Set one of the seat's own beacons' sphere radius, in voxels, as the
    /// gateway serves it (`BeaconSummary.sphere_radius_voxels`, S3's plan,
    /// E3). A second call for one beacon replaces the first.
    ///
    /// # Errors
    ///
    /// [`ScopeError::UnknownBeacon`] when the view holds no beacon `beacon_id`
    /// (add the beacon first), [`ScopeError::NotOwnBeacon`] when it holds it
    /// as another seat's, and [`ScopeError::RadiusPastBound`] for a radius
    /// past the sim's `i16` load bound. A radius at or below the base row is
    /// [`Scope::check`]'s, since the base is the rules table's.
    pub fn set_sphere_radius(
        &mut self,
        beacon_id: &str,
        radius_voxels: NonZeroU32,
    ) -> Result<(), ScopeError> {
        self.own(beacon_id)?;
        if i16::try_from(radius_voxels.get()).is_err() {
            return Err(ScopeError::RadiusPastBound {
                beacon: beacon_id.to_owned(),
                radius: radius_voxels.get(),
            });
        }
        match self
            .sphere_radii
            .binary_search_by(|(held, _)| held.as_str().cmp(beacon_id))
        {
            Ok(index) => {
                if let Some(slot) = self.sphere_radii.get_mut(index) {
                    slot.1 = radius_voxels;
                }
            }
            Err(index) => self
                .sphere_radii
                .insert(index, (beacon_id.to_owned(), radius_voxels)),
        }
        Ok(())
    }

    /// The same, as a builder.
    ///
    /// # Errors
    ///
    /// As [`Scope::set_sphere_radius`].
    pub fn with_sphere_radius(
        mut self,
        beacon_id: &str,
        radius_voxels: NonZeroU32,
    ) -> Result<Scope, ScopeError> {
        self.set_sphere_radius(beacon_id, radius_voxels)?;
        Ok(self)
    }

    /// The radius the view holds for one of the seat's own beacons, when the
    /// gateway set one. `None` means the view says nothing beyond the beacon
    /// itself, so its sphere is the rules table's base radius: a grown radius
    /// is always set, because only a Spire grows one (S3's plan, E3).
    #[must_use]
    pub fn sphere_radius(&self, beacon_id: &str) -> Option<NonZeroU32> {
        self.sphere_radii
            .binary_search_by(|(held, _)| held.as_str().cmp(beacon_id))
            .ok()
            .and_then(|index| self.sphere_radii.get(index))
            .map(|(_, radius)| *radius)
    }

    /// Every radius the view holds, in ascending beacon id order.
    #[must_use]
    pub fn sphere_radii(&self) -> &[(String, NonZeroU32)] {
        &self.sphere_radii
    }

    /// Record that a Resonance Spire stands at one of the seat's own beacons,
    /// as the sim's one-per-beacon rule reads the frozen world. A second call
    /// for one beacon changes nothing.
    ///
    /// # Errors
    ///
    /// As [`Scope::set_sphere_radius`].
    pub fn set_spire(&mut self, beacon_id: &str) -> Result<(), ScopeError> {
        self.own(beacon_id)?;
        if let Err(index) = self
            .spires
            .binary_search_by(|held| held.as_str().cmp(beacon_id))
        {
            self.spires.insert(index, beacon_id.to_owned());
        }
        Ok(())
    }

    /// The same, as a builder.
    ///
    /// # Errors
    ///
    /// As [`Scope::set_spire`].
    pub fn with_spire(mut self, beacon_id: &str) -> Result<Scope, ScopeError> {
        self.set_spire(beacon_id)?;
        Ok(self)
    }

    /// Whether a Resonance Spire stands at this beacon in the frozen snapshot.
    #[must_use]
    pub fn spire_at(&self, beacon_id: &str) -> bool {
        self.spires
            .binary_search_by(|held| held.as_str().cmp(beacon_id))
            .is_ok()
    }

    /// Record that the seat's own Stake `beacon_id` is on the air. A second call for one
    /// Stake changes nothing.
    ///
    /// # Errors
    ///
    /// As [`Scope::set_sphere_radius`].
    pub fn set_on_the_air(&mut self, beacon_id: &str) -> Result<(), ScopeError> {
        self.own(beacon_id)?;
        if let Err(index) = self
            .on_the_air
            .binary_search_by(|held| held.as_str().cmp(beacon_id))
        {
            self.on_the_air.insert(index, beacon_id.to_owned());
        }
        Ok(())
    }

    /// Whether the seat's Stake `beacon_id` is on the air.
    #[must_use]
    pub fn is_on_the_air(&self, beacon_id: &str) -> bool {
        self.on_the_air
            .binary_search_by(|held| held.as_str().cmp(beacon_id))
            .is_ok()
    }

    /// Record whether a finished Radio Mast of the seat's stands.
    pub const fn set_has_a_mast(&mut self, has: bool) {
        self.has_a_mast = has;
    }

    /// Whether one does.
    #[must_use]
    pub const fn has_a_mast(&self) -> bool {
        self.has_a_mast
    }

    /// Every beacon a Spire stands at, in ascending id order.
    #[must_use]
    pub fn spires(&self) -> &[String] {
        &self.spires
    }

    /// Record one of the seat's own Stakes' holdfast, as the frozen snapshot
    /// holds it (S4's slice 2). A second call for one Stake replaces the
    /// first. Facts equal to the default ([`StakeHoldfast::default`]) are not
    /// kept, so a view that says them and one that says nothing encode alike.
    ///
    /// # Errors
    ///
    /// As [`Scope::set_sphere_radius`].
    pub fn set_holdfast(
        &mut self,
        beacon_id: &str,
        facts: StakeHoldfast,
    ) -> Result<(), ScopeError> {
        self.own(beacon_id)?;
        let at = self
            .holdfast
            // item 62: the key is the beacon id, unique in the list.
            .binary_search_by(|(held, _)| held.as_str().cmp(beacon_id));
        match (at, facts == StakeHoldfast::default()) {
            (Ok(index), true) => {
                self.holdfast.remove(index);
            }
            (Ok(index), false) => {
                if let Some((_, slot)) = self.holdfast.get_mut(index) {
                    *slot = facts;
                }
            }
            (Err(_), true) => {}
            (Err(index), false) => self.holdfast.insert(index, (beacon_id.to_owned(), facts)),
        }
        Ok(())
    }

    /// The same, as a builder.
    ///
    /// # Errors
    ///
    /// As [`Scope::set_holdfast`].
    pub fn with_holdfast(
        mut self,
        beacon_id: &str,
        facts: StakeHoldfast,
    ) -> Result<Scope, ScopeError> {
        self.set_holdfast(beacon_id, facts)?;
        Ok(self)
    }

    /// One of the seat's own Stakes' holdfast, as the view holds it: the
    /// default (not vouched, not entered) for one it sets nothing for.
    #[must_use]
    pub fn holdfast(&self, beacon_id: &str) -> StakeHoldfast {
        // A Stake the view sets nothing for holds the default facts: they are
        // not kept ([`Scope::set_holdfast`]), so the default is exact.
        let found = self
            .holdfast
            // item 62: the key is the beacon id, unique in the list.
            .binary_search_by(|(held, _)| held.as_str().cmp(beacon_id))
            .ok()
            .and_then(|index| self.holdfast.get(index));
        match found {
            Some((_, facts)) => *facts,
            None => StakeHoldfast::default(),
        }
    }

    /// Record whether the match enters a Stake the moment it is driven: the
    /// Warm start setting (S4's slice 2; `holdfast.md`, section 10).
    pub fn set_enters_at_once(&mut self, at_once: bool) {
        self.enters_at_once = at_once;
    }

    /// The same, as a builder.
    #[must_use]
    pub const fn with_enters_at_once(mut self, at_once: bool) -> Scope {
        self.enters_at_once = at_once;
        self
    }

    /// Whether the match enters a Stake the moment it is driven.
    #[must_use]
    pub const fn enters_at_once(&self) -> bool {
        self.enters_at_once
    }

    /// Mark one of the seat's own names as a Stake that is gone (M7's
    /// `sense2a`; the module doc): it stands nowhere, speaks for nobody and
    /// joins nothing. Marking one twice changes nothing.
    ///
    /// # Errors
    ///
    /// As [`Scope::set_sphere_radius`].
    pub fn set_gone(&mut self, beacon_id: &str) -> Result<(), ScopeError> {
        self.own(beacon_id)?;
        // item 62: the key is the beacon id, unique in the list.
        if let Err(index) = self
            .gone
            .binary_search_by(|held| held.as_str().cmp(beacon_id))
        {
            self.gone.insert(index, beacon_id.to_owned());
        }
        Ok(())
    }

    /// The same, as a builder.
    ///
    /// # Errors
    ///
    /// As [`Scope::set_gone`].
    pub fn with_gone(mut self, beacon_id: &str) -> Result<Scope, ScopeError> {
        self.set_gone(beacon_id)?;
        Ok(self)
    }

    /// Whether the view says this name is one of the seat's own whose Stake is
    /// gone.
    #[must_use]
    pub fn gone(&self, beacon_id: &str) -> bool {
        // item 62: the key is the beacon id, unique in the list.
        self.gone
            .binary_search_by(|held| held.as_str().cmp(beacon_id))
            .is_ok()
    }

    /// Record one of the seat's own cables (S4's slice 3), kept in ascending
    /// order of its two ends; a cable already held between the same two
    /// Stakes is replaced.
    ///
    /// # Errors
    ///
    /// [`ScopeError::UnknownBeacon`] or [`ScopeError::NotOwnBeacon`] for an
    /// end or a Stake that lays it that the view does not hold as the seat's
    /// own, and [`ScopeError::CableToItself`] for a cable whose two ends are
    /// one Stake.
    pub fn set_cable(&mut self, mut cable: KnownCable) -> Result<(), ScopeError> {
        if cable.from == cable.to {
            return Err(ScopeError::CableToItself(cable.from));
        }
        self.own(&cable.from)?;
        self.own(&cable.to)?;
        for stake in &cable.laid_by {
            self.own(stake)?;
        }
        cable.laid_by.sort_unstable();
        cable.laid_by.dedup();
        let found = {
            let wanted = sorted_pair(&cable.from, &cable.to);
            // item 62: the key is the pair of ends, unique in the list.
            self.cables
                .binary_search_by(|held| sorted_pair(&held.from, &held.to).cmp(&wanted))
        };
        match found {
            Ok(index) => {
                if let Some(slot) = self.cables.get_mut(index) {
                    *slot = cable;
                }
            }
            Err(index) => self.cables.insert(index, cable),
        }
        Ok(())
    }

    /// The same, as a builder.
    ///
    /// # Errors
    ///
    /// As [`Scope::set_cable`].
    pub fn with_cable(mut self, cable: KnownCable) -> Result<Scope, ScopeError> {
        self.set_cable(cable)?;
        Ok(self)
    }

    /// The seat's own cables the view holds, in ascending order of their
    /// ends.
    #[must_use]
    pub fn cables(&self) -> &[KnownCable] {
        &self.cables
    }

    /// The seat's own cable between these two Stakes, when the view holds
    /// one.
    #[must_use]
    pub fn cable(&self, one: &str, other: &str) -> Option<&KnownCable> {
        self.cables.iter().find(|known| known.joins(one, other))
    }

    /// Record the guarantors whose holdings cover `ward` at the frozen tick
    /// (M4's `sur2`; `holdfast.md`, section 7): the sim's own list
    /// (`World::guarantors_of`), so the Ledger names a ward's guarantor
    /// without reading the ground. Kept ascending with no repeat; an empty
    /// list removes the ward's entry, as a Stake with no guarantor is said
    /// by setting nothing.
    ///
    /// # Errors
    ///
    /// [`ScopeError::UnknownBeacon`] or [`ScopeError::NotOwnBeacon`] for a
    /// ward or a guarantor that is not one of the seat's own beacons in the
    /// view, and [`ScopeError::GuarantorOfItself`] for a ward named among its
    /// own guarantors.
    pub fn set_guarantors(
        &mut self,
        ward: &str,
        mut guarantors: Vec<String>,
    ) -> Result<(), ScopeError> {
        self.own(ward)?;
        for guarantor in &guarantors {
            if guarantor == ward {
                return Err(ScopeError::GuarantorOfItself(ward.to_owned()));
            }
            self.own(guarantor)?;
        }
        guarantors.sort_unstable();
        guarantors.dedup();
        // item 62: the key is the ward's id, unique in the list.
        let at = self
            .guarantors
            .binary_search_by(|(held, _)| held.as_str().cmp(ward));
        match (at, guarantors.is_empty()) {
            (Ok(index), true) => {
                self.guarantors.remove(index);
            }
            (Ok(index), false) => {
                if let Some((_, slot)) = self.guarantors.get_mut(index) {
                    *slot = guarantors;
                }
            }
            (Err(_), true) => {}
            (Err(index), false) => self.guarantors.insert(index, (ward.to_owned(), guarantors)),
        }
        Ok(())
    }

    /// The same, as a builder.
    ///
    /// # Errors
    ///
    /// As [`Scope::set_guarantors`].
    pub fn with_guarantors(
        mut self,
        ward: &str,
        guarantors: Vec<String>,
    ) -> Result<Scope, ScopeError> {
        self.set_guarantors(ward, guarantors)?;
        Ok(self)
    }

    /// The guarantors whose holdings cover `ward` at the frozen tick,
    /// ascending: empty for a Stake that is no ward.
    #[must_use]
    pub fn guarantors_of(&self, ward: &str) -> &[String] {
        // A Stake that is no ward has no entry ([`Scope::set_guarantors`]),
        // so the empty list is exact, as for [`Scope::holdfast`].
        let found = self
            .guarantors
            .binary_search_by(|(held, _)| held.as_str().cmp(ward))
            .ok()
            .and_then(|index| self.guarantors.get(index));
        match found {
            Some((_, list)) => list,
            None => &[],
        }
    }

    /// Whether the view's per-beacon facts still hold against the rules
    /// table's base radius: every radius is above `base_radius_voxels`, and
    /// every radius and Spire is about a beacon the view still holds as the
    /// seat's own ([`Scope::push_beacon`] replaces a beacon whole, so one set
    /// before can be left behind). [`crate::Input::new`] asks this.
    ///
    /// # Errors
    ///
    /// The first fact that does not hold, in the encoding's order:
    /// [`ScopeError::UnknownBeacon`], [`ScopeError::NotOwnBeacon`] or
    /// [`ScopeError::RadiusNotGrown`], or [`ScopeError::WardDisagrees`] for
    /// a ward and its guarantors that disagree. A cable whose two ends are one Stake
    /// ([`ScopeError::CableToItself`]) is refused by [`Scope::set_cable`],
    /// the only way one enters.
    pub fn check(&self, base_radius_voxels: i32) -> Result<(), ScopeError> {
        for (beacon_id, radius) in &self.sphere_radii {
            self.own(beacon_id)?;
            if i64::from(radius.get()) <= i64::from(base_radius_voxels) {
                return Err(ScopeError::RadiusNotGrown {
                    beacon: beacon_id.clone(),
                    radius: radius.get(),
                    base: base_radius_voxels,
                });
            }
        }
        for beacon_id in self.spires.iter().chain(&self.on_the_air) {
            self.own(beacon_id)?;
        }
        for (beacon_id, _) in &self.holdfast {
            self.own(beacon_id)?;
        }
        for beacon_id in &self.gone {
            self.own(beacon_id)?;
        }
        for cable in &self.cables {
            self.own(&cable.from)?;
            self.own(&cable.to)?;
            for stake in &cable.laid_by {
                self.own(stake)?;
            }
        }
        for (ward, guarantors) in &self.guarantors {
            self.own(ward)?;
            for guarantor in guarantors {
                self.own(guarantor)?;
            }
            if !self.holdfast(ward).warded {
                return Err(ScopeError::WardDisagrees(ward.clone()));
            }
        }
        for (beacon_id, facts) in &self.holdfast {
            if facts.warded && self.guarantors_of(beacon_id).is_empty() {
                return Err(ScopeError::WardDisagrees(beacon_id.clone()));
            }
        }
        Ok(())
    }

    /// The beacon with this id, when the view holds it as the seat's own.
    fn own(&self, beacon_id: &str) -> Result<&KnownBeacon, ScopeError> {
        let known = self
            .beacon(beacon_id)
            .ok_or_else(|| ScopeError::UnknownBeacon(beacon_id.to_owned()))?;
        if known.side != Ownership::Own {
            return Err(ScopeError::NotOwnBeacon(beacon_id.to_owned()));
        }
        Ok(known)
    }

    /// Append the view to the canonical encoding.
    ///
    /// Fixed stride and length prefixes throughout, exactly as
    /// [`Enc`](pharmakos_sim::encoding::Enc) asks: nothing here can be confused
    /// with its neighbour, and no `usize` reaches the bytes.
    ///
    /// The beacons, then the features, then the commander, then the
    /// sightings, then the licences, the sphere radii and the Spires, then
    /// each own Stake's holdfast and place on the roll, whether the match
    /// enters a Stake at once, and the seat's own cables. An
    /// absent `covered_by` or commander is a `false` presence
    /// byte; a present one is `true` followed by the value, so "none" and "the
    /// empty string" or "the origin" never share bytes. A sighting is a tag
    /// (1 a beacon, 2 a commander), its key (the handle, or the seat), where it
    /// was seen and its age. A licence is its `gp.v1.Licence` number, a radius
    /// its beacon's id and its voxels, and a Spire its beacon's id, each list
    /// length-prefixed. The features and the commander widened this
    /// encoding in S1, the sightings in S2 (task `vfy2`), and the licences,
    /// radii and Spires in S3 (task `vfy5`), the holdfast in S4's slice 2,
    /// and the roll and the cables in its slice 3, a Stake's ward in M4's
    /// `sur0`, a Stake's doubt, the enemy guns seen and the enemy grades
    /// in live vision in M6's `tamp2`, the ages looks were told at and the
    /// names of Stakes that are gone in M7's `sense2a`, the features'
    /// heights in M7's `sense2b`, and which looks are only unconfirmed in M8's
    /// `rumour0`, and `REPORT_HASH_DOMAIN` moved each time, so every
    /// `report_hash` moved once each time, the view's content otherwise
    /// unchanged.
    ///
    /// # Errors
    ///
    /// [`HashError::TooLong`] for a list or a string past a `u32` length
    /// prefix, which no view this game builds holds.
    pub(crate) fn encode(&self, enc: &mut Enc) -> Result<(), HashError> {
        enc.u8(self.seat.raw());
        enc.i64(self.economy.treasury.raw());
        enc.i32(self.economy.supply.raw());
        enc.i32(self.economy.draw.raw());
        enc.len(length("the view's beacon list", self.beacons.len())?);
        for beacon in &self.beacons {
            encode_str(enc, "a beacon id", &beacon.beacon_id)?;
            enc.u8(beacon.owner.raw());
            enc.i32(beacon.side.as_i32());
            enc.i32(i32::from(beacon.mandate));
            enc.len(length("a beacon's tag list", beacon.tags.len())?);
            for tag in &beacon.tags {
                encode_str(enc, "a beacon's tag", tag)?;
            }
            enc.i32(beacon.at.x);
            enc.i32(beacon.at.y);
            enc.i32(beacon.at.z);
            enc.bool(beacon.is_core);
        }
        enc.len(length("the view's feature list", self.features.len())?);
        for feature in &self.features {
            encode_str(enc, "a feature id", &feature.feature_id)?;
            enc.i32(feature.kind.as_i32());
            enc.i32(i32::from(feature.grade));
            enc.i32(feature.x);
            enc.i32(feature.y);
            enc.bool(feature.live);
            match feature.covered_by.as_deref() {
                None => enc.bool(false),
                Some(beacon_id) => {
                    enc.bool(true);
                    encode_str(enc, "a covering beacon's id", beacon_id)?;
                }
            }
        }
        match self.commander {
            None => enc.bool(false),
            Some(at) => {
                enc.bool(true);
                enc.i32(at.x);
                enc.i32(at.y);
                enc.i32(at.z);
            }
        }
        enc.len(length("the view's sighting list", self.sightings.len())?);
        for sighting in &self.sightings {
            encode_sighted(enc, &sighting.what)?;
            enc.i32(sighting.at.x);
            enc.i32(sighting.at.y);
            enc.i32(sighting.at.z);
            enc.u32(sighting.age_ms);
        }
        enc.len(length("the view's licence list", self.licences.len())?);
        for licence in &self.licences {
            enc.i32(i32::from(*licence));
        }
        enc.len(length("the view's sphere radii", self.sphere_radii.len())?);
        for (beacon_id, radius) in &self.sphere_radii {
            encode_str(enc, "a grown sphere's beacon id", beacon_id)?;
            enc.u32(radius.get());
        }
        enc.len(length("the view's Spires", self.spires.len())?);
        for beacon_id in &self.spires {
            encode_str(enc, "a Spire's beacon id", beacon_id)?;
        }
        enc.len(length(
            "the view's Stakes on the air",
            self.on_the_air.len(),
        )?);
        for beacon_id in &self.on_the_air {
            encode_str(enc, "a Stake on the air's id", beacon_id)?;
        }
        enc.bool(self.has_a_mast);
        self.encode_holdfast(enc)
    }

    /// The holdfast part of [`Scope::encode`] (S4's slices 2 and 3, M4's
    /// `sur0` and `sur2`): each own Stake's facts, whether the match enters
    /// a Stake at once, the seat's own cables and each ward's guarantors.
    fn encode_holdfast(&self, enc: &mut Enc) -> Result<(), HashError> {
        // S4's slice 2: each own Stake's holdfast, and whether the match
        // enters a Stake at once.
        enc.len(length("the view's holdfast", self.holdfast.len())?);
        for (beacon_id, facts) in &self.holdfast {
            encode_str(enc, "a Stake's id", beacon_id)?;
            enc.bool(facts.vouched);
            enc.bool(facts.entered);
            // S4's slice 3: its place on the roll.
            enc.u8(match facts.roll {
                Roll::Off => 0,
                Roll::SetApart => 1,
                Roll::Joined => 2,
            });
            // M4's `sur0`: whether a guarantor's holding covers it.
            enc.bool(facts.warded);
            // M6's `tamp2`: whether it is in doubt.
            enc.bool(facts.doubt == Doubt::InDoubt);
        }
        enc.bool(self.enters_at_once);
        // S4's slice 3: the seat's own cables, each its two ends in the
        // order the sim walks its run, whether it is whole and the Stakes
        // that lay it.
        enc.len(length("the view's cables", self.cables.len())?);
        for cable in &self.cables {
            encode_str(enc, "a cable's first end", &cable.from)?;
            encode_str(enc, "a cable's second end", &cable.to)?;
            enc.bool(cable.whole);
            enc.len(length("a cable's laying Stakes", cable.laid_by.len())?);
            for stake in &cable.laid_by {
                encode_str(enc, "a cable's laying Stake", stake)?;
            }
        }
        // M4's `sur2`: each ward's guarantors, which the Ledger names.
        enc.len(length("the view's wards", self.guarantors.len())?);
        for (ward, guarantors) in &self.guarantors {
            encode_str(enc, "a ward's id", ward)?;
            enc.len(length("a ward's guarantors", guarantors.len())?);
            for guarantor in guarantors {
                encode_str(enc, "a ward's guarantor", guarantor)?;
            }
        }
        self.encode_enemy(enc)
    }

    /// The enemy part of [`Scope::encode`] (M6's `tamp2`): the guns the seat
    /// has seen and the grades in its live vision. A facing is a presence
    /// byte, then its quarter turns.
    fn encode_enemy(&self, enc: &mut Enc) -> Result<(), HashError> {
        enc.len(length("the view's enemy guns", self.known_guns.len())?);
        for gun in &self.known_guns {
            enc.u8(gun.owner.raw());
            enc.u8(gun.machine.id());
            enc.i32(gun.at.x);
            enc.i32(gun.at.y);
            enc.i32(gun.at.z);
            match gun.facing {
                None => enc.bool(false),
                Some(facing) => {
                    enc.bool(true);
                    enc.u8(facing.raw());
                }
            }
            enc.u32(gun.age_ms);
        }
        enc.len(length("the view's enemy grades", self.enemy_grades.len())?);
        for (beacon_id, grade) in &self.enemy_grades {
            encode_str(enc, "an enemy Stake's id", beacon_id)?;
            enc.u8(grade.id());
        }
        // The looks told of later than they were taken (M7's `sense2a`).
        enc.len(length("the view's told ages", self.told_ages.len())?);
        for (what, told_age_ms) in &self.told_ages {
            encode_sighted(enc, what)?;
            enc.u32(*told_age_ms);
        }
        // The seat's own names whose Stakes are gone (M7's `sense2a`).
        enc.len(length("the view's gone Stakes", self.gone.len())?);
        for beacon_id in &self.gone {
            encode_str(enc, "a gone Stake's id", beacon_id)?;
        }
        // The heights the seat believes its features stand at (M7's
        // `sense2b`).
        enc.len(length(
            "the view's feature heights",
            self.feature_heights.len(),
        )?);
        for (feature_id, z) in &self.feature_heights {
            encode_str(enc, "a feature's id", feature_id)?;
            enc.i32(*z);
        }
        // What the seat holds only unconfirmed looks of (M8's `rumour0`).
        enc.len(length(
            "the view's unconfirmed looks",
            self.unconfirmed.len(),
        )?);
        for what in &self.unconfirmed {
            encode_sighted(enc, what)?;
        }
        Ok(())
    }
}

/// What was sighted: its tag, then its key.
fn encode_sighted(enc: &mut Enc, what: &Sighted) -> Result<(), HashError> {
    enc.u8(what.tag());
    match what {
        Sighted::Beacon(beacon_id) => encode_str(enc, "a sighted beacon's id", beacon_id)?,
        Sighted::Commander(seat) => enc.u8(seat.raw()),
    }
    Ok(())
}

/// Two handles in ascending order, by reference.
fn sorted_pair<'a>(one: &'a str, other: &'a str) -> (&'a str, &'a str) {
    if one <= other {
        (one, other)
    } else {
        (other, one)
    }
}

/// One length-prefixed UTF-8 string.
///
/// The prefix is converted, never saturated: a string or a list past
/// `u32::MAX` has no encoding and is refused as [`HashError::TooLong`] rather
/// than given the length of a different one ([`crate::hash`]'s
/// [`HashError`] says why it cannot happen in a game and why it is still
/// converted). Until S2 it saturated; no real view reached it, so no encoding
/// moved.
fn encode_str(enc: &mut Enc, what: &'static str, text: &str) -> Result<(), HashError> {
    let bytes = text.as_bytes();
    enc.len(length(what, bytes.len())?);
    enc.bytes(bytes);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        FeatureKind, KnownBeacon, KnownFeature, Ownership, Scope, ScopeError, Sighted, Sighting,
    };
    use core::num::NonZeroU32;
    use pharmakos_proto::gp::v1::beacon_filter::{MandateKind, Side};
    use pharmakos_proto::gp::v1::by_richness::Richness;
    use pharmakos_proto::gp::v1::{Licence, Voxel};
    use pharmakos_sim::encoding::Enc;
    use pharmakos_sim::knowledge::SeatEconomy;
    use pharmakos_sim::tables::SeatId;

    fn beacon(id: &str) -> KnownBeacon {
        KnownBeacon {
            beacon_id: id.to_owned(),
            owner: SeatId::new(0),
            side: Ownership::Own,
            mandate: MandateKind::Build,
            tags: Vec::new(),
            at: Voxel { x: 1, y: 2, z: 3 },
            is_core: false,
        }
    }

    fn digest(scope: &Scope) -> u64 {
        let mut enc = Enc::with_capacity(64);
        scope
            .encode(&mut enc)
            .unwrap_or_else(|error| panic!("a test view always encodes: {error}"));
        enc.finish()
    }

    #[test]
    fn the_insertion_order_does_not_reach_the_bytes() {
        let economy = SeatEconomy::default();
        let one = Scope::new(SeatId::new(0), economy)
            .with_beacon(beacon("b_01"))
            .with_beacon(beacon("b_02"));
        let other = Scope::new(SeatId::new(0), economy)
            .with_beacon(beacon("b_02"))
            .with_beacon(beacon("b_01"));
        assert_eq!(digest(&one), digest(&other));
    }

    /// A feature's height is of a feature the view holds, is hashed, and is
    /// kept once, whatever order the heights are said in (M7's `sense2b`).
    #[test]
    fn a_features_height_is_of_a_feature_the_view_holds_and_is_hashed() {
        let feature = |id: &str| KnownFeature {
            feature_id: id.to_owned(),
            kind: FeatureKind::Vent,
            grade: Richness::Rich,
            x: 1,
            y: 2,
            live: true,
            covered_by: None,
        };
        let bare = Scope::new(SeatId::new(0), SeatEconomy::default())
            .with_feature(feature("vent_1_2"))
            .with_feature(feature("vent_3_4"));
        assert_eq!(bare.feature_height("vent_1_2"), None);
        let unknown = ScopeError::UnknownFeature("vent_5_6".to_owned());
        assert!(unknown.to_string().contains("`vent_5_6`"));
        assert_eq!(
            bare.clone().with_feature_height("vent_5_6", 40),
            Err(unknown)
        );
        let said = |heights: &[(&str, i32)]| {
            let mut scope = bare.clone();
            for (id, z) in heights {
                scope.set_feature_height(id, *z).expect("a known feature");
            }
            scope
        };
        let one = said(&[("vent_1_2", 40), ("vent_3_4", 41)]);
        assert_eq!(one, said(&[("vent_3_4", 41), ("vent_1_2", 40)]));
        assert_eq!(
            one,
            said(&[("vent_1_2", 7), ("vent_3_4", 41), ("vent_1_2", 40)])
        );
        assert_eq!(one.feature_height("vent_1_2"), Some(40));
        assert_ne!(digest(&one), digest(&bare));
        assert_ne!(
            digest(&one),
            digest(&said(&[("vent_1_2", 41), ("vent_3_4", 40)]))
        );
    }

    #[test]
    fn a_repeated_id_replaces_rather_than_joins() {
        let mut scope = Scope::new(SeatId::new(0), SeatEconomy::default());
        scope.push_beacon(beacon("b_01"));
        let mut second = beacon("b_01");
        second.is_core = true;
        scope.push_beacon(second);
        assert_eq!(scope.beacons().len(), 1);
        assert_eq!(scope.beacon("b_01").map(|found| found.is_core), Some(true));
    }

    #[test]
    fn the_view_writes_the_filter_enum_s_own_numbers() {
        // Holding ownership in a type of this crate's own must not move a single
        // `report_hash`, and this is what proves it: the bytes are the numbers
        // `gp.v1.BeaconFilter.Side` uses for the same two words.
        assert_eq!(Ownership::Own.as_i32(), i32::from(Side::Own));
        assert_eq!(Ownership::EnemyKnown.as_i32(), i32::from(Side::EnemyKnown));
    }

    #[test]
    fn an_enemy_beacon_is_never_counted_among_the_seat_s_own() {
        let mut enemy = beacon("e_01");
        enemy.side = Ownership::EnemyKnown;
        let scope = Scope::new(SeatId::new(0), SeatEconomy::default())
            .with_beacon(beacon("b_01"))
            .with_beacon(enemy);
        let own: Vec<&str> = scope
            .own_beacons()
            .map(|found| found.beacon_id.as_str())
            .collect();
        assert_eq!(own, ["b_01"]);
    }

    fn feature(id: &str, covered_by: Option<&str>) -> KnownFeature {
        KnownFeature {
            feature_id: id.to_owned(),
            kind: FeatureKind::Vent,
            grade: Richness::Standard,
            x: 10,
            y: 20,
            live: true,
            covered_by: covered_by.map(str::to_owned),
        }
    }

    #[test]
    fn the_feature_order_does_not_reach_the_bytes() {
        let economy = SeatEconomy::default();
        let one = Scope::new(SeatId::new(0), economy)
            .with_feature(feature("vent_10_20", None))
            .with_feature(feature("seam_30_40", None));
        let other = Scope::new(SeatId::new(0), economy)
            .with_feature(feature("seam_30_40", None))
            .with_feature(feature("vent_10_20", None));
        assert_eq!(digest(&one), digest(&other));
        assert_eq!(
            one.features()
                .iter()
                .map(|found| found.feature_id.as_str())
                .collect::<Vec<_>>(),
            ["seam_30_40", "vent_10_20"]
        );
    }

    #[test]
    fn every_part_of_the_s1_view_moves_the_bytes() {
        let economy = SeatEconomy::default();
        let base = Scope::new(SeatId::new(0), economy);
        let with_feature = base.clone().with_feature(feature("vent_10_20", None));
        let covered = base
            .clone()
            .with_feature(feature("vent_10_20", Some("b_01")));
        let at_origin = base.clone().with_commander(Voxel { x: 0, y: 0, z: 0 });
        let elsewhere = base.clone().with_commander(Voxel { x: 0, y: 0, z: 1 });
        let all = [
            digest(&base),
            digest(&with_feature),
            digest(&covered),
            digest(&at_origin),
            digest(&elsewhere),
        ];
        for (index, one) in all.iter().enumerate() {
            for other in all.iter().skip(index.saturating_add(1)) {
                assert_ne!(one, other, "two different views share bytes");
            }
        }
    }

    fn sighting(what: Sighted, age_ms: u32) -> Sighting {
        Sighting {
            what,
            at: Voxel { x: 5, y: 6, z: 7 },
            age_ms,
        }
    }

    #[test]
    fn every_part_of_a_sighting_moves_the_bytes_and_its_order_does_not() {
        let economy = SeatEconomy::default();
        let base = Scope::new(SeatId::new(0), economy);
        let beacon = || sighting(Sighted::Beacon("e_01".to_owned()), 10);
        let commander = || sighting(Sighted::Commander(SeatId::new(1)), 10);
        let one = base
            .clone()
            .with_sighting(beacon())
            .with_sighting(commander());
        let other = base
            .clone()
            .with_sighting(commander())
            .with_sighting(beacon());
        assert_eq!(digest(&one), digest(&other));
        let mut moved = beacon();
        moved.at.z = 8;
        let older = sighting(Sighted::Beacon("e_01".to_owned()), 11);
        let all = [
            digest(&base),
            digest(&base.clone().with_sighting(beacon())),
            digest(&base.clone().with_sighting(commander())),
            digest(&base.clone().with_sighting(moved)),
            digest(&base.clone().with_sighting(older)),
            digest(&one),
        ];
        for (index, first) in all.iter().enumerate() {
            for second in all.iter().skip(index.saturating_add(1)) {
                assert_ne!(first, second, "two different views share bytes");
            }
        }
    }

    #[test]
    fn a_second_sighting_of_one_thing_keeps_the_freshest() {
        let fresh_last = Scope::new(SeatId::new(0), SeatEconomy::default())
            .with_sighting(sighting(Sighted::Beacon("e_01".to_owned()), 900))
            .with_sighting(sighting(Sighted::Beacon("e_01".to_owned()), 0));
        let fresh_first = Scope::new(SeatId::new(0), SeatEconomy::default())
            .with_sighting(sighting(Sighted::Beacon("e_01".to_owned()), 0))
            .with_sighting(sighting(Sighted::Beacon("e_01".to_owned()), 900));
        assert_eq!(
            fresh_last, fresh_first,
            "the order of arrival does not matter"
        );
        let scope = fresh_last
            .with_sighting(sighting(Sighted::Commander(SeatId::new(2)), 40))
            .with_sighting(sighting(Sighted::Commander(SeatId::new(0)), 1));
        assert_eq!(scope.sightings().len(), 3);
        assert_eq!(
            scope.beacon_sighting("e_01").map(|found| found.age_ms),
            Some(0)
        );
        assert!(scope.beacon_sighting("e_0").is_none());
        assert_eq!(scope.commander_sightings().count(), 1);
        assert!(
            scope
                .commander_sightings()
                .all(|seen| seen.what != Sighted::Commander(SeatId::new(0))),
            "the seat's own commander is never an enemy sighting"
        );
    }

    #[test]
    fn a_feature_id_is_matched_exactly() {
        let scope = Scope::new(SeatId::new(0), SeatEconomy::default())
            .with_feature(feature("vent_10_20", None));
        assert!(scope.feature("vent_10_20").is_some());
        assert!(scope.feature("vent_10_2").is_none());
        assert!(scope.feature("VENT_10_20").is_none());
    }

    #[test]
    fn the_kind_writes_the_map_summary_s_own_numbers() {
        use pharmakos_proto::gp::api::v1::map_feature::Kind;
        assert_eq!(FeatureKind::Vent.as_i32(), i32::from(Kind::Vent));
        assert_eq!(FeatureKind::Seam.as_i32(), i32::from(Kind::Seam));
    }

    #[test]
    fn a_licence_set_is_ordered_unique_and_refuses_the_sentinel() {
        let mut scope = Scope::new(SeatId::new(0), SeatEconomy::default());
        assert!(!scope.holds(Licence::ResonanceSpire));
        assert_eq!(
            scope.grant_licence(Licence::Unspecified),
            Err(ScopeError::UnspecifiedLicence)
        );
        assert!(
            scope.licences().is_empty(),
            "a refused licence joins nothing"
        );
        assert_eq!(scope.grant_licence(Licence::ResonanceSpire), Ok(()));
        assert_eq!(scope.grant_licence(Licence::ResonanceSpire), Ok(()));
        assert_eq!(scope.licences(), [Licence::ResonanceSpire]);
        assert!(scope.holds(Licence::ResonanceSpire));
    }

    #[test]
    fn a_per_beacon_fact_needs_one_of_the_seat_s_own_beacons() {
        let mut enemy = beacon("e_01");
        enemy.side = Ownership::EnemyKnown;
        let mut scope = Scope::new(SeatId::new(0), SeatEconomy::default())
            .with_beacon(beacon("b_01"))
            .with_beacon(enemy);
        let radius = NonZeroU32::MIN.saturating_add(35);
        assert_eq!(
            scope.set_sphere_radius("b_09", radius),
            Err(ScopeError::UnknownBeacon("b_09".to_owned()))
        );
        assert_eq!(
            scope.set_sphere_radius("e_01", radius),
            Err(ScopeError::NotOwnBeacon("e_01".to_owned()))
        );
        assert_eq!(
            scope.set_spire("b_09"),
            Err(ScopeError::UnknownBeacon("b_09".to_owned()))
        );
        assert_eq!(
            scope.set_spire("e_01"),
            Err(ScopeError::NotOwnBeacon("e_01".to_owned()))
        );
        assert!(scope.sphere_radii().is_empty() && scope.spires().is_empty());
        assert_eq!(scope.sphere_radius("b_01"), None, "the base radius");
        assert_eq!(scope.set_sphere_radius("b_01", NonZeroU32::MIN), Ok(()));
        assert_eq!(scope.set_sphere_radius("b_01", radius), Ok(()));
        assert_eq!(
            scope.sphere_radius("b_01"),
            Some(radius),
            "the last set wins"
        );
        assert_eq!(scope.sphere_radii().len(), 1);
        assert!(!scope.spire_at("b_01"));
        assert_eq!(scope.set_spire("b_01"), Ok(()));
        assert_eq!(scope.set_spire("b_01"), Ok(()));
        assert!(scope.spire_at("b_01"));
        assert_eq!(scope.spires(), ["b_01"]);
    }

    #[test]
    fn every_part_of_the_s3_view_moves_the_bytes_and_its_order_does_not() {
        let base = Scope::new(SeatId::new(0), SeatEconomy::default())
            .with_beacon(beacon("b_01"))
            .with_beacon(beacon("b_02"));
        let grown = NonZeroU32::MIN.saturating_add(35);
        let built = |scope: Result<Scope, ScopeError>| -> Scope {
            scope.unwrap_or_else(|error| panic!("a test fact joins its view: {error}"))
        };
        let one = built(
            built(base.clone().with_sphere_radius("b_01", grown)).with_sphere_radius("b_02", grown),
        );
        let other = built(
            built(base.clone().with_sphere_radius("b_02", grown)).with_sphere_radius("b_01", grown),
        );
        assert_eq!(digest(&one), digest(&other));
        let spires_one = built(built(base.clone().with_spire("b_01")).with_spire("b_02"));
        let spires_other = built(built(base.clone().with_spire("b_02")).with_spire("b_01"));
        assert_eq!(digest(&spires_one), digest(&spires_other));
        let all = [
            digest(&base),
            digest(&built(base.clone().with_licence(Licence::ResonanceSpire))),
            digest(&built(base.clone().with_sphere_radius("b_01", grown))),
            digest(&built(
                base.clone().with_sphere_radius("b_01", NonZeroU32::MIN),
            )),
            digest(&built(base.clone().with_sphere_radius("b_02", grown))),
            digest(&built(base.clone().with_spire("b_01"))),
            digest(&built(base.clone().with_spire("b_02"))),
            digest(&one),
            digest(&spires_one),
        ];
        for (index, first) in all.iter().enumerate() {
            for second in all.iter().skip(index.saturating_add(1)) {
                assert_ne!(first, second, "two different views share bytes");
            }
        }
    }

    #[test]
    fn a_beacon_id_is_matched_exactly() {
        let scope = Scope::new(SeatId::new(0), SeatEconomy::default()).with_beacon(beacon("b_01"));
        assert!(scope.beacon("b_01").is_some());
        assert!(scope.beacon("b_0").is_none());
        assert!(scope.beacon("B_01").is_none());
        assert!(scope.beacon("b_01 ").is_none());
    }
}
