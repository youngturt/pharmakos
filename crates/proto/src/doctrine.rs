// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The doctrine's one check (`gp.v1.Doctrine`; decisions-log item 290 (1);
//! S4's plan, section 8.4): every rule `proto/gp/v1/doctrine.proto` states,
//! checked in one place, which the built-in operator, the library's reader
//! and the gateway, which lists the library's doctrines, all call, so a
//! doctrine the gateway lists is one the operator plays and the other way
//! round. [`card_name`] is a card's name as a player is shown it, in the
//! doctrine's words and the wizard's "why" alike.
//!
//! [`check`] reads a decoded message into a [`Checked`] doctrine, a list of
//! [`Entry`]s whose readings, plays and grades are closed enums, or refuses
//! it with a [`DoctrineError`] naming the card ([`Place`]). Never a panic and
//! never a default in a missing field's place: the proto's header says unset
//! is an error. The bounds are checked before anything is walked or kept.
//!
//! Only [`check`] makes a [`Checked`], whose fields are private, so a
//! doctrine no check took cannot be played; and the types hold what the
//! check holds: a card outside a pool that names a chooser carries one
//! ([`Lone`]), and a pool's card carries none and is one of the plays that
//! offer candidates ([`Goal`]).
//!
//! # The rules beyond the fields' own
//!
//! - **One of each engine play**: at most one card of each of
//!   `raise_spire`, `raise_sensor_spire`, `raise_sentry`, `vouch`, `network`,
//!   `arm_guns`, `underwrite` and `strip_sentry`, one `raise_house` card a
//!   line, one `scan` card at the core or the benches and one at the Stakes
//!   in doubt, since the engine raises one Spire of each kind and one Sentry
//!   at the core, writes one network, arms the guns there once, pledges there
//!   once, countersigns once a round, clears doubt once a round, strips one
//!   Sentry a round and raises one House a line (M5's `study3`, M6's `tamp3`,
//!   M7's `sense3-spire`). A second would be a card that never acts
//!   ([`DoctrineError::Twice`]).
//! - **Only plays that offer candidates stand in a pool**: those ten offer
//!   none to rank ([`DoctrineError::NotInAPool`]).
//! - **Each play takes its own sites**: `raise_house` the core or the
//!   quietest vouched Stake, `scan` the core, every bench or the Stakes in
//!   doubt, and every other play that names a site the core
//!   ([`DoctrineError::SiteOff`]).
//! - **A machine's rotes never fall in grade**, and list no rote twice: a
//!   grade may be listed again, its later rote one that names an alg, which
//!   is installed once the seat holds it ([`rote_at`]; M5's `study3`).
//! - **A vouch is written in the Sentry's visit** to the core, beside the
//!   rote installed there, so a doctrine that vouches raises a Sentry
//!   ([`DoctrineError::VouchWithoutSentry`]) whose card reads `always` or
//!   reads as the vouch's does ([`DoctrineError::VouchReadsApart`]) and whose
//!   rote at the vouched grade is one other than [`BASIC_SENTRY_ROTE`]
//!   ([`DoctrineError::VouchUncarried`]). Each refuses a vouch that could
//!   never be written.
//! - **[`BASIC_SENTRY_ROTE`] only first**: a Sentry lists it, if at all, as
//!   its first rote, since it is what every Sentry runs until another is
//!   installed; listed above another it could never be installed
//!   ([`DoctrineError::SentryRotes`]). A gun's basic rote ([`Gun::basic`])
//!   likewise ([`DoctrineError::GunRotes`]).
//! - **Each kind of gun once** in the `arm_guns` card (decisions-log item
//!   299; [`DoctrineError::GunRotes`]).
//! - **A switched-off card** (`off`, M4's `stew0`) is checked whole and
//!   played by no rule: it joins none of the rules above, which read the
//!   cards that play; a pool whose every card is off plays nothing; and a
//!   doctrine plays at least one card ([`DoctrineError::NothingPlays`]).
//!   [`Checked::cards`] holds the cards that play and [`Checked::listed`]
//!   every card, so the words say a switched-off card in its place.

use crate::gp::v1::{
    self as gp, int_compare, situation_reading, steward_card, steward_play, steward_pool,
};

/// The most cards a doctrine holds, every card counted: a pool's own card
/// and each card in it.
///
/// Settled at 16 by the owner at M2's close (decisions-log item 297 (3)), and
/// raised to 32 by the owner on 2026-12-12 (decisions-log items 330 (11) and
/// 331), so a player who starts from a shipped doctrine has room to add cards.
pub const MAX_STEWARD_CARDS: usize = 32;

/// The longest label a card may carry, in characters.
pub const MAX_LABEL_CHARS: usize = 120;

/// The longest title, in characters.
pub const MAX_TITLE_CHARS: usize = 64;

/// The longest note, in characters.
pub const MAX_NOTE_CHARS: usize = 2_000;

/// The schema major a doctrine is read at.
pub const DOCTRINE_MAJOR: u32 = 1;

/// The latest schema minor this build reads.
pub const DOCTRINE_MINOR: u32 = 0;

/// The rote every Sentry runs until another is installed (holdfast.md
/// section 3): a doctrine's Sentry never installs it, and a vouch needs a
/// rote other than it to ride with.
pub const BASIC_SENTRY_ROTE: &str = "sentry.basic";

/// The most rotes one machine's list holds: a rote for each of the three
/// grades, and at each a further rote for each of the four algs of the
/// judgement line that a later rote may wait on (M5's `study3`;
/// `docs/design/study.md`, section 3.1). The list's size is the bound on the
/// rows a doctrine's play may write; a fifth rote at one grade could only
/// wait on an alg the line does not hold.
pub const MAX_GRADE_ROTES: usize = 3 * 5;

/// A doctrine, checked: what [`check`] answers, and only [`check`] makes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Checked {
    id: String,
    title: String,
    note: String,
    /// The cards that play: a switched-off card left out, and a pool's
    /// switched-off cards left out of it.
    cards: Vec<Entry>,
    /// Every card, in list order, a switched-off one included.
    listed: Vec<Entry>,
    /// The places of the switched-off cards, in list order.
    off: Vec<Place>,
}

impl Checked {
    /// Its id, a library name ([`crate::library`]).
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Its title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Its note.
    #[must_use]
    pub fn note(&self) -> &str {
        &self.note
    }

    /// The cards that play, in list order: a switched-off card is left out,
    /// and so is a pool that plays nothing.
    #[must_use]
    pub fn cards(&self) -> &[Entry] {
        &self.cards
    }

