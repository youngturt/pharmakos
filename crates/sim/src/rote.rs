// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Rotes: a machine's program, as a short numbered list of cards
//! (`docs/design/holdfast.md`, sections 2 and 12; S4's plan, step 2;
//! decisions-log items 237 and 239).
//!
//! A machine reads its rote from the top on every beat, and the first card
//! whose reading is true acts. Everything the machine does is on a card: a
//! machine with no true card rests, and a gun at rest holds its fire.
//!
//! The machines are the guns ([`Machine`]): the Sentry from S4's slice 1, and
//! from M3's sim lane the autocannon, the mortar and the core's gun
//! (decisions-log item 299 (1)). Slice 1 has one reading
//! ([`Reading::MotionInArc`]) and one action ([`Act::Fire`]); slice 2 adds the
//! challenge's two readings ([`Reading::Answered`],
//! [`Reading::UnansweredInArc`]) and [`Act::HoldFire`]; M3 adds the twins a
//! gun with no arc reads ([`Reading::MotionInReach`],
//! [`Reading::UnansweredInReach`]). A card is read through one lock
//! ([`lock`]): the words its machine's sensor reads, the grade of holdfast its
//! words need ([`Card::needs`]; below it the card is skipped, `holdfast.md`,
//! section 3, rule 3) and whether the seat holds them. A rote is data: two
//! small ids a card, stored at the beacon whose commander installed it
//! ([`RoteTable`]). The rote's name and its cards' labels are the player's and
//! stay in the sealed playbook; the tick never reads a string.
//!
//! # Which rote a machine runs
//!
//! The one last installed at its beacon for its machine, otherwise its
//! machine's basic rote ([`basic`]); and the basic one, whatever is installed,
//! while the machine is stripped ([`Runs`]; M6). "Its beacon" is the beacon whose Build
//! target raised it, the structure's home, however another beacon's sphere
//! grows over it; a core's beacon is its own.
//!
//! # The arc and the reach
//!
//! A Sentry's sensor covers a quarter-circle in front of it, out to its gun's
//! range ([`in_quarter`] is the quarter; the range is the gun's own
//! squared-distance test). A gun with no arc senses a circle about it, out to
//! its gun's range ([`Machine::has_arc`]). Both read motion only (the owner's
//! ruling, decisions-log item 237 (2) (d)): a contact is a unit that is in the
//! sensor's cover and whose place changed since the beat before, and one that
//! stands still is unseen.

use crate::math::fixed::Fx;
use crate::reserved::Reserved;
use crate::tables::BeaconId;
use crate::tables::{QuarterTurns, StructureKind};

/// The most cards one rote holds. A technical bound: the table that stores
/// rotes is reserved once, so that an install inside a tick allocates
/// nothing, and a rote is read whole on every beat by every machine that
/// runs it.
///
/// PLACEHOLDER: the most cards a rote holds, 8 — owner, at S4's stage demo.
pub const MAX_ROTE_CARDS: usize = 8;

/// What a card reads. Additive only: an id is never reused or renumbered.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Reading {
    /// Something moved inside the machine's arc on this beat.
    MotionInArc,
    /// A contact the machine is challenging has answered (needs Vouched).
    Answered,
    /// Something moved inside the arc on this beat and has run its
    /// challenge's time without answering (needs Vouched).
    UnansweredInArc,
    /// A contact a Stake not in doubt marked for the seat's network lies
    /// inside the machine's reach, in any direction (needs Commissioned; S4's
    /// slice 3, and M6's `study.md` section 3.7). A card may fire at what it
    /// finds and never mark it ([`Card::misuses_a_mark`]).
    MarkedInRange,
    /// Something moved inside the reach of a gun with no arc on this beat:
    /// [`Reading::MotionInArc`]'s twin (decisions-log item 299 (3)).
    MotionInReach,
    /// Something moved inside the reach of a gun with no arc on this beat and
    /// has run its challenge's time without answering (needs Vouched):
    /// [`Reading::UnansweredInArc`]'s twin.
    UnansweredInReach,
    /// A contact the machine challenged that has run its challenge's time
    /// without answering, inside the holding of the machine's Stake and its
    /// sensor's cover, moving or not (needs Vouched, and the arming alg; M5,
    /// `study.md` section 3.1). Every sensor reads it: it is its own twin.
    StrangerInHolding,
    /// A contact only Stakes in doubt marked lies inside the machine's reach,
    /// in any direction (needs Commissioned; M6, `study.md` section 3.7). It
    /// informs and never commands: no card fires at what it finds or marks it
    /// ([`Card::misuses_a_mark`]). Every sensor reads it.
    UnconfirmedInRange,
    /// A standing structure or Stake of another seat lies inside the machine's
    /// own eyes, in any direction, its weapon's reach or not (needs
    /// Commissioned; M7, `sensing.md` section 4.1). A card may only mark it
    /// ([`Card::acts_on_a_structure`]). Every sensor reads it.
    StructureInSight,
}

impl Reading {
    /// The id the state hash and the snapshot write.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Reading::MotionInArc => 1,
            Reading::Answered => 2,
            Reading::UnansweredInArc => 3,
            Reading::MarkedInRange => 4,
            Reading::MotionInReach => 5,
            Reading::UnansweredInReach => 6,
            Reading::StrangerInHolding => 7,
            Reading::UnconfirmedInRange => 8,
            Reading::StructureInSight => 9,
        }
    }

    /// The grade of holdfast the reading needs at the machine's Stake.
    #[must_use]
    pub const fn needs(self) -> crate::holdfast::Grade {
        match self {
            Reading::MotionInArc | Reading::MotionInReach => crate::holdfast::Grade::Unkeyed,
            Reading::Answered
            | Reading::UnansweredInArc
            | Reading::UnansweredInReach
            | Reading::StrangerInHolding => crate::holdfast::Grade::Vouched,
            Reading::MarkedInRange | Reading::UnconfirmedInRange | Reading::StructureInSight => {
                crate::holdfast::Grade::Commissioned
            }
        }
    }

    /// Whether the reading reads a challenge, which a machine puts only while
    /// its rote holds such a card.
    #[must_use]
    pub const fn challenges(self) -> bool {
        matches!(
            self,
            Reading::Answered
                | Reading::UnansweredInArc
                | Reading::UnansweredInReach
                | Reading::StrangerInHolding
        )
    }

    /// Whether the reading reads the motion sensor's cover: its arc on a
    /// machine with one, its reach on a gun with none. `answered`,
    /// `marked_in_range` and `unconfirmed_in_range` read every machine's
    /// sensor, and `structure_in_sight` its eyes, all round.
    #[must_use]
    pub const fn reads_the_cover(self) -> bool {
        !matches!(
            self,
            Reading::Answered
                | Reading::MarkedInRange
                | Reading::UnconfirmedInRange
                | Reading::StructureInSight
        )
    }

    /// The reading's name on the wire (`gp.v1.Reading`'s JSON arm).
    #[must_use]
    pub const fn wire_name(self) -> &'static str {
        match self {
            Reading::MotionInArc => "motion_in_arc",
            Reading::Answered => "answered",
            Reading::UnansweredInArc => "unanswered_in_arc",
            Reading::MarkedInRange => "marked_in_range",
            Reading::MotionInReach => "motion_in_reach",
            Reading::UnansweredInReach => "unanswered_in_reach",
            Reading::StrangerInHolding => "stranger_in_holding",
            Reading::UnconfirmedInRange => "unconfirmed_in_range",
            Reading::StructureInSight => "structure_in_sight",
        }
    }

    /// The reading of the other sensor that says the same thing: an arc's
    /// reading and a reach's pair one to one, and a reading every sensor
    /// reads is its own twin.
    #[must_use]
    pub const fn twin(self) -> Reading {
        match self {
            Reading::MotionInArc => Reading::MotionInReach,
            Reading::MotionInReach => Reading::MotionInArc,
            Reading::UnansweredInArc => Reading::UnansweredInReach,
            Reading::UnansweredInReach => Reading::UnansweredInArc,
            Reading::Answered => Reading::Answered,
            Reading::MarkedInRange => Reading::MarkedInRange,
            Reading::StrangerInHolding => Reading::StrangerInHolding,
            Reading::UnconfirmedInRange => Reading::UnconfirmedInRange,
            Reading::StructureInSight => Reading::StructureInSight,
        }
    }

    /// Whether the reading is one an arc's sensor reads, rather than a
    /// reach's: a reading every sensor reads is both.
    #[must_use]
    pub const fn of_the_arc(self) -> bool {
        !matches!(self, Reading::MotionInReach | Reading::UnansweredInReach)
    }

    /// Whether the reading is one a reach's sensor reads.
    #[must_use]
    pub const fn of_the_reach(self) -> bool {
        !matches!(self, Reading::MotionInArc | Reading::UnansweredInArc)
    }

    /// The reading an id names, or `None` for one this build does not define.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<Reading> {
        match id {
            1 => Some(Reading::MotionInArc),
            2 => Some(Reading::Answered),
            3 => Some(Reading::UnansweredInArc),
            4 => Some(Reading::MarkedInRange),
            5 => Some(Reading::MotionInReach),
            6 => Some(Reading::UnansweredInReach),
            7 => Some(Reading::StrangerInHolding),
            8 => Some(Reading::UnconfirmedInRange),
            9 => Some(Reading::StructureInSight),
            _ => None,
        }
    }

    /// The alg the reading needs: arming for `stranger_in_holding`, `None`
    /// for a raw reading (`study.md` section 3.1).
    #[must_use]
    pub const fn alg(self) -> Option<Alg> {
        match self {
            Reading::StrangerInHolding => Some(Alg::Arming),
            Reading::MotionInArc
            | Reading::Answered
            | Reading::UnansweredInArc
            | Reading::MarkedInRange
            | Reading::MotionInReach
            | Reading::UnansweredInReach
            | Reading::UnconfirmedInRange
            | Reading::StructureInSight => None,
        }
    }
}

