// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The private lines a seat has not been told yet (M7's `sense1b3`;
//! `docs/design/sensing.md`, section 7).
//!
//! A line about what a machine of a seat's did or saw is news that machine
//! brings. While the machine is out of touch the line is **held**, its place and
//! its names as the machine knew them, and it is told when the machine is in
//! touch again, or as a Push closes with the seat's commander standing by the
//! Stake that holds it. What falls with the last Stake or unit that knew it is
//! never told.
//!
//! Which lines wait, and for whom, is one table, [`placing`]. A line that waits
//! holds up to two parts ([`Part`]):
//!
//! * **the seat's own state**: what it lost, what was stripped, that an attack is
//!   over. A seat knows its own state in a Lull (decisions-log item 351 (4)), so
//!   this part is told there, with no place, or once the seat is told that the
//!   Stake or the unit that held it fell;
//! * **the enemy's part**: what of an enemy's was hit, seen or marked, and where.
//!   It waits for the machine, across a Lull and through a save.
//!
//! The queue is the gateway's own: it is never hashed, and a save carries it
//! beside the last Push's feed ([`crate::surface::last_push`]).

use std::collections::BTreeMap;

use pharmakos_proto::gp::v1::Licence;
use pharmakos_sim::events::{CardSkipped, Event, EventKind, KillingShot};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::quantity::Tick;
use pharmakos_sim::runner::MatchPhase;
use pharmakos_sim::sight::Target;
use pharmakos_sim::sight::rows::Height;
use pharmakos_sim::tables::{BeaconId, SeatId, UnitId, UnitKind};
use pharmakos_sim::tamper::Mark;
use pharmakos_sim::world::World;

use crate::error::Error;
use crate::fog::{FogPolicy, Viewer};
use crate::own::{self, LastTold};

/// How many lines the gateway holds for one seat. Past it the oldest line that
/// tells of an enemy goes first, then the oldest, and each is counted.
///
// PLACEHOLDER: the lines held for a seat, 256 — owner, at S4's stage demo
pub const HELD_LINES_A_SEAT: usize = 256;

/// When a line of the sim's is told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Placing {
    /// No one seat's: fog decides it, or everybody is told.
    World,
    /// As it happens: the commander's own acts, its playbook, the seat's power
    /// and money, and what is already told late by the sim.
    Live,
    /// Once a machine that knows of it is in touch.
    Held(Machine, Part),
}

/// The machine whose news a held line is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Machine {
    /// The line's subject: a unit itself, and a Stake or a building's Stake.
    Subject,
    /// Any raider of the force of the Attack Stake the line is about.
    Force,
    /// The scout the sim names ([`Event::knower`]).
    Scout,
    /// The machine whose killing shot the credit is for.
    Shot,
    /// None: the line is of a loss, its subject, and waits until the seat knows
    /// of it.
    Loss,
}

/// Whose part of a held line it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    /// The seat's own state, whole.
    Own,
    /// The enemy's, whole.
    Enemy,
    /// The seat's own state, and more of an enemy's that waits longer.
    Both,
}