    /// Every card, in list order, a switched-off one included: what the
    /// doctrine's words say, each card in its place.
    #[must_use]
    pub fn listed(&self) -> &[Entry] {
        &self.listed
    }

    /// Whether the card at `place` is switched off: a pool's card is off
    /// when it is, not when its pool is.
    #[must_use]
    pub fn is_off(&self, place: Place) -> bool {
        self.off.contains(&place)
    }

    /// Its id, title, note and the cards that play, for a mind that keeps
    /// them as its own.
    #[must_use]
    pub fn into_parts(self) -> (String, String, String, Vec<Entry>) {
        (self.id, self.title, self.note, self.cards)
    }
}

/// Where a card stands: its place in the doctrine from 1, and inside a pool
/// its place in the pool from 1 too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place {
    /// The card's place, or its pool's, from 1.
    pub card: usize,
    /// Inside a pool, the card's place in the pool, from 1.
    pub member: Option<usize>,
}

impl core::fmt::Display for Place {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.member {
            Some(member) => write!(formatter, "{}.{member}", self.card),
            None => write!(formatter, "{}", self.card),
        }
    }
}

/// A card as a player is shown it: its place, then its label in quote marks,
/// when it has one (`2.3, "cover seams"`). The label's own quote marks and
/// backslashes are escaped inside them (`\"`, `\\`), so one label never reads
/// as two, and it is escaped by the one rule besides
/// ([`crate::json::grammar::escaped`]). Every sentence of
/// `gp.api.v1.DoctrineSummary.cards` leads with it, and
/// `InstantiateTemplateResponse.why_card` is it, so the two always agree.
#[must_use]
pub fn card_name(place: Place, label: &str) -> crate::json::grammar::Said {
    let at = match place.member {
        Some(member) => crate::said!("{}.{}", place.card, member),
        None => crate::json::grammar::Said::from(place.card),
    };
    if label.is_empty() {
        return at;
    }
    let mut inside = String::with_capacity(label.len());
    for character in label.chars() {
        if matches!(character, '"' | '\\') {
            inside.push('\\');
        }
        inside.push(character);
    }
    crate::said!("{}, \"{}\"", at, crate::json::grammar::escaped(&inside))
}

/// One card of the list: a play, or a pool of plays.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Entry {
    /// One card and its play.
    Play(Card),
    /// A pool: its own card's place, label and reading, its order and its
    /// cards.
    Pool {
        /// The pool's own card.
        place: Place,
        /// Its label.
        label: String,
        /// Its reading: when false, none of its cards is read.
        when: Reading,
        /// How it ranks its cards' candidates.
        order: PoolOrder,
        /// Its cards, each a play that offers candidates.
        cards: Vec<Member>,
    },
}

/// One card that plays, outside a pool.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Card {
    /// Where it stands.
    pub place: Place,
    /// Its label, perhaps empty.
    pub label: String,
    /// When it acts.
    pub when: Reading,
    /// What it does.
    pub play: Play,
}

/// One card of a pool: a play that offers candidates, ranked by the pool's
/// order.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Member {
    /// Where it stands.
    pub place: Place,
    /// Its label, perhaps empty.
    pub label: String,
    /// When it acts.
    pub when: Reading,
    /// What it offers.
    pub goal: Goal,
}

/// What a card reads (`gp.v1.SituationReading`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reading {
    /// Always true.
    Always,
    /// The core is threatened by an enemy the seat sees.
    ThreatAtCore,
    /// What the seat knows of its enemies' beacons is stale or missing.
    SightingsStale,
    /// The seat holds this licence: a Spire's, or an alg or a part of a
    /// line of study (M5's `study3`).
    Holds(Licence),
    /// The treasury, in whole $.
    Treasury(Compare),
    /// Supply less draw, in whole kW.
    KwHeadroom(Compare),
    /// The round about to be played.
    Round(Compare),
    /// A Proving House of the seat's on this line stands or is going up
    /// (M5's `study3`).
    HouseStands(Line),
    /// The last Push's own fire: the times the seat's guns opened fire on
    /// its own units and the assets of its own its blasts held, added (M5's
    /// `study3`).
    OwnFire(Compare),
    /// A Stake of the seat's own is in doubt (M6's `tamp3`).
    StakeInDoubt,
}

/// A licence a card may read (`gp.v1.Licence`): every value the schema
/// names.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Licence {
    /// The Resonance Spire.
    ResonanceSpire,
    /// The judgement line's arming.
    Arming,
    /// The judgement line's clear line.
    ClearLine,
    /// The judgement line's clear blast.
    ClearBlast,
    /// The judgement line's target choice.
    TargetChoice,
    /// The kin line's kin tag, a part.
    KinTag,
    /// The kin line's kin on the network, a part.
    KinNetwork,
    /// The Sensor Spire (M7).
    SensorSpire,
    /// The Radio Mast (M8).
    RadioMast,
}

impl Licence {
    /// Every licence, in the schema's order.
    pub const ALL: [Licence; 9] = [
        Licence::ResonanceSpire,
        Licence::Arming,
        Licence::ClearLine,
        Licence::ClearBlast,
        Licence::TargetChoice,
        Licence::KinTag,
        Licence::KinNetwork,
        Licence::SensorSpire,
        Licence::RadioMast,
    ];

    /// The `gp.v1.Licence` value.
    #[must_use]
    pub const fn wire(self) -> gp::Licence {
        match self {
            Licence::ResonanceSpire => gp::Licence::ResonanceSpire,
            Licence::Arming => gp::Licence::Arming,
            Licence::ClearLine => gp::Licence::ClearLine,
            Licence::ClearBlast => gp::Licence::ClearBlast,
            Licence::TargetChoice => gp::Licence::TargetChoice,
            Licence::KinTag => gp::Licence::KinTag,
            Licence::KinNetwork => gp::Licence::KinNetwork,
            Licence::SensorSpire => gp::Licence::SensorSpire,
            Licence::RadioMast => gp::Licence::RadioMast,
        }
    }

    /// The licence a `gp.v1.Licence` value names, or `None` for the unset
    /// zero.
    #[must_use]
    pub const fn of_wire(licence: gp::Licence) -> Option<Licence> {
        match licence {
            gp::Licence::ResonanceSpire => Some(Licence::ResonanceSpire),
            gp::Licence::Arming => Some(Licence::Arming),
            gp::Licence::ClearLine => Some(Licence::ClearLine),
            gp::Licence::ClearBlast => Some(Licence::ClearBlast),
            gp::Licence::TargetChoice => Some(Licence::TargetChoice),
            gp::Licence::KinTag => Some(Licence::KinTag),
            gp::Licence::KinNetwork => Some(Licence::KinNetwork),
            gp::Licence::SensorSpire => Some(Licence::SensorSpire),
            gp::Licence::RadioMast => Some(Licence::RadioMast),
            gp::Licence::Unspecified => None,
        }
    }
}