/// The judgement a shot is held to (`gp.v1.Fire.Check`; M5, `study.md`
/// section 3.1): a contact that fails it is passed over. Additive only.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Check {
    /// No check: the raw words.
    None,
    /// No unit of the seat's own within `study.clear_line_voxels` of the line
    /// from the gun to the contact, the contact included: a direct-fire gun's
    /// check (the clear-line alg).
    ClearLine,
    /// No unit, structure or beacon of the seat's own inside the blast at the
    /// aimed point: a splash gun's check (the clear-blast alg).
    ClearBlast,
}

impl Check {
    /// Every check, in id order.
    pub const ALL: [Check; 3] = [Check::None, Check::ClearLine, Check::ClearBlast];

    /// The id a fire card's act id packs ([`Act::id`]): the wire's number.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Check::None => 0,
            Check::ClearLine => 1,
            Check::ClearBlast => 2,
        }
    }

    /// The check an id names, or `None`.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<Check> {
        match id {
            0 => Some(Check::None),
            1 => Some(Check::ClearLine),
            2 => Some(Check::ClearBlast),
            _ => None,
        }
    }

    /// The check's name on the wire (`gp.v1.Fire.Check`), or `None` for the
    /// raw shot, which writes none.
    #[must_use]
    pub const fn wire_name(self) -> Option<&'static str> {
        match self {
            Check::None => None,
            Check::ClearLine => Some("CLEAR_LINE"),
            Check::ClearBlast => Some("CLEAR_BLAST"),
        }
    }

    /// The alg the check needs, or `None` for the raw shot.
    #[must_use]
    pub const fn alg(self) -> Option<Alg> {
        match self {
            Check::None => None,
            Check::ClearLine => Some(Alg::ClearLine),
            Check::ClearBlast => Some(Alg::ClearBlast),
        }
    }

    /// Whether a gun fits the check: clear line on a gun whose shot does not
    /// burst, clear blast on one whose shell does (`E0525`). `bursts` is
    /// whether the gun's weapon has a shell.
    #[must_use]
    pub const fn fits(self, bursts: bool) -> bool {
        match self {
            Check::None => true,
            Check::ClearLine => !bursts,
            Check::ClearBlast => bursts,
        }
    }
}

/// Which of the contacts a reading found a shot takes (`gp.v1.Fire.Chooser`;
/// M5, `study.md` section 3.1). Additive only.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Chooser {
    /// The nearest to the gun: the raw words.
    Nearest,
    /// The one whose nearest unit of the seat's own inside the gun's range is
    /// furthest away; the nearest to the gun on a tie or where none stands.
    FurthestFromOwn,
    /// The one nearest the machine's Stake (its beacon).
    NearestMyStake,
    /// A contact a Stake not in doubt has marked for the seat's network
    /// before one none has.
    MarkedFirst,
}

impl Chooser {
    /// Every chooser, in id order.
    pub const ALL: [Chooser; 4] = [
        Chooser::Nearest,
        Chooser::FurthestFromOwn,
        Chooser::NearestMyStake,
        Chooser::MarkedFirst,
    ];

    /// The id a fire card's act id packs ([`Act::id`]): the wire's number.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Chooser::Nearest => 0,
            Chooser::FurthestFromOwn => 1,
            Chooser::NearestMyStake => 2,
            Chooser::MarkedFirst => 3,
        }
    }

    /// The chooser an id names, or `None`.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<Chooser> {
        match id {
            0 => Some(Chooser::Nearest),
            1 => Some(Chooser::FurthestFromOwn),
            2 => Some(Chooser::NearestMyStake),
            3 => Some(Chooser::MarkedFirst),
            _ => None,
        }
    }

    /// The chooser's name on the wire (`gp.v1.Fire.Chooser`), or `None` for
    /// the nearest, which writes none.
    #[must_use]
    pub const fn wire_name(self) -> Option<&'static str> {
        match self {
            Chooser::Nearest => None,
            Chooser::FurthestFromOwn => Some("FURTHEST_FROM_OWN"),
            Chooser::NearestMyStake => Some("NEAREST_MY_STAKE"),
            Chooser::MarkedFirst => Some("MARKED_FIRST"),
        }
    }

    /// The alg the chooser needs, or `None` for the nearest.
    #[must_use]
    pub const fn alg(self) -> Option<Alg> {
        match self {
            Chooser::Nearest => None,
            Chooser::FurthestFromOwn | Chooser::NearestMyStake | Chooser::MarkedFirst => {
                Some(Alg::TargetChoice)
            }
        }
    }
}

/// How a fire card shoots: its check and its chooser (`gp.v1.Fire`; M5).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Shot {
    /// The judgement the shot is held to.
    pub check: Check,
    /// Which contact it takes.
    pub choose: Chooser,
}

impl Shot {
    /// The grade of holdfast the shot needs (`study.md` section 3.1: an
    /// Unkeyed Stake runs raw words only): the raw shot none, a shot held to
    /// any alg Vouched, and one that takes a marked contact first
    /// Commissioned, where a Stake acts on its network's marks
    /// (`holdfast.md`, section 8).
    #[must_use]
    pub const fn needs(self) -> crate::holdfast::Grade {
        if matches!(self.choose, Chooser::MarkedFirst) {
            crate::holdfast::Grade::Commissioned
        } else if self.is_raw() {
            crate::holdfast::Grade::Unkeyed
        } else {
            crate::holdfast::Grade::Vouched
        }
    }

    /// Whether `machine`'s gun fits the shot's check ([`Check::fits`]).
    #[must_use]
    pub fn fits(self, machine: Machine, rules: &crate::rules::RulesTable) -> bool {
        self.check.fits(machine.bursts(rules))
    }

    /// The raw shot: no check, the nearest contact. Every fire card written
    /// before M5.
    pub const RAW: Shot = Shot {
        check: Check::None,
        choose: Chooser::Nearest,
    };

    /// Whether the shot is the raw one.
    #[must_use]
    pub const fn is_raw(self) -> bool {
        matches!(self.check, Check::None) && matches!(self.choose, Chooser::Nearest)
    }
}

/// The bit a fire card's act id sets when its shot is not the raw one
/// ([`Act::id`]): the act ids below it are the plain words', so a rote
/// written before M5 hashes and saves the bytes it did.
const SHOT_BIT: u8 = 0x10;

/// What a card does. Additive only: an id is never reused or renumbered.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Act {
    /// Fire the machine's weapon at the contact the shot's chooser takes of
    /// those the reading found and its check passes ([`Shot`]).
    Fire(Shot),
    /// Hold the machine's fire on this beat, reading no card below.
    HoldFire,
    /// Post the contact the reading found as a mark on the seat's network
    /// (S4's slice 3): a signal, which settles nothing about the gun, so the
    /// first true signal card and the first true fire card each act on one
    /// beat ([`Act::signals`]).
    Mark,
}