/// When `event`'s line is told: one arm a kind, so that a kind added to the
/// sim's bus is placed before it is told.
///
/// Kinds whose value says whose the other thing was are placed by it: a
/// friendly kill is the seat's own loss, a kill of an enemy's is not. A value
/// this build cannot read is placed with the enemy's.
#[must_use]
#[allow(
    clippy::too_many_lines,
    reason = "one arm per sim event kind, which is the point: a kind added to the bus is placed here first"
)]
pub fn placing(event: &Event) -> Placing {
    use Machine::{Force, Loss, Scout, Shot, Subject};
    let own_or = |own: bool| if own { Part::Own } else { Part::Enemy };
    match event.kind {
        EventKind::MatchStarted
        | EventKind::LullOpened
        | EventKind::PushStarted
        | EventKind::SegmentEnded
        | EventKind::RecapOpened
        | EventKind::MatchEnded
        | EventKind::SeatEliminated
        | EventKind::FinalAudit
        | EventKind::BeaconDestroyed
        | EventKind::StructureRuined
        | EventKind::RuinBuried
        | EventKind::CommanderDied
        | EventKind::UnitSealedIn
        | EventKind::BeaconPlaced
        | EventKind::StructureCompleted
        | EventKind::UnitDestroyed
        | EventKind::StructureDestroyed
        | EventKind::ShellLanded
        | EventKind::WreckLeft
        | EventKind::WreckBuried
        | EventKind::RegionCollapsed
        | EventKind::AssetFell
        | EventKind::AssetRepaired
        | EventKind::GroundRefilled
        | EventKind::ChargePlanted
        | EventKind::ChargeDetonated
        | EventKind::SensorSpirePulsed => Placing::World,
        // The commander's playbook, and its acts by hand.
        EventKind::PlanSealed
        | EventKind::StepStarted
        | EventKind::StepCompleted
        | EventKind::StepSkipped
        | EventKind::StepFailed
        | EventKind::RuleFired
        | EventKind::RuleEnded
        | EventKind::ReflexFired
        | EventKind::ReflexCleared
        | EventKind::VisitStarted
        | EventKind::RowCommitted
        | EventKind::VisitEnded
        | EventKind::FallbackEngaged
        | EventKind::RoteInstalled
        | EventKind::SentryTurned
        | EventKind::StakeVouched
        | EventKind::StakeCommissioned
        | EventKind::StakeStruck
        | EventKind::StakeUnderwritten
        | EventKind::StakeCountersigned
        | EventKind::TamperDone
        | EventKind::TamperBroken
        | EventKind::StakeScanned
        // Power and money, and what they buy.
        | EventKind::BeaconBrownedOut
        | EventKind::BeaconRevived
        | EventKind::UnitFabricated
        | EventKind::StructureQueued
        | EventKind::OreDelivered
        | EventKind::SalvageDelivered
        | EventKind::BeaconRecycled
        | EventKind::StructureRecycled
        | EventKind::Settled
        | EventKind::LicenceVoided
        | EventKind::ProofEntered
        // The network's own state.
        | EventKind::CableCut
        | EventKind::CableWhole
        | EventKind::CableLaid
        // Told by the sim on the tick its seat learns of it.
        | EventKind::EnemyBeaconFound
        | EventKind::SightingRefreshed
        | EventKind::HandReported
        | EventKind::CutFound
        | EventKind::LossReported
        | EventKind::GunfireHeard
        // Told as it is known: a hand keyed the Stake, a call was learnt of or taken, a
        // voice was told of.
        | EventKind::StakeOnTheAir
        | EventKind::OwnCallKnown
        | EventKind::ReportTaken
        | EventKind::VoicePlaced => Placing::Live,
        EventKind::StakeEntered
        | EventKind::BookClean
        | EventKind::StakeSetApart
        | EventKind::StakeJoined
        | EventKind::WardCovered
        | EventKind::WardDropped
        | EventKind::BenchLost
        | EventKind::BlastHitOwn
        | EventKind::OwnFire
        | EventKind::RetreatAnnounced
        | EventKind::AttackLaunched
        | EventKind::BuildTargetBlocked => Placing::Held(Subject, Part::Own),
        // The Sensor Spire's licence is earned by a loss, so its award would tell
        // of one the seat has not heard of.
        EventKind::LicenceAwarded => {
            if event.value == i64::from(i32::from(Licence::SensorSpire)) {
                Placing::Held(Loss, Part::Own)
            } else {
                Placing::Live
            }
        }
        EventKind::ReturnedFire
        | EventKind::ChallengeRead
        | EventKind::MarkPosted
        | EventKind::ChallengePassed => Placing::Held(Subject, Part::Enemy),
        EventKind::FiredOnCard => {
            let target = crate::strings::CardFire::of(event.value).target_seat;
            let own = event.seat.is_some_and(|seat| i64::from(seat.raw()) == target);
            Placing::Held(Subject, own_or(own))
        }
        EventKind::CardSkipped => {
            let contact = CardSkipped::of_value(event.value).map(|skipped| skipped.contact_seat);
            Placing::Held(Subject, own_or(contact.is_some() && contact == event.seat))
        }
        EventKind::KillingShot => {
            let victim = KillingShot::of_value(event.value).map(|shot| shot.victim_seat);
            Placing::Held(Subject, own_or(victim.is_some() && victim == event.seat))
        }
        // The House's log is the seat's own machine; a hand is an enemy's.
        EventKind::MarkedAgainst => Placing::Held(
            Subject,
            own_or(matches!(
                Mark::of_value(event.value),
                Some(Mark::LogAnomaly { .. })
            )),
        ),
        EventKind::ChargeLost => Placing::Held(Force, Part::Own),
        EventKind::AttackEnded => Placing::Held(
            Force,
            if ended_by_the_target(event.value) {
                Part::Both
            } else {
                Part::Own
            },
        ),
        EventKind::AreaSurveyed => Placing::Held(Scout, Part::Own),
        EventKind::KillCredited => Placing::Held(Shot, Part::Enemy),
    }
}