/// A line of study (`gp.v1.BuildTarget.Line`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Line {
    /// The judgement line.
    Judgement,
    /// The kin line.
    Kin,
}

impl Line {
    /// Its name on the wire and in a Build target, lower case as the
    /// gateway's JSON-RPC answers spell it: `judgement`, `kin`.
    #[must_use]
    pub const fn wire_name(self) -> &'static str {
        match self {
            Line::Judgement => "judgement",
            Line::Kin => "kin",
        }
    }

    /// Its name as a playbook's canonical proto JSON spells it:
    /// `JUDGEMENT`, `KIN`.
    #[must_use]
    pub const fn proto_name(self) -> &'static str {
        match self {
            Line::Judgement => "JUDGEMENT",
            Line::Kin => "KIN",
        }
    }
}

/// Where a `raise_house` card raises its House.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HouseSite {
    /// At the core.
    Core,
    /// At the quietest Stake a House may be raised at.
    QuietestVouched,
}

/// Where a `scan` card scans.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScanSite {
    /// The core, while a bench stands there.
    Core,
    /// Every Stake where a bench stands.
    Benches,
    /// Every Stake in doubt that the round's route passes (M6's `tamp3`).
    Doubted,
}

/// A comparison with a whole number, as `gp.v1.IntCompare` reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Compare {
    /// The comparison.
    pub op: Op,
    /// The card's number.
    pub value: i64,
}

/// A comparison's operator (`gp.v1.IntCompare.Op`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    /// Less than.
    Lt,
    /// At most.
    Le,
    /// Equal.
    Eq,
    /// Not equal.
    Ne,
    /// At least.
    Ge,
    /// More than.
    Gt,
}

impl Compare {
    /// Whether `left` compares so with the card's number. Wide, so that a
    /// figure the seat is told, a difference of two `i64`s included, is
    /// compared whole and never falls back to an answer.
    #[must_use]
    pub fn holds(self, left: i128) -> bool {
        let right = i128::from(self.value);
        match self.op {
            Op::Lt => left < right,
            Op::Le => left <= right,
            Op::Eq => left == right,
            Op::Ne => left != right,
            Op::Ge => left >= right,
            Op::Gt => left > right,
        }
    }
}

/// A card's play outside a pool (`gp.v1.StewardPlay`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Play {
    /// Queue this Spire at the core.
    Spire(SpireKind),
    /// A play that offers candidates, of which the card funds one.
    Lone(Lone),
    /// Raise the Sentry at the core, with the rote for each grade, lowest
    /// first.
    Sentry(Vec<(Grade, String)>),
    /// Vouch for the core by hand.
    Vouch,
    /// The core and its partner on the roll, joined by cable.
    Network,
    /// Install on the guns at the core the rote each kind runs at each
    /// grade, lowest first (decisions-log item 299): one entry a kind, in
    /// the doctrine's order.
    Guns(Vec<(Gun, Vec<(Grade, String)>)>),
    /// Underwrite the core once a hand has vouched it (M4, surety).
    Underwrite,
    /// Raise a Proving House on a line at a site (M5's `study3`).
    House {
        /// Where.
        site: HouseSite,
        /// The line it studies.
        line: Line,
    },
    /// Scan Stakes: where a bench stands (M5's `study3`), or in doubt (M6's
    /// `tamp3`).
    Scan(ScanSite),
    /// Strip an enemy Sentry the seat knows of, an outpost's before a
    /// core's (M6's `tamp3`).
    StripSentry,
}

/// Which Spire a card queues at the core: `raise_spire`'s or
/// `raise_sensor_spire`'s (M7's `sense3-spire`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum SpireKind {
    /// The Resonance Spire.
    Resonance,
    /// The Sensor Spire.
    Sensor,
}

impl SpireKind {
    /// Every kind, in the order the schema lists their plays.
    pub const ALL: [SpireKind; 2] = [SpireKind::Resonance, SpireKind::Sensor];

    /// The licence a seat queues it by.
    #[must_use]
    pub const fn licence(self) -> Licence {
        match self {
            SpireKind::Resonance => Licence::ResonanceSpire,
            SpireKind::Sensor => Licence::SensorSpire,
        }
    }

    /// Its blueprint, as a `queue_structure` row names it and the view spells
    /// the structure's subtype.
    #[must_use]
    pub const fn blueprint(self) -> &'static str {
        match self {
            SpireKind::Resonance => "resonance_spire",
            SpireKind::Sensor => "sensor_spire",
        }
    }
}

/// A kind of gun with no arc that a doctrine arms (`gp.v1.StewardPlay.GunRotes`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Gun {
    /// The autocannon.
    Autocannon,
    /// The mortar.
    Mortar,
    /// The core's own gun.
    Core,
}

impl Gun {
    /// Every kind, in the order the schema lists them.
    pub const ALL: [Gun; 3] = [Gun::Autocannon, Gun::Mortar, Gun::Core];

    /// The machine, as `gp.v1.Rote.machine` spells it.
    #[must_use]
    pub const fn machine(self) -> &'static str {
        match self {
            Gun::Autocannon => "autocannon",
            Gun::Mortar => "mortar",
            Gun::Core => "core",
        }
    }

    /// The rote this kind runs until another is installed: never installed
    /// by a doctrine, so listed, if at all, only first.
    #[must_use]
    pub const fn basic(self) -> &'static str {
        match self {
            Gun::Autocannon => "autocannon.basic",
            Gun::Mortar => "mortar.basic",
            Gun::Core => "core.basic",
        }
    }

    /// The kind `machine` spells, or `None` for any other machine, the
    /// Sentry's among them.
    #[must_use]
    pub fn of_machine(machine: &str) -> Option<Gun> {
        Gun::ALL.into_iter().find(|gun| gun.machine() == machine)
    }
}