impl Act {
    /// The id the state hash and the snapshot write. A raw shot is 1, as
    /// every fire card before M5; any other shot is [`SHOT_BIT`] with its
    /// check's id in bits 2-3 and its chooser's in bits 0-1, so the plain
    /// words keep their ids and no id is reused.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Act::Fire(shot) if shot.is_raw() => 1,
            Act::Fire(shot) => SHOT_BIT | (shot.check.id() << 2) | shot.choose.id(),
            Act::HoldFire => 2,
            Act::Mark => 3,
        }
    }

    /// Whether the action fires the machine's gun.
    #[must_use]
    pub const fn fires(self) -> bool {
        matches!(self, Act::Fire(_))
    }

    /// The grade of holdfast the action needs: firing raw and holding fire
    /// are a raw machine's own; a mark needs Commissioned (S4's slice 3); a
    /// shot held to an alg needs what [`Shot::needs`] says.
    #[must_use]
    pub const fn needs(self) -> crate::holdfast::Grade {
        match self {
            Act::Fire(shot) => shot.needs(),
            Act::HoldFire => crate::holdfast::Grade::Unkeyed,
            Act::Mark => crate::holdfast::Grade::Commissioned,
        }
    }

    /// Whether the action is a signal rather than a matter for the gun: the
    /// first true card of each kind acts on a beat (`holdfast.md`, section
    /// 12).
    #[must_use]
    pub const fn signals(self) -> bool {
        matches!(self, Act::Mark)
    }

    /// The action's name on the wire (`gp.v1.CardAction`'s JSON arm).
    #[must_use]
    pub const fn wire_name(self) -> &'static str {
        match self {
            Act::Fire(_) => "fire",
            Act::HoldFire => "hold_fire",
            Act::Mark => "mark",
        }
    }

    /// The action an id names, or `None` for one this build does not define.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<Act> {
        match id {
            1 => Some(Act::Fire(Shot::RAW)),
            2 => Some(Act::HoldFire),
            3 => Some(Act::Mark),
            // The raw shot has one id, 1: `SHOT_BIT` alone names none.
            _ if id & !0x1F == 0 && id & SHOT_BIT != 0 && id != SHOT_BIT => {
                match (
                    Check::from_id((id >> 2) & 0b11),
                    Chooser::from_id(id & 0b11),
                ) {
                    (Some(check), Some(choose)) => Some(Act::Fire(Shot { check, choose })),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// One card: "when this reading, do that".
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Card {
    /// The reading that makes the card act.
    pub when: Reading,
    /// What the machine does when the reading is true.
    pub act: Act,
}

impl Card {
    /// The grade of holdfast the card needs: the higher of its reading's and
    /// its action's (`holdfast.md`, section 2: "a card may use only the words
    /// that the grade in force at its Stake allows").
    #[must_use]
    pub fn needs(self) -> crate::holdfast::Grade {
        self.when.needs().max(self.act.needs())
    }
}

/// The Sentry's basic rote, `sentry.basic`: one card, "when something moves
/// in the arc, fire" (`holdfast.md`, section 12). The simple behaviour, in
/// plain sight: no hidden default ever hands "fire" back.
pub const SENTRY_BASIC: [Card; 1] = [Card {
    when: Reading::MotionInArc,
    act: Act::Fire(Shot::RAW),
}];

/// The basic rote of a gun with no arc that a Build target raises (the
/// autocannon's and the mortar's, `<machine>.basic`): one card, "when
/// something moves in the reach, fire". A raw gun fires on motion (the
/// owner's answer, decisions-log item 290 (3)), the seat's own included but
/// its Keybearer, whatever the rote (item 300 (1)).
pub const REACH_BASIC: [Card; 1] = [Card {
    when: Reading::MotionInReach,
    act: Act::Fire(Shot::RAW),
}];

/// The Sentry's stand-down rote, `sentry.stand_down`: one card, "when
/// something moves in the arc, hold fire". A rote that holds no card that
/// fires stands its gun down ([`RoteTable::stands_down`]), and a gun on the
/// grid draws its idle draw (decisions-log item 299 (5)).
pub const SENTRY_STAND_DOWN: [Card; 1] = [Card {
    when: Reading::MotionInArc,
    act: Act::HoldFire,
}];

/// The stand-down rote of a gun with no arc (`<machine>.stand_down`): one
/// card, "when something moves in the reach, hold fire". It is also the
/// core's basic rote: a core's gun starts a match stood down, and a player
/// arms it with a rote at a visit (the owner's answer, decisions-log item
/// 303: a match's opening ticks would otherwise cost the seat its own
/// drones before any visit could change the rote).
pub const REACH_STAND_DOWN: [Card; 1] = [Card {
    when: Reading::MotionInReach,
    act: Act::HoldFire,
}];

/// A machine that runs a rote: a kind of structure that runs one, or a core's
/// gun, which no Build target raises and which is no structure kind
/// (decisions-log item 299 (12)). A closed type: a rote names one of these or
/// is refused.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Machine {
    /// A structure that runs a rote, a gun; [`Machine::of_kind`] makes no
    /// other.
    Structure(StructureKind),
    /// A beacon's core, whose gun runs off the bore.
    Core,
}

/// Every machine, in id order.
pub const MACHINES: [Machine; 4] = [
    Machine::Core,
    Machine::Structure(StructureKind::Autocannon),
    Machine::Structure(StructureKind::Mortar),
    Machine::Structure(StructureKind::Sentry),
];

impl Machine {
    /// The core's id in the rote table's and the snapshot's machine column:
    /// 0, which no structure kind holds (they count from 1, and an id is
    /// never reused), as the killing shot's firer kind writes a core
    /// (`events::KillingShot`).
    pub const CORE_ID: u8 = 0;

    /// The core's name on the wire (`gp.v1.Rote.machine`): one of the closed
    /// list of machines no Build target raises (decisions-log item 299 (1)).
    pub const CORE_NAME: &'static str = "core";

    /// The machine a structure kind is, or `None` for one that runs no rote:
    /// the armed kinds, the Sentry since S4's slice 1 and the autocannon and
    /// the mortar from M3 (decisions-log item 299 (1)).
    #[must_use]
    pub const fn of_kind(kind: StructureKind) -> Option<Machine> {
        match kind {
            StructureKind::Sentry | StructureKind::Autocannon | StructureKind::Mortar => {
                Some(Machine::Structure(kind))
            }
            StructureKind::Generator
            | StructureKind::SurveyPost
            | StructureKind::ResonanceSpire
            | StructureKind::Wall
            | StructureKind::Cable
            | StructureKind::ProvingHouse
            | StructureKind::SensorSpire
            | StructureKind::RadioMast => None,
        }
    }

    /// The id the state hash, the snapshot and the events write: the
    /// structure kind's id, or [`Machine::CORE_ID`].
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Machine::Structure(kind) => kind.id(),
            Machine::Core => Machine::CORE_ID,
        }
    }

    /// The machine an id names, or `None` for one that names no machine.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<Machine> {
        if id == Machine::CORE_ID {
            return Some(Machine::Core);
        }
        match StructureKind::from_id(id) {
            Some(kind) => Machine::of_kind(kind),
            None => None,
        }
    }

    /// The machine a rote's `machine` names on the wire: a blueprint that
    /// runs a rote, or `core`.
    #[must_use]
    pub fn from_wire(name: &str) -> Option<Machine> {
        if name == Machine::CORE_NAME {
            return Some(Machine::Core);
        }
        StructureKind::from_blueprint_id(name).and_then(Machine::of_kind)
    }

    /// The machine's name on the wire.
    #[must_use]
    pub const fn wire_name(self) -> &'static str {
        match self {
            Machine::Structure(kind) => kind.blueprint_id(),
            Machine::Core => Machine::CORE_NAME,
        }
    }

    /// The machine's basic rote: what one runs where nothing was installed.
    /// A gun a Build target raises fires on motion (decisions-log item 290
    /// (3)); the core's gun, which no Build target raises and which stands
    /// from the match's first tick, holds its fire (item 303).
    #[must_use]
    pub const fn basic(self) -> &'static [Card] {
        match self {
            Machine::Core => &REACH_STAND_DOWN,
            Machine::Structure(_) if self.has_arc() => &SENTRY_BASIC,
            Machine::Structure(_) => &REACH_BASIC,
        }
    }

    /// The machine's stand-down rote (`<machine>.stand_down`): one card that
    /// holds its fire on what its sensor reads, so the machine stands down.
    #[must_use]
    pub const fn stand_down(self) -> &'static [Card] {
        if self.has_arc() {
            &SENTRY_STAND_DOWN
        } else {
            &REACH_STAND_DOWN
        }
    }

    /// Whether the machine senses through an arc: a quarter in front of it,
    /// which its readings of the arc read, and never its whole reach
    /// (decisions-log item 299). The Sentry alone.
    #[must_use]
    pub const fn has_arc(self) -> bool {
        matches!(self, Machine::Structure(StructureKind::Sentry))
    }

    /// The `gp.v1.Reading` arms, by their JSON names, that the machine does
    /// not read: a machine with an arc reads its arc and never its whole
    /// reach, and a gun with no arc the other way round (decisions-log item
    /// 299). The one rule the compile ([`off_the_sensor`]), the verifier
    /// (`E0522`) and the editor's reading chip read.
    #[must_use]
    pub const fn unread_readings(self) -> [&'static str; 2] {
        if self.has_arc() {
            [
                Reading::MotionInReach.wire_name(),
                Reading::UnansweredInReach.wire_name(),
            ]
        } else {
            [
                Reading::MotionInArc.wire_name(),
                Reading::UnansweredInArc.wire_name(),
            ]
        }
    }

    /// Whether the machine's gun fires a shell that bursts, by the rules
    /// table's weapon row: the check a fire card names must fit it
    /// ([`Check::fits`]). A kind with no weapon row bursts nothing.
    #[must_use]
    pub fn bursts(self, rules: &crate::rules::RulesTable) -> bool {
        match self {
            Machine::Core => rules.core_weapon().projectile.is_some(),
            Machine::Structure(kind) => rules
                .structure(kind)
                .and_then(|row| row.weapon)
                .is_some_and(|weapon| weapon.projectile.is_some()),
        }
    }

    /// Whether the machine's sensor reads `reading`.
    #[must_use]
    pub const fn reads(self, reading: Reading) -> bool {
        if self.has_arc() {
            reading.of_the_arc()
        } else {
            reading.of_the_reach()
        }
    }
}

/// The basic rote of a kind of structure: what one runs where nothing was
/// installed. Empty for a kind that runs no rote.
#[must_use]
pub const fn basic(kind: StructureKind) -> &'static [Card] {
    match Machine::of_kind(kind) {
        Some(machine) => machine.basic(),
        None => &[],
    }
}

/// Why a card cannot run where it stands: the lock every card reads, in the
/// sim, the verifier and the vocabulary alike (decisions-log item 290 (1):
/// "every word sits behind three locks (the level, the grade in force, and
/// whether the seat holds it)"; `study.md` section 3.1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Locked {
    /// The level: the machine's sensor does not read the card's reading. The
    /// Ledger refuses such a card at the seal (`E0522`), so a sealed rote
    /// never holds one.
    Level(Unread),
    /// The grade: the card needs a higher grade of holdfast than the one in
    /// force at its Stake. Skipped, and the next card read.
    Grade {
        /// What the card needs.
        needs: crate::holdfast::Grade,
        /// What is in force.
        in_force: crate::holdfast::Grade,
    },
    /// The alg: the card names a word its seat does not hold
    /// ([`Card::algs`]), the first such alg in the line's order. The Ledger
    /// refuses such a card at the seal (`E0526`), and a
    /// seat never loses an alg in a match, so a sealed rote never holds one;
    /// a fixture's is skipped and counted.
    Alg(Alg),
}