/// Whether an `attack_ended` line's reason tells of the enemy: its target is
/// gone, or the way to it is closed, known as it left or met on the way. One this build does not name does too.
pub(crate) fn ended_by_the_target(value: i64) -> bool {
    use pharmakos_sim::attack::Ended;
    ![
        Ended::Retreat,
        Ended::ForceLost,
        Ended::Arrived,
        Ended::StoodDown,
    ]
    .iter()
    .any(|why| i64::from(why.id()) == value)
}

/// `event` as a held line keeps it, and a save: its place on the bus and who
/// knew of it there are read as it is held, and mean nothing after.
const fn kept(event: &Event) -> Event {
    Event {
        seq: 0,
        told_at: None,
        knower: None,
        ..*event
    }
}

/// Who holds a line's news.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Bearer {
    /// A Stake, whose group it is known to.
    Stake(BeaconId),
    /// A unit in the field.
    Unit(UnitId),
}

/// Whether a line's bearer is in touch with its seat.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Touch {
    /// Out of touch, or fallen.
    Out,
    /// In touch, a unit at the Stake named where it stands at one.
    In(Option<BeaconId>),
}

impl Bearer {
    /// Whether it sees the place `event` happened at.
    fn sees(self, world: &World, event: &Event) -> bool {
        let asset = match self {
            Bearer::Stake(stake) => AssetId::of_beacon(stake),
            Bearer::Unit(unit) => AssetId::of_unit(unit),
        };
        let (Ok(asset), Some(at)) = (asset, event.at) else {
            return false;
        };
        let place = Target {
            at: at.to_array(),
            top: Height::PLACE,
        };
        world.machine_sees(asset, place)
    }

    /// Whether it still stands.
    fn stands(self, world: &World) -> bool {
        match self {
            Bearer::Stake(stake) => world
                .beacons()
                .row_of(stake)
                .is_ok_and(|row| world.beacons().stands(row.index())),
            Bearer::Unit(unit) => own::unit_stands(world, unit),
        }
    }

    /// Whether it is in touch with its seat, and where.
    fn touch(self, world: &World) -> Touch {
        let (out, stake) = match self {
            Bearer::Stake(stake) => (
                world
                    .beacons()
                    .row_of(stake)
                    .is_ok_and(|row| own::stake_out(world, row.index()).is_some()),
                None,
            ),
            Bearer::Unit(unit) => (
                own::unit_out(world, unit).is_some(),
                world.unit_stands_at(unit),
            ),
        };
        if out || !self.stands(world) {
            Touch::Out
        } else {
            Touch::In(stake)
        }
    }

    /// Whether its seat has been told that it fell.
    fn fall_told(self, last_told: &LastTold) -> bool {
        match self {
            Bearer::Stake(stake) => {
                AssetId::of_beacon(stake).is_ok_and(|asset| !last_told.fell_untold(asset))
            }
            Bearer::Unit(unit) => last_told.told_lost(unit.raw()),
        }
    }
}