/// A play that offers candidates, on a card outside a pool: the four
/// feature plays with the chooser the card names, which the schema requires
/// there; the guard post, the Survey post and the raid with none, since the
/// schema gives them none (each funds the best of its candidates by worth
/// over time, `gp.v1.StewardPlay`'s words).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lone {
    /// A Defend post beside the core.
    Guard,
    /// A Survey post beside the core.
    Survey,
    /// A raid on a fresh target, or the place last seen.
    Raid,
    /// Cover a seam, chosen so.
    CoverSeam(Choose),
    /// Cover a vent, chosen so.
    CoverVent(Choose),
    /// Tap a covered vent, chosen so.
    Tap(Choose),
    /// A stepping stone, chosen so.
    Stone(Choose),
}

impl Lone {
    /// What it offers.
    #[must_use]
    pub const fn goal(self) -> Goal {
        match self {
            Lone::Guard => Goal::Guard,
            Lone::Survey => Goal::Survey,
            Lone::Raid => Goal::Raid,
            Lone::CoverSeam(_) => Goal::CoverSeam,
            Lone::CoverVent(_) => Goal::CoverVent,
            Lone::Tap(_) => Goal::Tap,
            Lone::Stone(_) => Goal::Stone,
        }
    }
}

/// A play that offers candidates to rank, the only kind a pool holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Goal {
    /// A Defend post beside the core.
    Guard,
    /// A Survey post beside the core.
    Survey,
    /// A raid on a fresh target, or the place last seen.
    Raid,
    /// Cover a seam.
    CoverSeam,
    /// Cover a vent.
    CoverVent,
    /// Tap a covered vent.
    Tap,
    /// A stepping stone.
    Stone,
}

/// A chooser among one play's candidates (`gp.v1.StewardPlay.Chooser`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choose {
    /// The one the commander reaches soonest.
    Nearest,
    /// The richest; ties to the nearest.
    Richest,
    /// Worth over time.
    BestWorthForTime,
}

/// How a pool ranks (`gp.v1.StewardPool.Order`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PoolOrder {
    /// Worth over time.
    BestWorthForTime,
}

/// A grade of holdfast a Sentry's rote is chosen by
/// (`gp.v1.StewardPlay.GradeRote.Grade`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Grade {
    /// No grade pressed.
    Unkeyed,
    /// A vouch stands.
    Vouched,
    /// On the roll.
    Commissioned,
}

/// The rote `rotes` installs at `grade`: the last one listed at a grade at
/// or below it that `may` install, or none when there is none. `may` answers
/// whether the seat may install a rote, false for one that names an alg the
/// seat does not hold yet (M5's `study3`), so a grade listed twice runs its
/// first rote until the seat holds what its second names.
/// [`BASIC_SENTRY_ROTE`] is answered as listed; whether to install it is the
/// caller's.
#[must_use]
pub fn rote_at(
    rotes: &[(Grade, String)],
    grade: Grade,
    may: impl Fn(&str) -> bool,
) -> Option<&str> {
    rotes
        .iter()
        .rev()
        .filter(|(listed, _)| *listed <= grade)
        .map(|(_, rote)| rote.as_str())
        .find(|rote| may(rote))
}

/// Why a doctrine is refused. Each names the card it is about, where there is
/// one, by its [`Place`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DoctrineError {
    /// No `schema_version`, a major this build does not read, or a minor
    /// later than [`DOCTRINE_MINOR`].
    Version,
    /// The id is not a library name ([`crate::library::id_fault`]).
    Id,
    /// No title, one past [`MAX_TITLE_CHARS`], or one that is not one line
    /// (it holds a character of [`crate::json::grammar::HIDDEN`]).
    Title,
    /// A note past [`MAX_NOTE_CHARS`], or holding a character of
    /// [`crate::json::grammar::HIDDEN`] other than the line break.
    Note,
    /// No card.
    NoCard,
    /// Every card switched off, or in a pool whose every card is.
    NothingPlays,
    /// Past [`MAX_STEWARD_CARDS`] cards, every card counted, a pool's own
    /// card among them.
    TooManyCards,
    /// A label past [`MAX_LABEL_CHARS`], or one that is not one line.
    Label(Place),
    /// A card with no reading, or a reading with a field unset.
    Reading(Place),
    /// A card with no act.
    NoAct(Place),
    /// A card with a play whose oneof is unset.
    NoPlay(Place),
    /// A pool inside a pool.
    PoolInPool(Place),
    /// A pool with no card, or no order.
    Pool(Place),
    /// One of the engine's plays at the core in a pool, which offers no
    /// candidate to rank.
    NotInAPool(Place),
    /// A chooser missing outside a pool, or written inside one.
    Chooser(Place),
    /// A raid with no target.
    RaidTarget(Place),
    /// A play with no site.
    Site(Place),
    /// A Sentry with no rote or past [`MAX_GRADE_ROTES`], a grade unset or
    /// falling, a rote listed twice, a rote id that is not a library name,
    /// or [`BASIC_SENTRY_ROTE`] listed other than first.
    SentryRotes(Place),
    /// A second card of a play the engine plays once a round at the core.
    Twice(Place),
    /// An enum field holding a number the schema does not name: only a
    /// message built from bytes can, since the JSON reader refuses a name
    /// it does not know.
    UnknownValue(Place, i32),
    /// A `vouch` card in a doctrine with no `raise_sentry` card.
    VouchWithoutSentry(Place),
    /// A `vouch` card whose reading is not its Sentry card's, beside a
    /// Sentry card that does not read `always`: the vouch could be true in a
    /// round the Sentry, whose visit it rides in, is not raised.
    VouchReadsApart(Place),
    /// A `vouch` card beside a Sentry whose rote at the vouched grade is
    /// [`BASIC_SENTRY_ROTE`] or none: its visit installs nothing for the
    /// vouch to ride with.
    VouchUncarried(Place),
    /// An `arm_guns` card naming no gun, a machine that is not a gun with no
    /// arc ([`Gun`]), one kind twice, or a kind with no rote or past
    /// [`MAX_GRADE_ROTES`], a grade unset or falling, a rote listed twice, a
    /// rote id that is not a library name, or its basic rote listed other
    /// than first.
    GunRotes(Place),
    /// A play naming a site it does not take: `raise_house` takes the core
    /// or the quietest vouched Stake, `scan` the core, every bench or the
    /// Stakes in doubt, and
    /// every other play the core.
    SiteOff(Place),
    /// A `raise_house` card naming no line.
    HouseLine(Place),
}