/// An alg: a word of the judgement line a card may name only where its seat
/// holds it (`study.md` section 3.1; decisions-log item 290 (12)). The
/// Ledger grants each as a licence ([`Alg::licence`]); the kin tag, the kin
/// line's step, is a part and no card word.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Alg {
    /// `stranger_in_holding`: a stood-down gun arms itself.
    Arming,
    /// `Fire.check` `CLEAR_LINE`.
    ClearLine,
    /// `Fire.check` `CLEAR_BLAST`.
    ClearBlast,
    /// `Fire.choose`, any chooser but the nearest.
    TargetChoice,
}

impl Alg {
    /// Every alg, in the judgement line's order.
    pub const ALL: [Alg; 4] = [
        Alg::Arming,
        Alg::ClearLine,
        Alg::ClearBlast,
        Alg::TargetChoice,
    ];

    /// The licence the Ledger grants for the alg.
    #[must_use]
    pub const fn licence(self) -> pharmakos_proto::gp::v1::Licence {
        use pharmakos_proto::gp::v1::Licence;
        match self {
            Alg::Arming => Licence::Arming,
            Alg::ClearLine => Licence::ClearLine,
            Alg::ClearBlast => Licence::ClearBlast,
            Alg::TargetChoice => Licence::TargetChoice,
        }
    }

    /// The alg's bit in an [`Algs`] set.
    const fn bit(self) -> u8 {
        match self {
            Alg::Arming => 1,
            Alg::ClearLine => 1 << 1,
            Alg::ClearBlast => 1 << 2,
            Alg::TargetChoice => 1 << 3,
        }
    }
}

/// A set of algs: those a seat holds, or those a card names.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Algs(u8);

impl Algs {
    /// No alg: a seat that has proved nothing, or a card of raw words.
    pub const NONE: Algs = Algs(0);

    /// Every alg: for a reader with no seat to ask, such as the editor's
    /// library, which may hold a rote naming any alg (`study.md` section 3.1).
    pub const ALL: Algs = Algs(0b1111);

    /// The set with `alg` added.
    #[must_use]
    pub const fn with(self, alg: Alg) -> Algs {
        Algs(self.0 | alg.bit())
    }

    /// Whether the set holds `alg`.
    #[must_use]
    pub const fn holds(self, alg: Alg) -> bool {
        self.0 & alg.bit() != 0
    }

    /// The algs among `licences`: a seat's held licences, read as algs.
    #[must_use]
    pub fn of_licences(
        licences: impl IntoIterator<Item = pharmakos_proto::gp::v1::Licence>,
    ) -> Algs {
        let mut held = Algs::NONE;
        for licence in licences {
            for alg in Alg::ALL {
                if alg.licence() == licence {
                    held = held.with(alg);
                }
            }
        }
        held
    }

    /// The first alg of `needed`, in the line's order, that this set does not
    /// hold, or `None` when it holds them all.
    #[must_use]
    pub fn first_missing(self, needed: Algs) -> Option<Alg> {
        Alg::ALL
            .into_iter()
            .find(|alg| needed.holds(*alg) && !self.holds(*alg))
    }

    /// The algs of the set, in the line's order.
    pub fn iter(self) -> impl Iterator<Item = Alg> {
        Alg::ALL.into_iter().filter(move |alg| self.holds(*alg))
    }
}

impl Card {
    /// Whether the card acts on a mark as no card may (M6, `study.md` section
    /// 3.7): it marks what its machine read off the network, which would pass
    /// another Stake's word on as this one's own and keep the mark alive with
    /// nobody looking; or it fires at an unconfirmed contact. Such a card is
    /// refused wherever a rote is taken: at the seal (`E0531`), in a layout
    /// and in a save.
    #[must_use]
    pub const fn misuses_a_mark(self) -> bool {
        match self.when {
            Reading::UnconfirmedInRange => match self.act {
                Act::Fire(_) | Act::Mark => true,
                Act::HoldFire => false,
            },
            Reading::MarkedInRange => match self.act {
                Act::Mark => true,
                Act::Fire(_) | Act::HoldFire => false,
            },
            Reading::MotionInArc
            | Reading::Answered
            | Reading::UnansweredInArc
            | Reading::MotionInReach
            | Reading::UnansweredInReach
            | Reading::StrangerInHolding
            | Reading::StructureInSight => false,
        }
    }

    /// Whether the card acts on an enemy structure or Stake in its machine's
    /// sight as no card may (M7, `sensing.md` section 4.1): it does anything
    /// but mark it. No direct-fire card fires on a structure, and a mortar
    /// fires on one only where a mark names its place, so a card that would
    /// fire, or that would hold a gun for a building that never leaves, is
    /// refused wherever a rote is taken: at the seal (`E0532`), in a layout
    /// and in a save.
    #[must_use]
    pub const fn acts_on_a_structure(self) -> bool {
        match self.when {
            Reading::StructureInSight => match self.act {
                Act::Fire(_) | Act::HoldFire => true,
                Act::Mark => false,
            },
            Reading::MotionInArc
            | Reading::Answered
            | Reading::UnansweredInArc
            | Reading::MarkedInRange
            | Reading::MotionInReach
            | Reading::UnansweredInReach
            | Reading::StrangerInHolding
            | Reading::UnconfirmedInRange => false,
        }
    }

    /// The algs the card names: arming for `stranger_in_holding`, and for a
    /// fire card its check's and its chooser's (`study.md` section 3.1).
    #[must_use]
    pub const fn algs(self) -> Algs {
        let mut needed = Algs::NONE;
        if let Some(alg) = self.when.alg() {
            needed = needed.with(alg);
        }
        if let Act::Fire(shot) = self.act {
            if let Some(alg) = shot.check.alg() {
                needed = needed.with(alg);
            }
            if let Some(alg) = shot.choose.alg() {
                needed = needed.with(alg);
            }
        }
        needed
    }
}

/// The alg a card word needs, by the schema's names for it (M5's `study2`):
/// a value of a fire card's check or chooser (`gp.v1.Fire.Check`,
/// `gp.v1.Fire.Chooser`: `"CLEAR_BLAST"`), or an arm of `gp.v1.Reading`
/// (`"stranger_in_holding"`); `None` for a raw word, an enum's unspecified
/// zero and every name this build does not define. The vocabulary's locks
/// read it, word by word, as [`Card::algs`] reads a whole card.
#[must_use]
pub fn word_alg(full_name: &str, name: &str) -> Option<Alg> {
    match full_name {
        "gp.v1.Fire.Check" => Check::ALL
            .into_iter()
            .find(|check| check.wire_name() == Some(name))
            .and_then(Check::alg),
        "gp.v1.Fire.Chooser" => Chooser::ALL
            .into_iter()
            .find(|chooser| chooser.wire_name() == Some(name))
            .and_then(Chooser::alg),
        "gp.v1.Reading" => (1..=u8::MAX)
            .map_while(Reading::from_id)
            .find(|reading| reading.wire_name() == name)
            .and_then(Reading::alg),
        _ => None,
    }
}

/// The lock a card reads on `machine` at a Stake whose grade in force is
/// `in_force`, for a seat holding the algs `held`: `Ok` when it may run, else
/// the first lock it fails, the level before the grade and the grade before
/// the alg.
///
/// # Errors
///
/// [`Locked`], the lock the card fails.
pub fn lock(
    machine: Machine,
    card: Card,
    in_force: crate::holdfast::Grade,
    held: Algs,
) -> Result<(), Locked> {
    if !machine.reads(card.when) {
        return Err(Locked::Level(Unread {
            reading: card.when.wire_name(),
            twin: card.when.twin().wire_name(),
        }));
    }
    let needs = card.needs();
    if needs > in_force {
        return Err(Locked::Grade { needs, in_force });
    }
    if let Some(alg) = held.first_missing(card.algs()) {
        return Err(Locked::Alg(alg));
    }
    Ok(())
}

/// A reading a machine's sensor does not read, by its JSON name, and its
/// twin, the reading of the other sensor that says the same thing: an arc's
/// reading and a reach's pair one to one (decisions-log item 299).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unread {
    /// The reading the card wrote.
    pub reading: &'static str,
    /// What the machine's own sensor reads in its place: `E0522`'s fix.
    pub twin: &'static str,
}

/// The sim's reading for a reading of the wire. Every arm maps: the wire's
/// readings and the sim's are one list.
#[must_use]
pub const fn reading_of(reading: pharmakos_proto::gp::v1::reading::Reading) -> Reading {
    use pharmakos_proto::gp::v1::reading::Reading as Wire;
    match reading {
        Wire::MotionInArc(_) => Reading::MotionInArc,
        Wire::Answered(_) => Reading::Answered,
        Wire::UnansweredInArc(_) => Reading::UnansweredInArc,
        Wire::MarkedInRange(_) => Reading::MarkedInRange,
        Wire::MotionInReach(_) => Reading::MotionInReach,
        Wire::UnansweredInReach(_) => Reading::UnansweredInReach,
        Wire::StrangerInHolding(_) => Reading::StrangerInHolding,
        Wire::UnconfirmedInRange(_) => Reading::UnconfirmedInRange,
        Wire::StructureInSight(_) => Reading::StructureInSight,
    }
}

/// The reading `machine` does not read, with its twin
/// ([`Machine::unread_readings`]), or `None` when it reads it: the level arm
/// of [`lock`], on the wire's reading.
#[must_use]
pub fn off_the_sensor(
    machine: Machine,
    reading: pharmakos_proto::gp::v1::reading::Reading,
) -> Option<Unread> {
    let reading = reading_of(reading);
    (!machine.reads(reading)).then_some(Unread {
        reading: reading.wire_name(),
        twin: reading.twin().wire_name(),
    })
}