/// What a held line is told of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Of {
    /// The sim's own line, and what of it is still to be told.
    Line(Part),
    /// A thing of the seat's own that fell where the seat did not see it: its
    /// line is the gateway's, told once the seat knows the thing is gone.
    Loss,
}

/// One line held for a seat.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct HeldLine {
    /// Whose it is.
    pub(crate) seat: SeatId,
    /// The sim's event, on the tick it happened, without what the bus says of it
    /// alone ([`kept`]).
    pub(crate) event: Event,
    /// Whether a machine that holds it saw the place it happened at.
    pub(crate) seen: bool,
    /// Who holds it: nobody, for a line no machine is left to bring.
    pub(crate) bearers: Vec<Bearer>,
    /// What is still to be told of it.
    pub(crate) of: Of,
    /// For a ward that lost its cover: the recap's row of it, which names the
    /// ward and its guarantor as they stood.
    pub(crate) drop: Option<crate::surface::WardDrop>,
    /// For a credit: whether it was split with another seat, and whether what
    /// was destroyed counts among the recap's kills.
    pub(crate) credit: Credit,
}

/// How a held credit counts in the recap's tally.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Credit {
    /// Another seat had a share.
    pub(crate) shared: bool,
    /// It was a commander's, which is money and no kill.
    pub(crate) commander: bool,
}

/// How a held line is told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Telling {
    /// Whole, by a machine in touch, at the Stake named where there is one.
    Whole(Option<BeaconId>),
    /// Whole, by lifted fog, with the place wherever it is.
    Lifted,
    /// The seat's own part of it.
    Own,
}

/// What becomes of a held line on one tick.
enum Next {
    Keep,
    Tell(Telling),
    TellAndKeep(Telling),
    Lost,
}

/// The world a tick left, as the queue is read against it.
#[derive(Clone, Copy)]
pub(crate) struct Moment<'a> {
    pub(crate) world: &'a World,
    pub(crate) last_told: &'a LastTold,
    pub(crate) fog: &'a FogPolicy,
    pub(crate) phase: MatchPhase,
    /// The Push closed on this tick, and the commanders tell their seats what
    /// the Stakes they stand by know.
    pub(crate) closing: bool,
}

impl HeldLine {
    /// `event`, whose `part` waits for `bearers`.
    pub(crate) fn new(
        world: &World,
        (seat, event): (SeatId, &Event),
        part: Part,
        bearers: Vec<Bearer>,
    ) -> HeldLine {
        HeldLine {
            seat,
            event: kept(event),
            seen: bearers.iter().any(|bearer| bearer.sees(world, event)),
            bearers,
            of: Of::Line(part),
            drop: None,
            credit: Credit::default(),
        }
    }

    /// The loss `event` tells of, which `seat` does not know of.
    pub(crate) const fn loss(seat: SeatId, event: &Event) -> HeldLine {
        HeldLine {
            seat,
            event: kept(event),
            seen: false,
            bearers: Vec::new(),
            of: Of::Loss,
            drop: None,
            credit: Credit {
                shared: false,
                commander: false,
            },
        }
    }