impl core::fmt::Display for DoctrineError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Version => write!(
                formatter,
                "the doctrine has no schema version this build reads (major \
                 {DOCTRINE_MAJOR}, minor at most {DOCTRINE_MINOR})"
            ),
            Self::Id => write!(
                formatter,
                "the doctrine's id is not a name the library may hold: 1 to {} characters of \
                 a to z, 0 to 9, `.`, `_` and `-`, starting with a letter or a digit, not \
                 ending in `.`, and not a Windows device name",
                crate::library::MAX_ID_BYTES
            ),
            Self::Title => write!(
                formatter,
                "the doctrine needs a title of one line, at most {MAX_TITLE_CHARS} characters"
            ),
            Self::Note => write!(
                formatter,
                "the doctrine's note is past {MAX_NOTE_CHARS} characters, or holds a character \
                 that is hidden, reorders the text or breaks it other than a line break"
            ),
            Self::NoCard => write!(formatter, "the doctrine has no card"),
            Self::TooManyCards => write!(
                formatter,
                "the doctrine has more than {MAX_STEWARD_CARDS} cards"
            ),
            Self::Label(at) => write!(
                formatter,
                "card {at}'s label is not one line of at most {MAX_LABEL_CHARS} characters"
            ),
            Self::Reading(at) => write!(formatter, "card {at} has no reading, or one unfilled"),
            Self::NoAct(at) => write!(formatter, "card {at} has no play and no pool"),
            Self::NoPlay(at) => write!(formatter, "card {at}'s play names no play"),
            Self::PoolInPool(at) => write!(formatter, "card {at} is a pool inside a pool"),
            Self::Pool(at) => write!(formatter, "card {at}'s pool has no card or no order"),
            Self::NotInAPool(at) => write!(
                formatter,
                "card {at} plays at the core, which offers nothing for a pool to rank"
            ),
            Self::Chooser(at) => write!(
                formatter,
                "card {at} needs a chooser outside a pool and takes none inside one"
            ),
            Self::RaidTarget(at) => write!(formatter, "card {at}'s raid names no target"),
            Self::Site(at) => write!(formatter, "card {at}'s play names no site"),
            Self::SentryRotes(at) => write!(
                formatter,
                "card {at}'s Sentry needs a rote for at least one grade and at most \
                 {MAX_GRADE_ROTES}, the grades set and never falling, no rote twice, each rote \
                 a name the library may hold, and `{BASIC_SENTRY_ROTE}` only as the first"
            ),
            Self::NothingPlays => write!(
                formatter,
                "every card of the doctrine is switched off: a doctrine plays at least one"
            ),
            Self::Twice(at) => write!(
                formatter,
                "card {at} plays what an earlier card already plays once a round at the core"
            ),
            Self::UnknownValue(at, value) => write!(
                formatter,
                "card {at} holds {value}, which names no value of its field"
            ),
            Self::VouchWithoutSentry(at) => write!(
                formatter,
                "card {at} vouches for the core, which is written in the Sentry's visit, and \
                 the doctrine raises no Sentry"
            ),
            Self::VouchReadsApart(at) => write!(
                formatter,
                "card {at} vouches in rounds its Sentry's card may not raise the Sentry: the \
                 Sentry's card must read `always`, or as the vouch's does"
            ),
            Self::VouchUncarried(at) => write!(
                formatter,
                "card {at} vouches for the core, and the Sentry installs no rote other than \
                 `{BASIC_SENTRY_ROTE}` at the vouched grade for the vouch to ride with"
            ),
            Self::GunRotes(at) => write!(
                formatter,
                "card {at} arms guns: it needs at least one of `autocannon`, `mortar` and \
                 `core`, each at most once, each with a rote for at least one grade and at \
                 most {MAX_GRADE_ROTES}, the grades set and never falling, no rote twice, each \
                 rote a name the library may hold, and the gun's basic rote only as the first"
            ),
            Self::SiteOff(at) => write!(
                formatter,
                "card {at} names a site its play does not take: a House is raised at the core \
                 or the quietest vouched Stake, a scan is at the core, every bench or the \
                 Stakes in doubt, and \
                 every other play is at the core"
            ),
            Self::HouseLine(at) => write!(
                formatter,
                "card {at} raises a Proving House and names no line for it to study"
            ),
        }
    }
}

impl std::error::Error for DoctrineError {}

// Its words are the engine's: places, numbers and this crate's own names,
// never a label or any other text read from the doctrine (S4's `seat1`: the
// gateway says why a recorded doctrine is refused).
impl crate::json::grammar::EngineWords for DoctrineError {}
impl crate::json::grammar::door::EngineSeal for DoctrineError {}

/// Check `doctrine`.
///
/// # Errors
///
/// The first [`DoctrineError`] the doctrine holds: its bounds first, then its
/// header, then the cards in order, then the rules across cards.
pub fn check(doctrine: &gp::Doctrine) -> Result<Checked, DoctrineError> {
    // The bounds, before anything is walked or kept: a message is held whole
    // by its decoder, and nothing here keeps more of it than they allow.
    let mut counted = 0_usize;
    for card in &doctrine.cards {
        // Every card counts, a pool's own card with its cards, so an empty
        // pool is a card too and nothing below sizes past the bound.
        let more = match &card.act {
            Some(steward_card::Act::Pool(pool)) => pool.cards.len().saturating_add(1),
            Some(steward_card::Act::Play(_)) | None => 1,
        };
        counted = counted
            .checked_add(more)
            .ok_or(DoctrineError::TooManyCards)?;
        if counted > MAX_STEWARD_CARDS {
            return Err(DoctrineError::TooManyCards);
        }
    }
    if doctrine
        .schema_version
        .as_ref()
        .is_none_or(|version| version.major != DOCTRINE_MAJOR || version.minor > DOCTRINE_MINOR)
    {
        return Err(DoctrineError::Version);
    }
    if crate::library::id_fault(&doctrine.id).is_some() {
        return Err(DoctrineError::Id);
    }
    if doctrine.title.trim().is_empty() || !one_line(&doctrine.title, MAX_TITLE_CHARS) {
        return Err(DoctrineError::Title);
    }
    if !lines(&doctrine.note, MAX_NOTE_CHARS) {
        return Err(DoctrineError::Note);
    }
    if doctrine.cards.is_empty() {
        return Err(DoctrineError::NoCard);
    }
    let mut seen = Seen::default();
    let mut cards = Vec::with_capacity(doctrine.cards.len());
    let mut listed = Vec::with_capacity(doctrine.cards.len());
    let mut off = Vec::new();
    for (index, card) in doctrine.cards.iter().enumerate() {
        let place = Place {
            card: index.checked_add(1).ok_or(DoctrineError::TooManyCards)?,
            member: None,
        };
        let label = label_of(card, place)?;
        let when = reading_of(card.when.as_ref(), place)?;
        if card.off {
            off.push(place);
        }
        match card.act.as_ref() {
            None => return Err(DoctrineError::NoAct(place)),
            Some(steward_card::Act::Play(play)) => {
                let play = lone_of(play, place)?;
                if !card.off {
                    seen.mark(&play, place, when)?;
                }
                let entry = Entry::Play(Card {
                    place,
                    label,
                    when,
                    play,
                });
                if !card.off {
                    cards.push(entry.clone());
                }
                listed.push(entry);
            }
            Some(steward_card::Act::Pool(pool)) => {
                let (entry, members_off) = pool_of(pool, place, label, when)?;
                let playing = if card.off {
                    None
                } else {
                    playing_pool(&entry, &members_off)
                };
                off.extend(members_off);
                cards.extend(playing);
                listed.push(entry);
            }
        }
    }
    if cards.is_empty() {
        return Err(DoctrineError::NothingPlays);
    }
    seen.vouch_is_carried()?;
    Ok(Checked {
        id: doctrine.id.clone(),
        title: doctrine.title.clone(),
        note: doctrine.note.clone(),
        cards,
        listed,
        off,
    })
}