/// Why a playbook's card has no card of the sim's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CardFault {
    /// No `when` block.
    WhenMissing,
    /// A `when` block with no reading set.
    ReadingUnset,
    /// No `act` block.
    ActMissing,
    /// An `act` block with no action set.
    ActionUnset,
    /// A `fire` whose `check` is a number the schema does not name: a binary
    /// decode's, since a JSON load refuses an unknown name.
    CheckUnknown(i32),
    /// A `fire` whose `choose` is a number the schema does not name.
    ChooserUnknown(i32),
}

/// The sim's card for a playbook's card: the one mapping the compile, the
/// verifier and the editor's prose all read, so the three never disagree on
/// what a card says or the grade it needs (decisions-log item 299).
/// `every_reading_is_read_by_some_machine` fails the day a reading is added
/// that no machine reads.
///
/// # Errors
///
/// A [`CardFault`] naming the block that is missing or unset.
pub fn card_of(card: &pharmakos_proto::gp::v1::Card) -> Result<Card, CardFault> {
    use pharmakos_proto::gp::v1::card_action::Action as WireAct;
    let reading = card
        .when
        .as_ref()
        .ok_or(CardFault::WhenMissing)?
        .reading
        .as_ref()
        .ok_or(CardFault::ReadingUnset)?;
    let when = reading_of(*reading);
    let act = match card
        .act
        .as_ref()
        .ok_or(CardFault::ActMissing)?
        .action
        .as_ref()
        .ok_or(CardFault::ActionUnset)?
    {
        WireAct::Fire(fire) => Act::Fire(Shot {
            check: u8::try_from(fire.check)
                .ok()
                .and_then(Check::from_id)
                .ok_or(CardFault::CheckUnknown(fire.check))?,
            choose: u8::try_from(fire.choose)
                .ok()
                .and_then(Chooser::from_id)
                .ok_or(CardFault::ChooserUnknown(fire.choose))?,
        }),
        WireAct::HoldFire(_) => Act::HoldFire,
        WireAct::Mark(_) => Act::Mark,
    };
    Ok(Card { when, act })
}

/// The algs a wire card's words name, word by word (M5's `study2`): its
/// reading's, its fire check's and its chooser's, each read on its own, so a
/// card [`card_of`] refuses for another word still names the alg a word of it
/// needs. A word this build does not define names no alg; [`card_of`] is what
/// refuses it.
#[must_use]
pub fn named_algs(card: &pharmakos_proto::gp::v1::Card) -> Algs {
    use pharmakos_proto::gp::v1::card_action::Action as WireAct;
    let reading = card
        .when
        .as_ref()
        .and_then(|when| when.reading.as_ref())
        .and_then(|reading| reading_of(*reading).alg());
    let (check, choose) = match card.act.as_ref().and_then(|act| act.action.as_ref()) {
        Some(WireAct::Fire(fire)) => (
            u8::try_from(fire.check)
                .ok()
                .and_then(Check::from_id)
                .and_then(Check::alg),
            u8::try_from(fire.choose)
                .ok()
                .and_then(Chooser::from_id)
                .and_then(Chooser::alg),
        ),
        Some(WireAct::HoldFire(_) | WireAct::Mark(_)) | None => (None, None),
    };
    [reading, check, choose]
        .into_iter()
        .flatten()
        .fold(Algs::NONE, Algs::with)
}

/// One stored card: the beacon and the machine its rote is for, and the
/// card.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct RoteRow {
    /// The beacon the rote was installed at.
    pub beacon: BeaconId,
    /// The machine it is for, by [`Machine::id`].
    pub kind: u8,
    /// The card.
    pub card: Card,
}

/// Why an install was not stored.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RoteRefusal {
    /// The rote has no card, or more than [`MAX_ROTE_CARDS`].
    CardCount,
    /// A card holds its shot to a check its machine's gun does not fit
    /// ([`Check::fits`]; `E0525`), which the compile refuses too.
    CheckOffTheGun,
    /// A card marks what the network marked, or fires at an unconfirmed
    /// contact ([`Card::misuses_a_mark`]; `E0531`), which the compile refuses
    /// too.
    MisusesAMark,
    /// A card does anything but mark an enemy structure in its machine's
    /// sight ([`Card::acts_on_a_structure`]; `E0532`), which the compile
    /// refuses too.
    ActsOnAStructure,
    /// The table has no room left, which its reservation rules out.
    NoRoom,
}

/// Every installed rote, card by card, grouped by `(beacon, machine)` in
/// ascending order with each group's cards in the order they are read.
///
/// Hashed state: an install changes what a machine does. Reserved once for
/// every beacon a match may hold, so an install inside a tick allocates
/// nothing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RoteTable {
    rows: Reserved<RoteRow>,
    room: usize,
}

/// Which rote a machine runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Runs {
    /// The one installed at its beacon for it, or its kind's basic one while
    /// none is.
    Installed,
    /// Its kind's basic one, whatever is installed: the machine is stripped
    /// (M6's `tamp0`; [`crate::tamper`]).
    Basic,
}

impl Runs {
    /// What a machine runs, by whether it is stripped.
    #[must_use]
    pub const fn of(stripped: bool) -> Runs {
        if stripped {
            Runs::Basic
        } else {
            Runs::Installed
        }
    }
}

impl RoteTable {
    /// An empty table with room for one rote of each machine ([`MACHINES`])
    /// at each of `beacons` beacons.
    #[must_use]
    pub fn with_room(beacons: usize) -> RoteTable {
        let room = beacons
            .saturating_mul(MACHINES.len())
            .saturating_mul(MAX_ROTE_CARDS);
        RoteTable {
            rows: Reserved::with_capacity(room),
            room,
        }
    }

    /// Every stored card, in the table's order.
    #[must_use]
    pub fn rows(&self) -> &[RoteRow] {
        &self.rows
    }

    /// Whether nothing is installed anywhere.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The cards installed at `beacon` for `machine`, in the order they are
    /// read: empty when nothing was installed there for it.
    pub fn installed(&self, beacon: BeaconId, machine: Machine) -> impl Iterator<Item = Card> + '_ {
        let kind = machine.id();
        let from = self
            .rows
            .partition_point(move |row| (row.beacon.raw(), row.kind) < (beacon.raw(), kind));
        self.rows
            .iter()
            .skip(from)
            .take_while(move |row| row.beacon == beacon && row.kind == kind)
            .map(|row| row.card)
    }

    /// The card at `index` (from 0) of the rote `machine` homed to `beacon`
    /// runs: the installed one's, otherwise its machine's basic rote's, and
    /// the basic rote's whatever is installed for a machine that is stripped
    /// (`runs`).
    #[must_use]
    pub fn card(
        &self,
        beacon: BeaconId,
        machine: Machine,
        runs: Runs,
        index: usize,
    ) -> Option<Card> {
        let mut installed = self.installed(beacon, machine).peekable();
        if runs == Runs::Installed && installed.peek().is_some() {
            installed.nth(index)
        } else {
            machine.basic().get(index).copied()
        }
    }

    /// Whether the rote `machine` homed to `beacon` runs holds no card that
    /// fires but on a stranger in its holding: the machine stands down, and
    /// an armed structure draws its idle draw (`study.md` section 5;
    /// decisions-log item 299 (5)), except on a tick it arms ([`Self::arms`]).
    /// Read whatever the grade in force, so a gun whose firing cards are all
    /// locked still draws its whole draw: it would fire once its Stake rose.
    #[must_use]
    pub fn stands_down(&self, beacon: BeaconId, machine: Machine, runs: Runs) -> bool {
        (0..MAX_ROTE_CARDS)
            .map_while(|index| self.card(beacon, machine, runs, index))
            .all(|card| !card.act.fires() || card.when == Reading::StrangerInHolding)
    }

    /// Whether the rote `machine` homed to `beacon` runs holds a card that
    /// fires on a stranger in its holding: a stood-down gun that arms itself
    /// (the arming alg; `study.md` section 3.1).
    #[must_use]
    pub fn arms(&self, beacon: BeaconId, machine: Machine, runs: Runs) -> bool {
        (0..MAX_ROTE_CARDS)
            .map_while(|index| self.card(beacon, machine, runs, index))
            .any(|card| card.act.fires() && card.when == Reading::StrangerInHolding)
    }

    /// The most cards the table holds.
    #[must_use]
    pub const fn room(&self) -> usize {
        self.room
    }

    /// Install `cards` at `beacon` for `machine`, replacing whatever was
    /// there: nothing merges.
    ///
    /// # Errors
    ///
    /// [`RoteRefusal`], changing nothing.
    pub fn install(
        &mut self,
        beacon: BeaconId,
        machine: Machine,
        cards: &[Card],
    ) -> Result<(), RoteRefusal> {
        if cards.is_empty() || cards.len() > MAX_ROTE_CARDS {
            return Err(RoteRefusal::CardCount);
        }
        let id = machine.id();
        let held = self
            .rows
            .iter()
            .filter(|row| row.beacon == beacon && row.kind == id)
            .count();
        let after = self
            .rows
            .len()
            .saturating_sub(held)
            .saturating_add(cards.len());
        if after > self.room {
            return Err(RoteRefusal::NoRoom);
        }
        self.rows
            .retain(|row| !(row.beacon == beacon && row.kind == id));
        let mut at = self
            .rows
            .partition_point(|row| (row.beacon.raw(), row.kind) < (beacon.raw(), id));
        for card in cards {
            self.rows.insert(
                at,
                RoteRow {
                    beacon,
                    kind: id,
                    card: *card,
                },
            );
            at = at.saturating_add(1);
        }
        Ok(())
    }

    /// Drop every rote installed at `beacon`: a beacon that is gone.
    pub fn forget(&mut self, beacon: BeaconId) {
        self.rows.retain(|row| row.beacon != beacon);
    }

    /// Replace the table from a restored snapshot. `false`, changing nothing,
    /// when the rows are not grouped in ascending `(beacon, machine)` order, a
    /// group holds more than [`MAX_ROTE_CARDS`] cards, an id names no
    /// machine, or the rows do not fit the table's room.
    pub fn restore(&mut self, rows: &[RoteRow]) -> bool {
        if rows.len() > self.room {
            return false;
        }
        let mut run: usize = 0;
        let mut before: Option<(u32, u8)> = None;
        for row in rows {
            let key = (row.beacon.raw(), row.kind);
            let runs = Machine::from_id(row.kind).is_some();
            if !runs || before.is_some_and(|before| key < before) {
                return false;
            }
            run = if before == Some(key) {
                run.saturating_add(1)
            } else {
                1
            };
            if run > MAX_ROTE_CARDS {
                return false;
            }
            before = Some(key);
        }
        self.rows.clear();
        self.rows.extend_from_slice(rows);
        true
    }
}