    /// What becomes of it on the tick `moment` is of.
    fn next(&mut self, moment: &Moment<'_>) -> Next {
        let world = moment.world;
        if moment.fog.unfogged(self.seat) {
            return Next::Tell(Telling::Lifted);
        }
        let lull = !own::told_by_report(Viewer::Seat(self.seat), moment.phase, moment.fog);
        let part = match self.of {
            Of::Loss => {
                let untold = self
                    .event
                    .subject
                    .is_some_and(|subject| moment.last_told.loss_untold(subject));
                return if lull || !untold {
                    Next::Tell(Telling::Own)
                } else {
                    Next::Keep
                };
            }
            Of::Line(part) => part,
        };
        if let Some(at) = self
            .bearers
            .iter()
            .find_map(|bearer| match bearer.touch(world) {
                Touch::In(stake) => Some(stake),
                Touch::Out => None,
            })
        {
            return Next::Tell(Telling::Whole(at));
        }
        self.told_to_the_stake_it_stands_at(world);
        if moment.closing
            && let Some(stake) = self.bearers.iter().find_map(|bearer| match bearer {
                Bearer::Stake(stake) if bearer.stands(world) => {
                    Some(*stake).filter(|stake| world.commander_stands_by(self.seat, *stake))
                }
                _ => None,
            })
        {
            return Next::Tell(Telling::Whole(Some(stake)));
        }
        let nobody = self.bearers.is_empty();
        let known = self.bearers.iter().any(|bearer| bearer.stands(world));
        let part = match (part, known) {
            (Part::Enemy, false) => return Next::Lost,
            (Part::Both, false) => Part::Own,
            (part, _) => part,
        };
        self.of = Of::Line(part);
        let fall_told = !nobody
            && !known
            && self
                .bearers
                .iter()
                .all(|bearer| bearer.fall_told(moment.last_told));
        match part {
            Part::Own if lull || fall_told => Next::Tell(Telling::Own),
            Part::Both if lull => {
                self.of = Of::Line(Part::Enemy);
                self.bearers.retain(|bearer| bearer.stands(world));
                Next::TellAndKeep(Telling::Own)
            }
            Part::Enemy => {
                self.bearers.retain(|bearer| bearer.stands(world));
                Next::Keep
            }
            Part::Own | Part::Both => Next::Keep,
        }
    }

    /// A unit that comes to a Stake out of touch tells that Stake's group what
    /// it carries, so the Stake holds the line too.
    fn told_to_the_stake_it_stands_at(&mut self, world: &World) {
        for at in 0..self.bearers.len() {
            let Some(Bearer::Unit(unit)) = self.bearers.get(at).copied() else {
                continue;
            };
            if let Some(stake) = world.unit_stands_at(unit)
                && !self.bearers.contains(&Bearer::Stake(stake))
            {
                self.bearers.push(Bearer::Stake(stake));
            }
        }
    }

    /// Whether what it tells is an enemy's alone.
    fn is_enemys(&self) -> bool {
        self.of == Of::Line(Part::Enemy)
    }
}

/// What a seat was credited with and not told of.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Credits {
    pub(crate) kills: u32,
    pub(crate) shared: u32,
    pub(crate) value: i64,
}

impl Credits {
    /// `self` with the credit `line` holds, if it holds one.
    fn with(self, line: &HeldLine) -> Result<Credits, Error> {
        if line.event.kind != EventKind::KillCredited {
            return Ok(self);
        }
        let past = || Error::internal("a seat has more credit untold than a count holds");
        let kill = u32::from(!line.credit.commander);
        let shared = u32::from(!line.credit.commander && line.credit.shared);
        Ok(Credits {
            kills: self.kills.checked_add(kill).ok_or_else(past)?,
            shared: self.shared.checked_add(shared).ok_or_else(past)?,
            value: self.value.checked_add(line.event.value).ok_or_else(past)?,
        })
    }

    fn plus(self, other: Credits) -> Result<Credits, Error> {
        let past = || Error::internal("a seat has more credit untold than a count holds");
        Ok(Credits {
            kills: self.kills.checked_add(other.kills).ok_or_else(past)?,
            shared: self.shared.checked_add(other.shared).ok_or_else(past)?,
            value: self.value.checked_add(other.value).ok_or_else(past)?,
        })
    }
}

/// Every line held for the seats of a match, in the order they happened, and
/// the credit that went untold with a machine that fell.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct HeldLines {
    lines: Vec<HeldLine>,
    /// The credit lost with its bearers, by seat, up to the last recap's
    /// record.
    gone: BTreeMap<u8, Credits>,
    /// The credit lost so since that record.
    gone_since: BTreeMap<u8, Credits>,
    /// The tick the last recap's record was made on.
    recorded: Option<Tick>,
    /// The tick the Push being played opened on.
    opened: Option<Tick>,
    /// The credit of that Push lost with its bearers, by seat. Not saved: a
    /// save is made in a Lull, and the next Push opens a new count.
    gone_this_push: BTreeMap<u8, Credits>,
    /// How many lines made way for want of room.
    dropped: u64,
}