/// A pool as it plays, its switched-off cards left out (`off`), or `None`
/// when none of its cards is on: a pool that plays nothing.
fn playing_pool(pool: &Entry, off: &[Place]) -> Option<Entry> {
    let Entry::Pool {
        place,
        label,
        when,
        order,
        cards,
    } = pool
    else {
        return None;
    };
    let on: Vec<Member> = cards
        .iter()
        .filter(|member| !off.contains(&member.place))
        .cloned()
        .collect();
    if on.is_empty() {
        return None;
    }
    Some(Entry::Pool {
        place: *place,
        label: label.clone(),
        when: *when,
        order: *order,
        cards: on,
    })
}

/// A pool's card, its own `place`, `label` and `when` read: its order and
/// its cards, each a play that offers candidates, every one of them, and the
/// places of those switched off.
fn pool_of(
    pool: &gp::StewardPool,
    place: Place,
    label: String,
    when: Reading,
) -> Result<(Entry, Vec<Place>), DoctrineError> {
    let order = match named(pool.order, place)? {
        steward_pool::Order::BestWorthForTime => PoolOrder::BestWorthForTime,
        steward_pool::Order::Unspecified => return Err(DoctrineError::Pool(place)),
    };
    if pool.cards.is_empty() {
        return Err(DoctrineError::Pool(place));
    }
    let mut members = Vec::with_capacity(pool.cards.len());
    let mut off = Vec::new();
    for (inner, member) in pool.cards.iter().enumerate() {
        let at = Place {
            card: place.card,
            member: Some(inner.checked_add(1).ok_or(DoctrineError::TooManyCards)?),
        };
        if member.off {
            off.push(at);
        }
        let member_label = label_of(member, at)?;
        let member_when = reading_of(member.when.as_ref(), at)?;
        let goal = match member.act.as_ref() {
            None => return Err(DoctrineError::NoAct(at)),
            Some(steward_card::Act::Pool(_)) => return Err(DoctrineError::PoolInPool(at)),
            Some(steward_card::Act::Play(play)) => member_of(play, at)?,
        };
        members.push(Member {
            place: at,
            label: member_label,
            when: member_when,
            goal,
        });
    }
    Ok((
        Entry::Pool {
            place,
            label,
            when,
            order,
            cards: members,
        },
        off,
    ))
}

/// A machine's rote at each grade, as `RaiseSentry.rotes` and
/// `GunRotes.rotes` write them: `None` when they break the shape (no rote,
/// past [`MAX_GRADE_ROTES`], a grade unset or falling, a rote twice, an id
/// that is not a library name, or `basic` listed other than first), or the
/// card's refusal of a number its grade does not name.
fn grade_rotes(
    listed: &[steward_play::GradeRote],
    basic: &str,
    place: Place,
) -> Option<Result<Vec<(Grade, String)>, DoctrineError>> {
    if listed.is_empty() || listed.len() > MAX_GRADE_ROTES {
        return None;
    }
    let mut rotes: Vec<(Grade, String)> = Vec::with_capacity(listed.len());
    for rote in listed {
        let grade = match named(rote.grade, place) {
            Err(unknown) => return Some(Err(unknown)),
            Ok(steward_play::grade_rote::Grade::Unkeyed) => Grade::Unkeyed,
            Ok(steward_play::grade_rote::Grade::Vouched) => Grade::Vouched,
            Ok(steward_play::grade_rote::Grade::Commissioned) => Grade::Commissioned,
            Ok(steward_play::grade_rote::Grade::Unspecified) => return None,
        };
        // A grade may be listed again (M5's `study3`): its later rote waits
        // on an alg ([`rote_at`]).
        let falling = rotes.last().is_some_and(|(before, _)| *before > grade);
        let twice = rotes.iter().any(|(_, seen)| *seen == rote.rote);
        // The basic rote is what the machine runs until another is
        // installed: listed above another, it could never be.
        let basic_later = !rotes.is_empty() && rote.rote == basic;
        if falling || twice || basic_later || crate::library::id_fault(&rote.rote).is_some() {
            return None;
        }
        rotes.push((grade, rote.rote.clone()));
    }
    Some(Ok(rotes))
}

/// Whether `text` is one line of at most `most` characters: no character of
/// [`crate::json::grammar::HIDDEN`], the table every quote of a player's
/// text escapes (the control characters, the line and paragraph separators,
/// the marks that reorder text and the characters that hide it), so a title
/// or a label drawn as sent can neither break its line nor reorder or hide
/// what stands beside it.
fn one_line(text: &str, most: usize) -> bool {
    text.chars().count() <= most && !text.chars().any(crate::json::grammar::hidden)
}

/// Whether `text` is at most `most` characters whose only character of
/// [`crate::json::grammar::HIDDEN`] is the line break.
fn lines(text: &str, most: usize) -> bool {
    text.chars().count() <= most
        && !text
            .chars()
            .any(|character| character != '\n' && crate::json::grammar::hidden(character))
}

/// The Sentry's card, as it is seen: its reading and its rotes.
struct SeenSentry {
    when: Reading,
    rotes: Vec<(Grade, String)>,
}