/// Whether `to` lies in the quarter of the plane in front of a machine at
/// `from` that faces `facing`: quarter turns clockwise from north, seen from
/// above (0 north, +y; 1 east, +x; 2 south; 3 west), as
/// `BuildTarget.rotation_quarter_turns` reads on a `sentry` target.
///
/// The quarter is the points no further to either side than they are ahead:
/// its two edges, the diagonals, are inside, so the four facings together
/// cover the plane and a point on a diagonal is in two of them. The machine's
/// own column is in none: nothing is ahead of where it stands. Height is not
/// read here; the gun's range, which is, bounds the arc.
#[must_use]
pub fn in_quarter(facing: QuarterTurns, from: [Fx; 3], to: [Fx; 3]) -> bool {
    let [fx, fy, _] = from;
    let [tx, ty, _] = to;
    let dx = i64::from(tx.raw()).saturating_sub(i64::from(fx.raw()));
    let dy = i64::from(ty.raw()).saturating_sub(i64::from(fy.raw()));
    let (ahead, aside) = match facing.raw() {
        0 => (dy, dx),
        1 => (dx, dy),
        2 => (dy.saturating_neg(), dx),
        _ => (dx.saturating_neg(), dy),
    };
    ahead > 0 && aside.saturating_abs() <= ahead
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every reading is read by some machine, so `card_of` maps every
    /// reading of the wire; a card with no reading is refused by name.
    #[test]
    fn every_reading_is_read_by_some_machine() {
        use pharmakos_proto::gp::v1 as gp;
        use pharmakos_proto::gp::v1::reading::Reading as Wire;
        let readings = [
            Wire::MotionInArc(gp::MotionInArc {}),
            Wire::Answered(gp::Answered {}),
            Wire::UnansweredInArc(gp::UnansweredInArc {}),
            Wire::MarkedInRange(gp::MarkedInRange {}),
            Wire::MotionInReach(gp::MotionInReach {}),
            Wire::UnansweredInReach(gp::UnansweredInReach {}),
            Wire::StrangerInHolding(gp::StrangerInHolding {}),
            Wire::UnconfirmedInRange(gp::UnconfirmedInRange {}),
        ];
        for reading in readings {
            assert!(
                MACHINES
                    .iter()
                    .any(|&machine| off_the_sensor(machine, reading).is_none()),
                "{reading:?}"
            );
            let card = gp::Card {
                when: Some(gp::Reading {
                    reading: Some(reading),
                }),
                act: Some(gp::CardAction {
                    action: Some(gp::card_action::Action::Fire(gp::Fire::default())),
                }),
                ..gp::Card::default()
            };
            let Ok(mapped) = card_of(&card) else {
                panic!("{reading:?} maps");
            };
            assert_eq!(mapped.when, reading_of(reading));
            assert_eq!(Reading::from_id(mapped.when.id()), Some(mapped.when));
        }
        let empty = gp::Card::default();
        assert_eq!(card_of(&empty), Err(CardFault::WhenMissing));
    }

    /// A Sentry reads its arc and never its reach, a gun with no arc its
    /// reach and never an arc, and every machine a challenge answered and a
    /// mark (decisions-log item 299).
    #[test]
    fn each_machine_reads_only_what_its_sensor_sees() {
        use pharmakos_proto::gp::v1 as gp;
        use pharmakos_proto::gp::v1::reading::Reading as Wire;
        let readings = [
            (Wire::MotionInArc(gp::MotionInArc {}), "motion_in_arc", true),
            (
                Wire::UnansweredInArc(gp::UnansweredInArc {}),
                "unanswered_in_arc",
                true,
            ),
            (
                Wire::MotionInReach(gp::MotionInReach {}),
                "motion_in_reach",
                false,
            ),
            (
                Wire::UnansweredInReach(gp::UnansweredInReach {}),
                "unanswered_in_reach",
                false,
            ),
        ];
        for machine in MACHINES {
            let arc = machine.has_arc();
            assert_eq!(
                arc,
                machine == Machine::Structure(StructureKind::Sentry),
                "{machine:?}"
            );
            for (reading, name, of_the_arc) in &readings {
                let refused = off_the_sensor(machine, *reading);
                if *of_the_arc == arc {
                    assert_eq!(refused, None, "{machine:?} reads {name}");
                } else {
                    let Some(unread) = refused else {
                        panic!("{machine:?} refuses {name}, the other sensor's reading");
                    };
                    assert_eq!(unread.reading, *name, "{machine:?} does not read {name}");
                    assert!(machine.unread_readings().contains(name));
                    // The twin is a reading this machine reads.
                    let Some((twin, _, _)) =
                        readings.iter().find(|(_, other, _)| *other == unread.twin)
                    else {
                        panic!("{name}'s twin {} is a reading", unread.twin);
                    };
                    assert_eq!(
                        off_the_sensor(machine, *twin),
                        None,
                        "{machine:?} reads its twin"
                    );
                }
            }
            for shared in [
                Wire::Answered(gp::Answered {}),
                Wire::MarkedInRange(gp::MarkedInRange {}),
                Wire::UnconfirmedInRange(gp::UnconfirmedInRange {}),
            ] {
                assert_eq!(off_the_sensor(machine, shared), None, "{machine:?}");
            }
        }
    }

    /// The machines are the guns: the three armed kinds of structure and the
    /// core, each with an id no other holds, read back by its id and its wire
    /// name; no other kind is a machine (decisions-log item 299 (1)).
    #[test]
    fn the_machines_are_the_guns_each_with_its_own_id_and_name() {
        for kind in StructureKind::ALL {
            let armed = matches!(
                kind,
                StructureKind::Sentry | StructureKind::Autocannon | StructureKind::Mortar
            );
            assert_eq!(Machine::of_kind(kind).is_some(), armed, "{kind:?}");
            assert_ne!(kind.id(), Machine::CORE_ID, "{kind:?}");
            assert_eq!(basic(kind).is_empty(), !armed, "{kind:?}");
        }
        for (index, machine) in MACHINES.iter().enumerate() {
            assert_eq!(Machine::from_id(machine.id()), Some(*machine));
            assert_eq!(Machine::from_wire(machine.wire_name()), Some(*machine));
            assert!(
                MACHINES
                    .iter()
                    .skip(index + 1)
                    .all(|other| other.id() != machine.id())
            );
            assert_eq!(machine.basic().len(), 1, "{machine:?}");
            let [card] = machine.basic() else {
                panic!("{machine:?}'s basic rote is one card");
            };
            // A gun a Build target raises starts raw; the core's starts
            // stood down (decisions-log item 303).
            let raw = *machine != Machine::Core;
            assert_eq!(card.act.fires(), raw, "{machine:?}");
            assert!(machine.reads(card.when), "{machine:?}");
            assert_eq!(
                lock(*machine, *card, crate::holdfast::Grade::Unkeyed, Algs::NONE),
                Ok(())
            );
            let [held] = machine.stand_down() else {
                panic!("{machine:?}'s stand-down rote is one card");
            };
            assert_eq!(held.act, Act::HoldFire, "{machine:?}");
            assert!(machine.reads(held.when), "{machine:?}");
            assert_eq!(
                lock(*machine, *held, crate::holdfast::Grade::Unkeyed, Algs::NONE),
                Ok(())
            );
        }
        assert_eq!(Machine::from_wire("generator"), None);
        assert_eq!(Machine::from_wire("Core"), None);
        assert_eq!(Machine::from_id(StructureKind::Generator.id()), None);
    }

    /// The lock: the level before the grade, and the alg arm holds every
    /// shipped word.
    #[test]
    fn the_lock_reads_the_level_then_the_grade() {
        use crate::holdfast::Grade;
        let sentry = Machine::Structure(StructureKind::Sentry);
        let mortar = Machine::Structure(StructureKind::Mortar);
        let unanswered = Card {
            when: Reading::UnansweredInArc,
            act: Act::Fire(Shot::RAW),
        };
        assert_eq!(lock(sentry, unanswered, Grade::Vouched, Algs::NONE), Ok(()));
        assert_eq!(
            lock(sentry, unanswered, Grade::Unkeyed, Algs::NONE),
            Err(Locked::Grade {
                needs: Grade::Vouched,
                in_force: Grade::Unkeyed
            })
        );
        assert_eq!(
            lock(mortar, unanswered, Grade::Unkeyed, Algs::NONE),
            Err(Locked::Level(Unread {
                reading: "unanswered_in_arc",
                twin: "unanswered_in_reach"
            }))
        );
        for when in [
            Reading::MotionInArc,
            Reading::Answered,
            Reading::UnansweredInArc,
            Reading::MarkedInRange,
            Reading::MotionInReach,
            Reading::UnansweredInReach,
            Reading::UnconfirmedInRange,
            Reading::StructureInSight,
        ] {
            for act in [Act::Fire(Shot::RAW), Act::HoldFire, Act::Mark] {
                assert_eq!(Card { when, act }.algs(), Algs::NONE);
            }
        }
    }

    /// A machine marks only what its own sensor finds, and an unconfirmed
    /// contact informs and never commands: the one card that may read one
    /// holds its fire (M6, `study.md` section 3.7).
    #[test]
    fn no_card_marks_a_mark_and_only_a_hold_reads_an_unconfirmed_contact() {
        let acts = [Act::Fire(Shot::RAW), Act::HoldFire, Act::Mark];
        for when in (1..=u8::MAX).map_while(Reading::from_id) {
            for act in acts {
                assert_eq!(
                    Card { when, act }.misuses_a_mark(),
                    match when {
                        Reading::UnconfirmedInRange => act != Act::HoldFire,
                        Reading::MarkedInRange => act == Act::Mark,
                        _ => false,
                    },
                    "{when:?} {act:?}"
                );
                // And only a mark acts on a structure in sight (M7).
                assert_eq!(
                    Card { when, act }.acts_on_a_structure(),
                    when == Reading::StructureInSight && act != Act::Mark,
                    "{when:?} {act:?}"
                );
            }
        }
        assert_eq!(
            acts.map(Act::wire_name),
            ["fire", "hold_fire", "mark"],
            "the acts by their JSON names"
        );
    }

    /// The alg arm (M5, `study.md` section 3.1): a card naming an alg runs
    /// only for a seat that holds it, and the lock names the first alg it
    /// lacks, in the line's order; the grade is read before it.
    #[test]
    fn the_alg_lock_reads_the_seats_algs() {
        use crate::holdfast::Grade;
        let sentry = Machine::Structure(StructureKind::Sentry);
        let armed = Card {
            when: Reading::StrangerInHolding,
            act: Act::Fire(Shot {
                check: Check::ClearLine,
                choose: Chooser::NearestMyStake,
            }),
        };
        let needed = Algs::NONE
            .with(Alg::Arming)
            .with(Alg::ClearLine)
            .with(Alg::TargetChoice);
        assert_eq!(armed.algs(), needed);
        assert_eq!(
            lock(sentry, armed, Grade::Vouched, Algs::NONE),
            Err(Locked::Alg(Alg::Arming))
        );
        let some = Algs::NONE.with(Alg::Arming).with(Alg::TargetChoice);
        assert_eq!(
            lock(sentry, armed, Grade::Vouched, some),
            Err(Locked::Alg(Alg::ClearLine))
        );
        assert_eq!(lock(sentry, armed, Grade::Vouched, needed), Ok(()));
        assert_eq!(lock(sentry, armed, Grade::Vouched, Algs::ALL), Ok(()));
        assert_eq!(
            lock(sentry, armed, Grade::Unkeyed, needed),
            Err(Locked::Grade {
                needs: Grade::Vouched,
                in_force: Grade::Unkeyed
            })
        );
        let held = Algs::of_licences([
            pharmakos_proto::gp::v1::Licence::ResonanceSpire,
            pharmakos_proto::gp::v1::Licence::ClearBlast,
            pharmakos_proto::gp::v1::Licence::KinTag,
            pharmakos_proto::gp::v1::Licence::KinNetwork,
            pharmakos_proto::gp::v1::Licence::SensorSpire,
            pharmakos_proto::gp::v1::Licence::RadioMast,
        ]);
        assert_eq!(held, Algs::NONE.with(Alg::ClearBlast));
        assert_eq!(held.iter().collect::<Vec<_>>(), [Alg::ClearBlast]);
    }

    /// Every fire card's act id round-trips, the raw shot keeps id 1 as
    /// every rote before M5 wrote it, and no two shots share an id.
    #[test]
    fn every_shot_has_its_own_act_id_and_the_raw_one_keeps_1() {
        assert_eq!(Act::Fire(Shot::RAW).id(), 1);
        assert_eq!(Act::from_id(1), Some(Act::Fire(Shot::RAW)));
        let mut seen = Vec::new();
        for check in Check::ALL {
            for choose in Chooser::ALL {
                let act = Act::Fire(Shot { check, choose });
                let id = act.id();
                assert_eq!(Act::from_id(id), Some(act), "{act:?}");
                assert!(!seen.contains(&id), "{act:?} reuses {id}");
                assert!(![2, 3].contains(&id), "{act:?} takes a plain word's id");
                seen.push(id);
            }
        }
        assert_eq!(Act::from_id(SHOT_BIT), None);
        assert_eq!(Act::from_id(SHOT_BIT | (3 << 2)), None);
        assert_eq!(Act::from_id(0x30), None);
        assert_eq!(Act::from_id(0), None);
    }

    /// A rote whose every firing card fires on a stranger in its holding
    /// stands down, and arms; one card that fires on anything else does not
    /// stand down.
    #[test]
    fn an_arming_rote_stands_down_and_arms() {
        let sentry = Machine::Structure(StructureKind::Sentry);
        let beacon = BeaconId::new(1);
        let arming = Card {
            when: Reading::StrangerInHolding,
            act: Act::Fire(Shot::RAW),
        };
        let mut table = RoteTable::with_room(8);
        table
            .install(beacon, sentry, &[arming, SENTRY_STAND_DOWN[0]])
            .unwrap_or_else(|error| panic!("{error:?}"));
        assert!(table.stands_down(beacon, sentry, Runs::Installed));
        assert!(table.arms(beacon, sentry, Runs::Installed));
        table
            .install(beacon, sentry, &[arming, SENTRY_BASIC[0]])
            .unwrap_or_else(|error| panic!("{error:?}"));
        assert!(!table.stands_down(beacon, sentry, Runs::Installed));
        assert!(table.arms(beacon, sentry, Runs::Installed));
        table
            .install(beacon, sentry, &SENTRY_STAND_DOWN)
            .unwrap_or_else(|error| panic!("{error:?}"));
        assert!(table.stands_down(beacon, sentry, Runs::Installed));
        assert!(!table.arms(beacon, sentry, Runs::Installed));
    }

    /// A stripped machine reads its kind's basic rote whatever its Stake
    /// holds for the kind, and its neighbours at that Stake read theirs.
    #[test]
    fn a_stripped_machine_reads_the_basic_rote_under_any_install() {
        let beacon = BeaconId::new(1);
        for kind in [
            StructureKind::Sentry,
            StructureKind::Autocannon,
            StructureKind::Mortar,
        ] {
            let machine = Machine::Structure(kind);
            let mut table = RoteTable::with_room(8);
            let before = table.card(beacon, machine, Runs::Basic, 0);
            assert!(before.is_some(), "{kind:?}");
            table
                .install(beacon, machine, machine.stand_down())
                .unwrap_or_else(|error| panic!("{error:?}"));
            assert!(table.stands_down(beacon, machine, Runs::of(false)));
            assert!(!table.stands_down(beacon, machine, Runs::of(true)));
            assert_eq!(table.card(beacon, machine, Runs::Basic, 0), before);
            assert_ne!(table.card(beacon, machine, Runs::Installed, 0), before);
        }
    }

    fn at(x: i16, y: i16) -> [Fx; 3] {
        [Fx::from_voxels(x), Fx::from_voxels(y), Fx::from_voxels(0)]
    }

    fn turns(n: u32) -> QuarterTurns {
        QuarterTurns::new(n).unwrap_or_else(|| panic!("{n} is no quarter turn"))
    }

    /// A facing, then a column straight ahead, on each diagonal and just
    /// outside one.
    type Case = (u32, [i16; 2], [i16; 2], [i16; 2], [i16; 2]);

    #[test]
    fn each_facing_covers_its_own_quarter_edges_included() {
        let here = at(10, 10);
        let cases: [Case; 4] = [
            (0, [10, 14], [6, 14], [14, 14], [15, 14]),
            (1, [14, 10], [14, 14], [14, 6], [14, 15]),
            (2, [10, 6], [14, 6], [6, 6], [5, 6]),
            (3, [6, 10], [6, 6], [6, 14], [6, 15]),
        ];
        for (facing, ahead, left, right, outside) in cases {
            let facing = turns(facing);
            assert!(in_quarter(facing, here, at(ahead[0], ahead[1])));
            assert!(in_quarter(facing, here, at(left[0], left[1])));
            assert!(in_quarter(facing, here, at(right[0], right[1])));
            assert!(!in_quarter(facing, here, at(outside[0], outside[1])));
        }
    }

    #[test]
    fn nothing_behind_or_on_the_machines_own_column_is_in_the_quarter() {
        let here = at(10, 10);
        for facing in 0..4 {
            let facing = turns(facing);
            assert!(!in_quarter(facing, here, here));
        }
        assert!(!in_quarter(turns(0), here, at(10, 6)));
        assert!(!in_quarter(turns(1), here, at(6, 10)));
        assert!(!in_quarter(turns(2), here, at(10, 14)));
        assert!(!in_quarter(turns(3), here, at(14, 10)));
    }

    #[test]
    fn the_four_quarters_cover_every_point_but_the_machines_own() {
        let here = at(0, 0);
        for x in -6_i16..=6 {
            for y in -6_i16..=6 {
                let covered = (0..4)
                    .filter(|facing| in_quarter(turns(*facing), here, at(x, y)))
                    .count();
                let expected = if x == 0 && y == 0 {
                    0
                } else if x.abs() == y.abs() {
                    2
                } else {
                    1
                };
                assert_eq!(covered, expected, "({x}, {y})");
            }
        }
    }

    fn beacon(n: u32) -> BeaconId {
        BeaconId::new(n)
    }

    #[test]
    fn a_machine_runs_the_installed_rote_or_its_kinds_basic_one() {
        let mut table = RoteTable::with_room(4);
        let sentry = Machine::Structure(StructureKind::Sentry);
        assert_eq!(
            table.card(beacon(1), sentry, Runs::Installed, 0),
            Some(SENTRY_BASIC[0])
        );
        assert_eq!(table.card(beacon(1), sentry, Runs::Installed, 1), None);
        assert_eq!(
            table.card(beacon(1), Machine::Core, Runs::Installed, 0),
            Some(REACH_STAND_DOWN[0])
        );
        // The core's gun starts stood down (decisions-log item 303), and a
        // raised gun starts raw.
        assert!(table.stands_down(beacon(1), Machine::Core, Runs::Installed));
        assert!(!table.stands_down(beacon(1), sentry, Runs::Installed));
        assert!(!table.stands_down(
            beacon(1),
            Machine::Structure(StructureKind::Autocannon),
            Runs::Installed
        ));
        let two = [SENTRY_BASIC[0], SENTRY_BASIC[0]];
        table
            .install(beacon(1), sentry, &two)
            .unwrap_or_else(|refusal| panic!("the table has room: {refusal:?}"));
        assert_eq!(
            table.card(beacon(1), sentry, Runs::Installed, 1),
            Some(two[1])
        );
        assert_eq!(table.card(beacon(1), sentry, Runs::Installed, 2), None);
        // Another beacon's machines still run the basic rote.
        assert_eq!(table.card(beacon(2), sentry, Runs::Installed, 1), None);
        // A rote that holds a firing card arms the core; its stand-down rote
        // stands it down again.
        table
            .install(beacon(1), Machine::Core, &REACH_BASIC)
            .unwrap_or_else(|refusal| panic!("the table has room: {refusal:?}"));
        assert!(!table.stands_down(beacon(1), Machine::Core, Runs::Installed));
        table
            .install(beacon(1), Machine::Core, Machine::Core.stand_down())
            .unwrap_or_else(|refusal| panic!("the table has room: {refusal:?}"));
        assert!(table.stands_down(beacon(1), Machine::Core, Runs::Installed));
        assert!(!table.stands_down(beacon(1), sentry, Runs::Installed));
    }

    /// Each machine of a beacon holds a rote of its own: the room is one rote
    /// of every machine at every beacon.
    #[test]
    fn every_machine_of_every_beacon_holds_a_whole_rote() {
        let mut table = RoteTable::with_room(2);
        let full = [REACH_BASIC[0]; MAX_ROTE_CARDS];
        for at in [1, 2] {
            for machine in MACHINES {
                table
                    .install(beacon(at), machine, &full)
                    .unwrap_or_else(|refusal| panic!("the table has room: {refusal:?}"));
            }
        }
        assert_eq!(table.rows().len(), table.room());
        assert_eq!(
            table.install(beacon(3), Machine::Core, &[REACH_BASIC[0]]),
            Err(RoteRefusal::NoRoom)
        );
    }

    #[test]
    fn an_install_replaces_and_the_table_stays_grouped_in_order() {
        let mut table = RoteTable::with_room(4);
        let sentry = Machine::Structure(StructureKind::Sentry);
        let one = [SENTRY_BASIC[0]];
        let three = [SENTRY_BASIC[0]; 3];
        table
            .install(beacon(3), sentry, &three)
            .unwrap_or_else(|refusal| panic!("the table has room: {refusal:?}"));
        table
            .install(beacon(1), sentry, &one)
            .unwrap_or_else(|refusal| panic!("the table has room: {refusal:?}"));
        table
            .install(beacon(3), sentry, &one)
            .unwrap_or_else(|refusal| panic!("the table has room: {refusal:?}"));
        let keys: Vec<u32> = table.rows().iter().map(|row| row.beacon.raw()).collect();
        assert_eq!(keys, vec![1, 3]);
        table.forget(beacon(1));
        assert_eq!(table.rows().len(), 1);
        let kept = table.rows().to_vec();
        let mut other = RoteTable::with_room(4);
        assert!(other.restore(&kept));
        assert_eq!(other, table);
    }

    #[test]
    fn an_install_with_no_card_or_too_many_is_refused_and_changes_nothing() {
        let mut table = RoteTable::with_room(1);
        let sentry = Machine::Structure(StructureKind::Sentry);
        assert_eq!(
            table.install(beacon(1), sentry, &[]),
            Err(RoteRefusal::CardCount)
        );
        let many = [SENTRY_BASIC[0]; MAX_ROTE_CARDS + 1];
        assert_eq!(
            table.install(beacon(1), sentry, &many),
            Err(RoteRefusal::CardCount)
        );
        let full = [SENTRY_BASIC[0]; MAX_ROTE_CARDS];
        for machine in MACHINES {
            table
                .install(beacon(1), machine, &full)
                .unwrap_or_else(|refusal| panic!("the table has room: {refusal:?}"));
        }
        assert_eq!(
            table.install(beacon(2), sentry, &[SENTRY_BASIC[0]]),
            Err(RoteRefusal::NoRoom)
        );
        assert_eq!(table.rows().len(), MACHINES.len() * MAX_ROTE_CARDS);
    }

    #[test]
    fn a_restore_refuses_rows_out_of_order_or_past_a_rotes_length() {
        let sentry = StructureKind::Sentry.id();
        let row = |b: u32, kind: u8| RoteRow {
            beacon: beacon(b),
            kind,
            card: SENTRY_BASIC[0],
        };
        let mut table = RoteTable::with_room(4);
        assert!(!table.restore(&[row(2, sentry), row(1, sentry)]));
        assert!(!table.restore(&[row(1, StructureKind::Generator.id())]));
        assert!(!table.restore(&[row(1, 200)]));
        assert!(table.restore(&[row(1, Machine::CORE_ID), row(1, sentry)]));
        assert!(table.restore(&[]));
        let long = vec![row(1, sentry); MAX_ROTE_CARDS + 1];
        assert!(!table.restore(&long));
        assert!(table.is_empty());
    }

    /// A shot held to an alg needs Vouched, and one that takes a marked
    /// contact first Commissioned: an Unkeyed Stake runs raw words only
    /// (`study.md` section 3.1; the review of PR 371).
    #[test]
    fn a_shot_held_to_an_alg_needs_a_keyed_stake() {
        use crate::holdfast::Grade;
        let sentry = Machine::Structure(StructureKind::Sentry);
        let all = Algs::NONE
            .with(Alg::ClearLine)
            .with(Alg::ClearBlast)
            .with(Alg::TargetChoice)
            .with(Alg::Arming);
        let shot = |check, choose| Card {
            when: Reading::MotionInArc,
            act: Act::Fire(Shot { check, choose }),
        };
        assert_eq!(shot(Check::None, Chooser::Nearest).needs(), Grade::Unkeyed);
        for card in [
            shot(Check::ClearLine, Chooser::Nearest),
            shot(Check::None, Chooser::FurthestFromOwn),
            shot(Check::None, Chooser::NearestMyStake),
        ] {
            assert_eq!(card.needs(), Grade::Vouched);
            assert!(matches!(
                lock(sentry, card, Grade::Unkeyed, all),
                Err(Locked::Grade { .. })
            ));
            assert_eq!(lock(sentry, card, Grade::Vouched, all), Ok(()));
        }
        let marked = shot(Check::None, Chooser::MarkedFirst);
        assert_eq!(marked.needs(), Grade::Commissioned);
        assert!(matches!(
            lock(sentry, marked, Grade::Vouched, all),
            Err(Locked::Grade { .. })
        ));
    }

    /// A card's words are read for algs one by one, so a card `card_of`
    /// refuses for one word still names the alg another word needs (M5's
    /// `study2`); a raw card names none.
    #[test]
    fn named_algs_reads_each_word_on_its_own() {
        use pharmakos_proto::gp::v1 as gp;
        use pharmakos_proto::gp::v1::card_action::Action as WireAct;
        use pharmakos_proto::gp::v1::reading::Reading as Wire;
        let card = |reading: Option<Wire>, check: i32, choose: i32| gp::Card {
            label: String::new(),
            when: Some(gp::Reading { reading }),
            act: Some(gp::CardAction {
                action: Some(WireAct::Fire(gp::Fire { check, choose })),
            }),
        };
        let clear_blast = i32::from(Check::ClearBlast.id());
        let unknown = 99;
        let refused = card(
            Some(Wire::MotionInArc(gp::MotionInArc {})),
            clear_blast,
            unknown,
        );
        assert!(card_of(&refused).is_err());
        assert_eq!(
            named_algs(&refused).iter().collect::<Vec<_>>(),
            vec![Alg::ClearBlast]
        );
        let stranger = card(
            Some(Wire::StrangerInHolding(gp::StrangerInHolding {})),
            0,
            i32::from(Chooser::MarkedFirst.id()),
        );
        assert_eq!(
            named_algs(&stranger).iter().collect::<Vec<_>>(),
            vec![Alg::Arming, Alg::TargetChoice]
        );
        let raw = card(Some(Wire::MotionInArc(gp::MotionInArc {})), 0, 0);
        assert_eq!(named_algs(&raw), Algs::NONE);
        assert_eq!(named_algs(&gp::Card::default()), Algs::NONE);
    }
}