impl HeldLines {
    /// A queue a save restored, its record made on `recorded`.
    pub(crate) fn restored(
        lines: Vec<HeldLine>,
        gone: BTreeMap<u8, Credits>,
        recorded: Option<Tick>,
    ) -> HeldLines {
        HeldLines {
            lines,
            gone,
            gone_since: BTreeMap::new(),
            recorded,
            opened: None,
            gone_this_push: BTreeMap::new(),
            dropped: 0,
        }
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Every line held, in order.
    pub(crate) fn lines(&self) -> &[HeldLine] {
        &self.lines
    }

    /// The credit lost with its bearers, by seat, as a save carries it.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a sum past its integer.
    pub(crate) fn gone(&self) -> Result<BTreeMap<u8, Credits>, Error> {
        let mut all = self.gone.clone();
        for (seat, credits) in &self.gone_since {
            let entry = all.entry(*seat).or_default();
            *entry = entry.plus(*credits)?;
        }
        Ok(all)
    }

    /// How many lines made way for want of room.
    pub(crate) const fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Hold `line`, letting go of another of its seat's where there is no room.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a count past its integer.
    pub(crate) fn hold(&mut self, line: HeldLine) -> Result<(), Error> {
        let seat = line.seat;
        self.lines.push(line);
        let theirs = |held: &&HeldLine| held.seat == seat;
        if self.lines.iter().filter(theirs).count() <= HELD_LINES_A_SEAT {
            return Ok(());
        }
        // A mark is never let go: it is what says why its Stake is in doubt,
        // and a Stake holds one at most. Nor is an award, of which a seat waits
        // for one at most: its reads keep the licence back while it is held.
        let goes = |held: &HeldLine| {
            held.seat == seat
                && !matches!(
                    held.event.kind,
                    EventKind::MarkedAgainst | EventKind::LicenceAwarded
                )
        };
        let at = self
            .lines
            .iter()
            .position(|held| goes(held) && held.is_enemys())
            .or_else(|| self.lines.iter().position(goes));
        if let Some(at) = at {
            let line = self.lines.remove(at);
            self.dropped = self
                .dropped
                .checked_add(1)
                .ok_or_else(|| Error::internal("more lines were let go than a count holds"))?;
            self.lose(&line)?;
        }
        Ok(())
    }

    /// The last recap's record was made on `tick`: the credit lost so far is in
    /// it.
    ///
    /// # Errors
    ///
    /// As [`HeldLines::gone`].
    pub(crate) fn record(&mut self, tick: Tick) -> Result<(), Error> {
        self.gone = self.gone()?;
        self.gone_since.clear();
        self.recorded = Some(tick);
        Ok(())
    }

    /// What of `seat`'s credit in the last recap's record it was not told.
    ///
    /// # Errors
    ///
    /// As [`HeldLines::gone`].
    pub(crate) fn untold_credit(&self, seat: SeatId) -> Result<Credits, Error> {
        let mut credits = match self.gone.get(&seat.raw()) {
            Some(gone) => *gone,
            None => Credits::default(),
        };
        for line in &self.lines {
            if line.seat == seat && self.in_the_record(line) {
                credits = credits.with(line)?;
            }
        }
        Ok(credits)
    }

    /// A Push opens on `tick`, the Lull before it having told every seat its
    /// score whole.
    pub(crate) fn open_push(&mut self, tick: Tick) {
        self.opened = Some(tick);
        self.gone_this_push.clear();
    }

    /// Whether `line` tells of the Push being played.
    fn in_this_push(&self, line: &HeldLine) -> bool {
        self.opened.is_some_and(|at| line.event.tick > at)
    }

    /// `seat`'s credit of the Push being played that it was not told of.
    ///
    /// # Errors
    ///
    /// As [`HeldLines::gone`].
    pub(crate) fn untold_this_push(&self, seat: SeatId) -> Result<Credits, Error> {
        let mut credits = match self.gone_this_push.get(&seat.raw()) {
            Some(gone) => *gone,
            None => Credits::default(),
        };
        for line in &self.lines {
            if line.seat == seat && self.in_this_push(line) {
                credits = credits.with(line)?;
            }
        }
        Ok(credits)
    }

    /// Whether the last recap's record counts what `line` tells.
    fn in_the_record(&self, line: &HeldLine) -> bool {
        self.recorded.is_some_and(|at| line.event.tick <= at)
    }

    /// `line` is never to be told: keep count of the credit that went with it.
    ///
    /// # Errors
    ///
    /// As [`HeldLines::hold`].
    pub(crate) fn lose(&mut self, line: &HeldLine) -> Result<(), Error> {
        if line.event.kind != EventKind::KillCredited {
            return Ok(());
        }
        if self.in_this_push(line) {
            let entry = self.gone_this_push.entry(line.seat.raw()).or_default();
            *entry = entry.with(line)?;
        }
        let gone = if self.in_the_record(line) {
            &mut self.gone
        } else {
            &mut self.gone_since
        };
        let entry = gone.entry(line.seat.raw()).or_default();
        *entry = entry.with(line)?;
        Ok(())
    }

    /// Whether `seat` knows that the Stake `beacon` is in doubt: it is, and the
    /// mark that put it there is not held.
    pub(crate) fn tells_doubt(&self, world: &World, beacon: BeaconId) -> bool {
        world.beacons().is_in_doubt(beacon)
            && AssetId::of_beacon(beacon).is_ok_and(|stake| !self.holds_mark(stake))
    }

    /// Whether `seat` has been awarded `licence` and not told: a loss it has not
    /// heard of earned it.
    pub(crate) fn holds_award(&self, seat: SeatId, licence: Licence) -> bool {
        self.lines.iter().any(|held| {
            held.seat == seat
                && held.event.kind == EventKind::LicenceAwarded
                && held.event.value == i64::from(i32::from(licence))
        })
    }

    /// Take the line held for the loss of `subject`, which the sim's own line
    /// tells.
    pub(crate) fn forget_loss(&mut self, subject: AssetId) {
        self.lines
            .retain(|held| held.of != Of::Loss || held.event.subject != Some(subject));
    }

    /// Take the mark held against the Stake `stake`: its seat's commander has
    /// scanned it.
    pub(crate) fn take_mark(&mut self, stake: AssetId) -> Option<HeldLine> {
        let at = self.lines.iter().position(|held| held.marks(stake))?;
        Some(self.lines.remove(at))
    }

    /// Whether the seat has not been told of the mark that put `stake` in doubt.
    fn holds_mark(&self, stake: AssetId) -> bool {
        self.lines.iter().any(|held| held.marks(stake))
    }

    /// Every line to tell on this tick, in the order they happened, each with
    /// how. What falls with its last bearer goes.
    ///
    /// # Errors
    ///
    /// As [`HeldLines::hold`].
    pub(crate) fn tell(&mut self, moment: &Moment<'_>) -> Result<Vec<(HeldLine, Telling)>, Error> {
        let mut told = Vec::new();
        let mut kept = Vec::with_capacity(self.lines.len());
        for mut line in std::mem::take(&mut self.lines) {
            match line.next(moment) {
                Next::Keep => kept.push(line),
                Next::Tell(how) => told.push((line, how)),
                Next::TellAndKeep(how) => {
                    told.push((line.clone(), how));
                    kept.push(line);
                }
                Next::Lost => self.lose(&line)?,
            }
        }
        self.lines = kept;
        Ok(told)
    }
}

impl HeldLine {
    /// Whether it is the mark made against `stake`.
    fn marks(&self, stake: AssetId) -> bool {
        self.event.kind == EventKind::MarkedAgainst && self.event.subject == Some(stake)
    }
}

/// Whether a line of `kind` can be told later than what it tells happened: one
/// that waits, and one the sim tells as its seat learns of it.
pub(crate) fn told_late(kind: EventKind) -> bool {
    let event = Event {
        tick: Tick::ZERO,
        seq: 0,
        kind,
        seat: None,
        subject: None,
        at: None,
        value: 0,
        told_at: None,
        knower: None,
    };
    matches!(placing(&event), Placing::Held(..))
        || matches!(
            kind,
            EventKind::EnemyBeaconFound
                | EventKind::SightingRefreshed
                | EventKind::HandReported
                | EventKind::CutFound
                | EventKind::LossReported
                | EventKind::GunfireHeard
        )
}

/// Who of `seat`'s machines out of touch saw `event` happen, where nothing in
/// touch did: each Stake whose group sees the place, and each unit that does.
pub(crate) fn witnesses_of(world: &World, seat: SeatId, event: &Event) -> Vec<Bearer> {
    let beacons = world.beacons();
    let stakes = beacons
        .ids()
        .iter()
        .zip(beacons.seats())
        .enumerate()
        .filter(|(row, (_, owner))| **owner == seat.raw() && own::stake_out(world, *row).is_some())
        .map(|(_, (id, _))| Bearer::Stake(BeaconId::new(*id)));
    let units = own::units_out_of(world, seat)
        .filter(|report| own::stands(world, report))
        .map(|report| Bearer::Unit(UnitId::new(report.unit)));
    stakes
        .chain(units)
        .filter(|bearer| bearer.sees(world, event))
        .collect()
}

/// Who holds `event`'s news, for a line `machine` brings, or `None` where one of
/// them is in touch, so that the line is told as it happens. An empty list is
/// a line no machine is left to bring.
pub(crate) fn bearers_of(
    world: &World,
    last_told: &LastTold,
    event: &Event,
    machine: Machine,
) -> Option<Vec<Bearer>> {
    match machine {
        Machine::Subject => {
            let subject = event.subject?;
            if !last_told.asset_out(world, subject) {
                return None;
            }
            Some(match subject.tag() {
                AssetId::TAG_UNIT => vec![Bearer::Unit(UnitId::new(subject.index()))],
                AssetId::TAG_BEACON => vec![Bearer::Stake(BeaconId::new(subject.index()))],
                _ => last_told
                    .home_of(subject.index())
                    .map(Bearer::Stake)
                    .into_iter()
                    .collect(),
            })
        }
        Machine::Force => {
            let seat = event.seat?;
            let Some(knower) = event.knower else {
                // A force all seen to fall was told as it went.
                return (last_told.units_untold(world, seat) > 0).then(Vec::new);
            };
            // The sim names one in touch where there is one.
            own::unit_out(world, knower)?;
            // The ones out on the same raid, whether its Stake still holds the writ
            // or stands. Where none of them is left, nobody brings it.
            let Some(raid) = world.party_of_unit(knower) else {
                return Some(Vec::new());
            };
            let units = world.units();
            let force: Vec<Bearer> = units
                .ids()
                .iter()
                .zip(units.kinds())
                .filter(|(_, kind)| **kind == UnitKind::Raider.id())
                .map(|(id, _)| UnitId::new(*id))
                .filter(|unit| world.party_of_unit(*unit) == Some(raid))
                .filter(|unit| own::unit_stands(world, *unit))
                .map(Bearer::Unit)
                .collect();
            (!force.is_empty()).then_some(force)
        }
        Machine::Scout => {
            let scout = event.knower?;
            own::unit_out(world, scout).map(|_| vec![Bearer::Unit(scout)])
        }
        Machine::Loss => {
            let lost = event.subject?;
            if !last_told.loss_untold(lost) {
                return None;
            }
            // A Stake's fall may be told as the Push closes, a building's in the
            // Lull.
            Some(match lost.tag() {
                AssetId::TAG_BEACON => vec![Bearer::Stake(BeaconId::new(lost.index()))],
                _ => Vec::new(),
            })
        }
        // Read from the shot's own line ([`crate::surface`]).
        Machine::Shot => None,
    }
}