/// The engine's plays at the core, as they are seen, with each one's place
/// and reading.
#[derive(Default)]
struct Seen {
    spires: Vec<SpireKind>,
    sentry: Option<SeenSentry>,
    vouch: Option<(Place, Reading)>,
    network: Option<Place>,
    guns: Option<Place>,
    underwrite: Option<Place>,
    scan: Option<Place>,
    doubted: Option<Place>,
    strip: Option<Place>,
    houses: Vec<Line>,
}

impl Seen {
    /// Mark `play` at `place`, reading `when`, or refuse a second of its
    /// kind.
    fn mark(&mut self, play: &Play, place: Place, when: Reading) -> Result<(), DoctrineError> {
        let taken = match play {
            Play::Spire(kind) => {
                let twice = self.spires.contains(kind);
                self.spires.push(*kind);
                twice
            }
            Play::Sentry(rotes) => self
                .sentry
                .replace(SeenSentry {
                    when,
                    rotes: rotes.clone(),
                })
                .is_some(),
            Play::Vouch => self.vouch.replace((place, when)).is_some(),
            Play::Network => self.network.replace(place).is_some(),
            Play::Guns(_) => self.guns.replace(place).is_some(),
            Play::Underwrite => self.underwrite.replace(place).is_some(),
            Play::Scan(ScanSite::Core | ScanSite::Benches) => self.scan.replace(place).is_some(),
            Play::Scan(ScanSite::Doubted) => self.doubted.replace(place).is_some(),
            Play::StripSentry => self.strip.replace(place).is_some(),
            Play::House { line, .. } => {
                let twice = self.houses.contains(line);
                self.houses.push(*line);
                twice
            }
            Play::Lone(_) => false,
        };
        if taken {
            return Err(DoctrineError::Twice(place));
        }
        Ok(())
    }

    /// Refuse a vouch the Sentry's visit could never carry.
    fn vouch_is_carried(&self) -> Result<(), DoctrineError> {
        let Some((vouch, vouch_reads)) = self.vouch else {
            return Ok(());
        };
        let Some(sentry) = &self.sentry else {
            return Err(DoctrineError::VouchWithoutSentry(vouch));
        };
        if sentry.when != Reading::Always && sentry.when != vouch_reads {
            return Err(DoctrineError::VouchReadsApart(vouch));
        }
        // Every rote counted as one the seat may install: the vouch rides
        // the Sentry's visit at the vouched grade, with the rote installed
        // there; where that rote names an alg the seat does not hold yet,
        // the operator makes the vouch alone (its `Kin::Vouch`), so a list
        // whose vouched grade names any rote but the basic one carries it.
        match rote_at(&sentry.rotes, Grade::Vouched, |_| true) {
            Some(rote) if rote != BASIC_SENTRY_ROTE => Ok(()),
            Some(_) | None => Err(DoctrineError::VouchUncarried(vouch)),
        }
    }
}

/// An enum field's value as the schema names it, or the card's refusal of
/// the number ([`DoctrineError::UnknownValue`]), which keeps the number.
fn named<T: TryFrom<i32>>(value: i32, place: Place) -> Result<T, DoctrineError> {
    T::try_from(value).map_err(|_| DoctrineError::UnknownValue(place, value))
}

fn label_of(card: &gp::StewardCard, place: Place) -> Result<String, DoctrineError> {
    if !one_line(&card.label, MAX_LABEL_CHARS) {
        return Err(DoctrineError::Label(place));
    }
    Ok(card.label.clone())
}

fn reading_of(
    reading: Option<&gp::SituationReading>,
    place: Place,
) -> Result<Reading, DoctrineError> {
    let refused = DoctrineError::Reading(place);
    let compare = |compare: Option<&gp::IntCompare>| -> Result<Compare, DoctrineError> {
        let compare = compare.ok_or_else(|| refused.clone())?;
        let op = match named(compare.op, place)? {
            int_compare::Op::Lt => Op::Lt,
            int_compare::Op::Le => Op::Le,
            int_compare::Op::Eq => Op::Eq,
            int_compare::Op::Ne => Op::Ne,
            int_compare::Op::Ge => Op::Ge,
            int_compare::Op::Gt => Op::Gt,
            int_compare::Op::Unspecified => return Err(refused.clone()),
        };
        Ok(Compare {
            op,
            value: i64::from(compare.value),
        })
    };
    match reading.and_then(|reading| reading.reading.as_ref()) {
        None => Err(refused.clone()),
        Some(situation_reading::Reading::Always(_)) => Ok(Reading::Always),
        Some(situation_reading::Reading::ThreatAtCore(_)) => Ok(Reading::ThreatAtCore),
        Some(situation_reading::Reading::SightingsStale(_)) => Ok(Reading::SightingsStale),
        Some(situation_reading::Reading::LicenceHeld(held)) => {
            Licence::of_wire(named(held.licence, place)?)
                .map(Reading::Holds)
                .ok_or_else(|| refused.clone())
        }
        Some(situation_reading::Reading::Treasury(treasury)) => {
            Ok(Reading::Treasury(compare(treasury.dollars.as_ref())?))
        }
        Some(situation_reading::Reading::KwHeadroom(headroom)) => {
            Ok(Reading::KwHeadroom(compare(headroom.kw.as_ref())?))
        }
        Some(situation_reading::Reading::Round(round)) => {
            Ok(Reading::Round(compare(round.round.as_ref())?))
        }
        Some(situation_reading::Reading::HouseStands(stands)) => line_of(stands.line, place)?
            .map(Reading::HouseStands)
            .ok_or(refused),
        Some(situation_reading::Reading::OwnFire(fire)) => {
            Ok(Reading::OwnFire(compare(fire.count.as_ref())?))
        }
        Some(situation_reading::Reading::StakeInDoubt(_)) => Ok(Reading::StakeInDoubt),
    }
}

/// The line a `gp.v1.BuildTarget.Line` value names, `None` for the unset
/// zero, or the card's refusal of a number the schema does not name.
fn line_of(line: i32, place: Place) -> Result<Option<Line>, DoctrineError> {
    Ok(match named(line, place)? {
        gp::build_target::Line::Judgement => Some(Line::Judgement),
        gp::build_target::Line::Kin => Some(Line::Kin),
        gp::build_target::Line::Unspecified => None,
    })
}

/// A card's play outside a pool: an engine play, or a play that offers
/// candidates with the chooser the schema requires of a feature play there.
fn lone_of(play: &gp::StewardPlay, place: Place) -> Result<Play, DoctrineError> {
    let choose = |chooser: Option<&steward_play::Chooser>| -> Result<Choose, DoctrineError> {
        let chooser = chooser.ok_or(DoctrineError::Chooser(place))?;
        match named(chooser.kind, place)? {
            steward_play::chooser::Kind::Nearest => Ok(Choose::Nearest),
            steward_play::chooser::Kind::Richest => Ok(Choose::Richest),
            steward_play::chooser::Kind::BestWorthForTime => Ok(Choose::BestWorthForTime),
            steward_play::chooser::Kind::Unspecified => Err(DoctrineError::Chooser(place)),
        }
    };
    Ok(match wired(play, place)? {
        Wired::Engine(play) => play,
        Wired::Offers(Goal::Guard, _) => Play::Lone(Lone::Guard),
        Wired::Offers(Goal::Survey, _) => Play::Lone(Lone::Survey),
        Wired::Offers(Goal::Raid, _) => Play::Lone(Lone::Raid),
        Wired::Offers(Goal::CoverSeam, chooser) => Play::Lone(Lone::CoverSeam(choose(chooser)?)),
        Wired::Offers(Goal::CoverVent, chooser) => Play::Lone(Lone::CoverVent(choose(chooser)?)),
        Wired::Offers(Goal::Tap, chooser) => Play::Lone(Lone::Tap(choose(chooser)?)),
        Wired::Offers(Goal::Stone, chooser) => Play::Lone(Lone::Stone(choose(chooser)?)),
    })
}

/// A pool's card's play: one that offers candidates, with no chooser.
fn member_of(play: &gp::StewardPlay, place: Place) -> Result<Goal, DoctrineError> {
    match wired(play, place)? {
        Wired::Engine(_) => Err(DoctrineError::NotInAPool(place)),
        Wired::Offers(_, Some(_)) => Err(DoctrineError::Chooser(place)),
        Wired::Offers(goal, None) => Ok(goal),
    }
}

/// A play as the wire writes it, its own fields checked: an engine play, or
/// a play that offers candidates with the chooser it names, if any.
enum Wired<'p> {
    Engine(Play),
    Offers(Goal, Option<&'p steward_play::Chooser>),
}

fn wired(play: &gp::StewardPlay, place: Place) -> Result<Wired<'_>, DoctrineError> {
    use steward_play::Play as Wire;
    let site_of = |site: Option<&steward_play::Site>| {
        let site = site.ok_or(DoctrineError::Site(place))?;
        match named(site.kind, place)? {
            steward_play::site::Kind::Unspecified => Err(DoctrineError::Site(place)),
            kind => Ok(kind),
        }
    };
    let core = |site: Option<&steward_play::Site>| -> Result<(), DoctrineError> {
        match site_of(site)? {
            steward_play::site::Kind::Core => Ok(()),
            _ => Err(DoctrineError::SiteOff(place)),
        }
    };
    Ok(match play.play.as_ref() {
        None => return Err(DoctrineError::NoPlay(place)),
        Some(Wire::RaiseSpire(_)) => Wired::Engine(Play::Spire(SpireKind::Resonance)),
        Some(Wire::RaiseSensorSpire(_)) => Wired::Engine(Play::Spire(SpireKind::Sensor)),
        Some(Wire::GuardCore(_)) => Wired::Offers(Goal::Guard, None),
        Some(Wire::SurveyPost(_)) => Wired::Offers(Goal::Survey, None),
        Some(Wire::Raid(raid)) => match named(raid.target, place)? {
            steward_play::raid::Target::FreshOrLastSeen => Wired::Offers(Goal::Raid, None),
            steward_play::raid::Target::Unspecified => {
                return Err(DoctrineError::RaidTarget(place));
            }
        },
        Some(Wire::CoverSeam(cover)) => Wired::Offers(Goal::CoverSeam, cover.choose.as_ref()),
        Some(Wire::CoverVent(cover)) => Wired::Offers(Goal::CoverVent, cover.choose.as_ref()),
        Some(Wire::TapVent(tap)) => Wired::Offers(Goal::Tap, tap.choose.as_ref()),
        Some(Wire::SteppingStone(stone)) => Wired::Offers(Goal::Stone, stone.choose.as_ref()),
        Some(Wire::RaiseSentry(sentry)) => {
            core(sentry.site.as_ref())?;
            let rotes = grade_rotes(&sentry.rotes, BASIC_SENTRY_ROTE, place)
                .ok_or(DoctrineError::SentryRotes(place))??;
            Wired::Engine(Play::Sentry(rotes))
        }
        Some(Wire::ArmGuns(arm)) => {
            core(arm.site.as_ref())?;
            let refused = DoctrineError::GunRotes(place);
            if arm.guns.is_empty() || arm.guns.len() > Gun::ALL.len() {
                return Err(refused);
            }
            let mut guns: Vec<(Gun, Vec<(Grade, String)>)> = Vec::with_capacity(arm.guns.len());
            for listed in &arm.guns {
                let gun = Gun::of_machine(&listed.machine).ok_or_else(|| refused.clone())?;
                if guns.iter().any(|(seen, _)| *seen == gun) {
                    return Err(refused);
                }
                let rotes = grade_rotes(&listed.rotes, gun.basic(), place)
                    .ok_or_else(|| refused.clone())??;
                guns.push((gun, rotes));
            }
            Wired::Engine(Play::Guns(guns))
        }
        Some(Wire::Vouch(vouch)) => {
            core(vouch.site.as_ref())?;
            Wired::Engine(Play::Vouch)
        }
        Some(Wire::Network(_)) => Wired::Engine(Play::Network),
        Some(Wire::Underwrite(underwrite)) => {
            core(underwrite.site.as_ref())?;
            Wired::Engine(Play::Underwrite)
        }
        Some(Wire::RaiseHouse(house)) => {
            let site = match site_of(house.site.as_ref())? {
                steward_play::site::Kind::Core => HouseSite::Core,
                steward_play::site::Kind::QuietestVouched => HouseSite::QuietestVouched,
                _ => return Err(DoctrineError::SiteOff(place)),
            };
            let line = line_of(house.line, place)?.ok_or(DoctrineError::HouseLine(place))?;
            Wired::Engine(Play::House { site, line })
        }
        Some(Wire::Scan(scan)) => Wired::Engine(Play::Scan(match site_of(scan.site.as_ref())? {
            steward_play::site::Kind::Core => ScanSite::Core,
            steward_play::site::Kind::Benches => ScanSite::Benches,
            steward_play::site::Kind::Doubted => ScanSite::Doubted,
            _ => return Err(DoctrineError::SiteOff(place)),
        })),
        Some(Wire::StripSentry(_)) => Wired::Engine(Play::StripSentry),
    })
}
