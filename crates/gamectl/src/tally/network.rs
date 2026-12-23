// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the AI play harness measures before S4's slice 3 closes, counted from
//! the events a replay kept whole (`s4-plan.md`, section 7; decisions-log
//! item 274).
//!
//! Like [`super::holdfast`], these read the sim's own events ([`Kept`]), one
//! line a seat, every seat listed so that a zero is said and not left out,
//! recorded and not tuned on (item 227, point 35):
//!
//! * **Cable laid** (`voxels_laid`, `laid_dollars`, `drone_ms`): each
//!   `cable_laid` line is one voxel of the seat's cable its drones laid,
//!   a re-lay after a cut included; its price is the rules table's
//!   `structures.cable_cost_per_voxel`, which every voxel paid, and its
//!   drone time the voxel's own work time (`structures.cable_ms_per_voxel`)
//!   and the ticks the drone then waited at it, for the fund or for another
//!   seat's walker to leave the voxel, in game milliseconds. A drone's walk
//!   to the voxel is not counted: a drone walks between jobs of every kind.
//! * **Cuts by cause** (`cuts`, `cut_by`): each `cable_cut` line, by what
//!   cut it ([`CutCause`]): another seat's edit on the cable's run (`enemy_aimed`;
//!   no seat sees another's cable, so "aimed" means it landed on the line)
//!   or beside it (`enemy_stray`), the seat's own shell or charge
//!   (`own_blast`) or dig (`own_dig`), the ground falling (`collapse`), an
//!   edit no seat's (`no_seat`), and `untold` for a line that says none.
//!   The sim names the edit that removed a voxel of the cable in the cut's
//!   column; with none, the support rule's fall took it. The cause is the
//!   keeper's in full: the seat's own line names a cause only where the
//!   seat saw the cut, and then another seat's aimed and stray edits as one
//!   (decisions-log item 288).
//! * **Time to re-lay** (`relaid`, `relay_ms`, `relay_ms_max`, `still_cut`):
//!   from a cable's `cable_cut` to its next `cable_whole`, the same cable
//!   being the same seat and the same two ends, counted in the Push's game
//!   time (a Lull between is not time the sim plays); a cable cut when the
//!   replay ends, both its Stakes still standing, is `still_cut`. A cut
//!   cable one of whose Stakes falls is forgotten by the sim and by the
//!   count with it, as never re-laid and not still cut.
//! * **Commissioned pressed but out of force** (`out_of_force_ms`): the
//!   time each Stake stood on the seat's roll (from its `stake_commissioned`
//!   to its `stake_struck` or its fall) while the network did not join it
//!   (before its first `stake_joined`, and from each `stake_set_apart` to
//!   the next `stake_joined`), summed over the seat's Stakes, to the replay's
//!   last tick played for one still apart. The plan's "Stake-ticks", said in game
//!   milliseconds, as every time here is.
//! * **Stakes that could not be cabled** (`never_joined`): Stakes put on the
//!   roll that the network never joined, whether for want of a cable or
//!   because the Stake fell or was struck first; and `cable_waits`, the
//!   times a cable target began to wait (`build_target_blocked` of the
//!   cable's blueprint) for any reason but `column_claimed`, which is the
//!   Ledger's refusal of a target at commit and not a wait.
//! * **Towers silent after a fall** (`skips_on_enemy`,
//!   `skips_on_enemy_for_network`, `skips_on_enemy_while_set_apart`): a
//!   `card_skipped` line is a machine beginning to keep quiet on a contact
//!   a card would have acted on, for want of a grade (told once, when the
//!   skipping begins, so these are times and not durations). Counted when
//!   the contact is another seat's, never a neutral one; of those, the ones whose card needs Commissioned (the
//!   network); and of those, the ones told while one of the seat's Stakes
//!   stood set apart, which is the fall slice 3 has (Commissioned in force
//!   falls to Vouched; nothing else falls before surety). A line does not
//!   say which Stake the machine stands at, so "while set apart" is the
//!   seat's and not the machine's own Stake's: the main session's reading
//!   (the owner can veto).
//! * **Friendly kills after a fall** (`friendly_kills_after_fall`): a
//!   `killing_shot` whose victim is the firer's own seat's, within the 30 s
//!   after one of that seat's `stake_set_apart` lines.
//! * **The share of Stakes commissioned** (`commissioned`, `stakes`): the
//!   Stakes the seat put on the roll, and the Stakes it stood, its founding
//!   Stake and every one it drove (`beacon_placed`).
//!
//! What none of these counts is what the sim's bus dropped: `complete` is
//! false when it dropped any event, since a lost line moves the counts here.

use std::collections::{BTreeMap, BTreeSet};

use pharmakos_proto::json::Json;
use pharmakos_sim::cable::CableRows;
use pharmakos_sim::events::{CableCutValue, CardSkipped, CutCause, Event, EventKind, KillingShot};
use pharmakos_sim::holdfast::Grade;
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::mandate::TargetBlocked;
use pharmakos_sim::math::quantity::{MS_PER_TICK, Money};
use pharmakos_sim::tables::{SeatId, StructureKind};

use crate::exit::Failure;
use crate::scenario::nightly::number;
use crate::scenario::run::Kept;

/// The window after a fall in which a friendly kill is counted, in game
/// milliseconds: the plan's "in the 30 s after a fall".
pub const AFTER_A_FALL_MS: u64 = 30_000;

/// One seat's slice 3 counts.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SeatNetwork {
    /// The seat.
    pub seat: u8,
    /// Voxels of its cable laid.
    pub voxels_laid: u64,
    /// Their price, in whole dollars.
    pub laid_dollars: u64,
    /// The drone time they took, game milliseconds.
    pub drone_ms: u64,
    /// Its cables cut.
    pub cuts: u64,
    /// The cuts by cause, in [`CutCause::ALL`]'s order.
    pub cut_by: [u64; CutCause::ALL.len()],
    /// The cuts whose line said no cause.
    pub cut_untold: u64,
    /// The cuts whose cable was whole again before the replay ended.
    pub relaid: u64,
    /// Their times from cut to whole, summed, game milliseconds.
    pub relay_ms: u64,
    /// The longest of them.
    pub relay_ms_max: u64,
    /// Cables cut when the replay ended.
    pub still_cut: u64,
    /// The Stakes it stood: its founding Stake and every one it drove.
    pub stakes: u64,
    /// The Stakes it put on the roll.
    pub commissioned: u64,
    /// Of those, the ones the network never joined.
    pub never_joined: u64,
    /// Its `stake_set_apart` lines.
    pub set_apart: u64,
    /// Time its Stakes stood on the roll out of the network, game
    /// milliseconds.
    pub out_of_force_ms: u64,
    /// Times a cable target of its began to wait.
    pub cable_waits: u64,
    /// Cards its machines skipped on another seat's contact.
    pub skips_on_enemy: u64,
    /// Of those, the ones whose card needs Commissioned.
    pub skips_on_enemy_for_network: u64,
    /// Of those, the ones told while one of its Stakes stood set apart.
    pub skips_on_enemy_while_set_apart: u64,
    /// Its machines' kills of its own, within [`AFTER_A_FALL_MS`] of one of
    /// its `stake_set_apart` lines.
    pub friendly_kills_after_fall: u64,
}

/// Slice 3's counts for one match.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Network {
    /// Whether the sim's bus dropped no event over the replay.
    pub complete: bool,
    /// Each seat's counts, in seat order.
    pub seats: Vec<SeatNetwork>,
}

/// Where one Stake stands with its seat's network.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Standing {
    /// Off the roll: never put on it, struck, or fallen.
    Off,
    /// On the roll and not joined, since a tick: `set_apart` when it was
    /// joined before and the network let it go (a fall), not when it has
    /// never been joined since it came onto the roll.
    Apart { since: u32, set_apart: bool },
    /// On the roll and joined.
    Joined,
}

/// One Stake on the roll or once on it.
#[derive(Clone, Copy)]
struct Roll {
    seat: u8,
    standing: Standing,
    /// Whether the network ever joined it.
    ever_joined: bool,
}

impl Roll {
    /// The tick it has stood on the roll out of the network from, if it does.
    const fn apart_since(self) -> Option<u32> {
        match self.standing {
            Standing::Apart { since, .. } => Some(since),
            Standing::Off | Standing::Joined => None,
        }
    }
}

/// Count slice 3's measures over `kept`, for a match of `seats` seats whose
/// bus dropped `dropped` events, pricing a voxel at `cost_per_voxel`.
///
/// # Errors
///
/// [`crate::exit::Exit::Internal`] for a line that names no seat or a seat
/// past the match's, a value this build cannot read, a Stake line with no
/// Stake, a line out of tick order and a count past a `u64`: each is the sim
/// and this build disagreeing, which no match's folder can cause.
pub fn network_of(
    kept: &[Kept],
    seats: u32,
    dropped: u64,
    cable: CableRows,
    end: u32,
) -> Result<Network, Failure> {
    let seats = u8::try_from(seats)
        .map_err(|_| Failure::internal("a match of more seats than a u8 names"))?;
    let mut count = Count::new(seats, cable.ticks_per_voxel.get());
    for kept in kept {
        count.read(&kept.event)?;
    }
    count.finish(dropped == 0, cable.cost_per_voxel, end)
}

/// The counts as the events are read.
struct Count {
    seats: Vec<SeatNetwork>,
    /// Each Stake on the roll or once on it.
    rolls: BTreeMap<AssetId, Roll>,
    /// Each cable cut and not yet whole again: its seat and two ends, and
    /// the tick it was cut.
    cut: BTreeMap<(u8, u32, u32), u32>,
    /// Each seat's last `stake_set_apart` tick.
    last_apart: BTreeMap<u8, u32>,
    /// Every Stake a seat drove.
    stood: BTreeSet<AssetId>,
    /// Every Stake a seat put on the roll.
    commissioned: BTreeSet<AssetId>,
    /// The last tick read.
    last_tick: u32,
    /// One cable voxel's work time, in ticks.
    ticks_per_voxel: u32,
}

impl Count {
    fn new(seats: u8, ticks_per_voxel: u32) -> Count {
        Count {
            seats: (0..seats)
                .map(|seat| SeatNetwork {
                    seat,
                    // Its founding Stake.
                    stakes: 1,
                    ..SeatNetwork::default()
                })
                .collect(),
            rolls: BTreeMap::new(),
            cut: BTreeMap::new(),
            last_apart: BTreeMap::new(),
            stood: BTreeSet::new(),
            commissioned: BTreeSet::new(),
            last_tick: 0,
            ticks_per_voxel,
        }
    }

    /// The seat a line names, held to the match's seats.
    fn seat_of(&self, event: &Event) -> Result<u8, Failure> {
        let seat = event.seat.map(SeatId::raw).ok_or_else(|| {
            Failure::internal(format!(
                "the sim emitted `{}` for no seat",
                event.kind.name()
            ))
        })?;
        if usize::from(seat) < self.seats.len() {
            Ok(seat)
        } else {
            Err(Failure::internal(format!(
                "the sim emitted `{}` for seat {seat} of a match of {}",
                event.kind.name(),
                self.seats.len()
            )))
        }
    }

    fn line(&mut self, seat: u8) -> Result<&mut SeatNetwork, Failure> {
        self.seats
            .get_mut(usize::from(seat))
            .ok_or_else(|| Failure::internal("a seat the match's list lacks"))
    }

    /// Count one line.
    fn read(&mut self, event: &Event) -> Result<(), Failure> {
        let tick = event.tick.raw();
        if tick < self.last_tick {
            return Err(Failure::internal("the sim's events out of tick order"));
        }
        self.last_tick = tick;
        match event.kind {
            EventKind::CableLaid => self.laid(event),
            EventKind::CableCut => self.cut(event, tick),
            EventKind::CableWhole => self.whole(event, tick),
            EventKind::BeaconPlaced => self.placed(event),
            EventKind::StakeCommissioned => self.commissioned(event, tick),
            EventKind::StakeJoined => self.joined(event, tick),
            EventKind::StakeSetApart => self.set_apart(event, tick),
            EventKind::StakeStruck => self.off(event, tick),
            EventKind::BeaconDestroyed => {
                self.forget_cuts(event);
                self.off(event, tick)
            }
            EventKind::BuildTargetBlocked
                if (event.value >> 8) & 0xFF == i64::from(StructureKind::Cable.id())
                    && event.value & 0xFF != i64::from(TargetBlocked::ColumnClaimed.id()) =>
            {
                let seat = self.seat_of(event)?;
                add(&mut self.line(seat)?.cable_waits, 1)
            }
            EventKind::CardSkipped => self.skipped(event),
            EventKind::KillingShot => self.killed(event, tick),
            _ => Ok(()),
        }
    }

    fn laid(&mut self, event: &Event) -> Result<(), Failure> {
        let seat = self.seat_of(event)?;
        let waited =
            u64::try_from(event.value).map_err(|_| unreadable(event.kind.name(), event.value))?;
        let stood = waited
            .checked_add(u64::from(self.ticks_per_voxel))
            .ok_or_else(|| Failure::internal("more ticks than a u64 counts"))?;
        let line = self.line(seat)?;
        add(&mut line.voxels_laid, 1)?;
        add(&mut line.drone_ms, ticks_ms(stood)?)
    }

    /// Forget every cut cable with an end at a fallen beacon: the sim
    /// forgets the cable, so no `cable_whole` can follow.
    fn forget_cuts(&mut self, event: &Event) {
        if let Some(fallen) = event.subject.map(AssetId::raw) {
            self.cut
                .retain(|(_, near, far), _| *near != fallen && *far != fallen);
        }
    }

    fn cut(&mut self, event: &Event, tick: u32) -> Result<(), Failure> {
        let seat = self.seat_of(event)?;
        let cut = CableCutValue::of_value(event.value)
            .ok_or_else(|| unreadable(event.kind.name(), event.value))?;
        let near = subject(event)?;
        self.cut.insert((seat, near.raw(), cut.far.raw()), tick);
        let line = self.line(seat)?;
        add(&mut line.cuts, 1)?;
        let Some(cause) = cut.cause else {
            return add(&mut line.cut_untold, 1);
        };
        let slot = CutCause::ALL
            .iter()
            .position(|one| *one == cause)
            .and_then(|place| line.cut_by.get_mut(place))
            .ok_or_else(|| Failure::internal("a cause off the cause list"))?;
        add(slot, 1)
    }

    fn whole(&mut self, event: &Event, tick: u32) -> Result<(), Failure> {
        let seat = self.seat_of(event)?;
        let near = subject(event)?;
        let far =
            u32::try_from(event.value).map_err(|_| unreadable(event.kind.name(), event.value))?;
        let Some(since) = self.cut.remove(&(seat, near.raw(), far)) else {
            return Ok(());
        };
        let ticks = tick
            .checked_sub(since)
            .ok_or_else(|| Failure::internal("a cable whole before it was cut"))?;
        let ms = ticks_ms(u64::from(ticks))?;
        let line = self.line(seat)?;
        add(&mut line.relaid, 1)?;
        add(&mut line.relay_ms, ms)?;
        line.relay_ms_max = line.relay_ms_max.max(ms);
        Ok(())
    }

    fn placed(&mut self, event: &Event) -> Result<(), Failure> {
        // A beacon with no seat is no Stake of a seat's.
        if event.seat.is_none() {
            return Ok(());
        }
        let seat = self.seat_of(event)?;
        let stake = subject(event)?;
        if self.stood.insert(stake) {
            add(&mut self.line(seat)?.stakes, 1)?;
        }
        Ok(())
    }

    /// The Stake a line names, its record made on first sight with `seat`.
    fn roll(&mut self, event: &Event) -> Result<(u8, &mut Roll), Failure> {
        let seat = self.seat_of(event)?;
        let stake = subject(event)?;
        let roll = self.rolls.entry(stake).or_insert(Roll {
            seat,
            standing: Standing::Off,
            ever_joined: false,
        });
        Ok((seat, roll))
    }

    fn commissioned(&mut self, event: &Event, tick: u32) -> Result<(), Failure> {
        let (seat, roll) = self.roll(event)?;
        if roll.standing == Standing::Off {
            roll.standing = Standing::Apart {
                since: tick,
                set_apart: false,
            };
        }
        if self.commissioned.insert(subject(event)?) {
            add(&mut self.line(seat)?.commissioned, 1)?;
        }
        Ok(())
    }

    fn joined(&mut self, event: &Event, tick: u32) -> Result<(), Failure> {
        let (seat, roll) = self.roll(event)?;
        // Only a Stake on the roll joins; every way onto it is told.
        if roll.standing == Standing::Off {
            return Err(Failure::internal(
                "the sim joined a Stake it never told was on the roll",
            ));
        }
        let apart = roll.apart_since();
        roll.standing = Standing::Joined;
        roll.ever_joined = true;
        match apart {
            Some(since) => self.out_of_force(seat, since, tick),
            None => Ok(()),
        }
    }

    fn set_apart(&mut self, event: &Event, tick: u32) -> Result<(), Failure> {
        let (seat, roll) = self.roll(event)?;
        // A Stake set apart was joined, whether or not its join was read.
        roll.ever_joined = true;
        roll.standing = Standing::Apart {
            since: tick,
            set_apart: true,
        };
        self.last_apart.insert(seat, tick);
        add(&mut self.line(seat)?.set_apart, 1)
    }

    fn off(&mut self, event: &Event, tick: u32) -> Result<(), Failure> {
        let Some(roll) = event.subject.and_then(|stake| self.rolls.get_mut(&stake)) else {
            return Ok(());
        };
        let apart = roll.apart_since();
        roll.standing = Standing::Off;
        let seat = roll.seat;
        match apart {
            Some(since) => self.out_of_force(seat, since, tick),
            None => Ok(()),
        }
    }

    fn skipped(&mut self, event: &Event) -> Result<(), Failure> {
        let seat = self.seat_of(event)?;
        let skipped = CardSkipped::of_value(event.value)
            .ok_or_else(|| unreadable(event.kind.name(), event.value))?;
        if skipped.contact_seat.raw() == seat || !skipped.contact_seat.is_some() {
            return Ok(());
        }
        let for_network = skipped.needs == Grade::Commissioned;
        let while_apart = for_network
            && self.rolls.values().any(|roll| {
                roll.seat == seat
                    && matches!(
                        roll.standing,
                        Standing::Apart {
                            set_apart: true,
                            ..
                        }
                    )
            });
        let line = self.line(seat)?;
        add(&mut line.skips_on_enemy, 1)?;
        if for_network {
            add(&mut line.skips_on_enemy_for_network, 1)?;
        }
        if while_apart {
            add(&mut line.skips_on_enemy_while_set_apart, 1)?;
        }
        Ok(())
    }

    fn killed(&mut self, event: &Event, tick: u32) -> Result<(), Failure> {
        let seat = self.seat_of(event)?;
        let shot = KillingShot::of_value(event.value)
            .ok_or_else(|| unreadable(event.kind.name(), event.value))?;
        if shot.victim_seat.raw() != seat {
            return Ok(());
        }
        let Some(apart) = self.last_apart.get(&seat).copied() else {
            return Ok(());
        };
        let ticks = tick
            .checked_sub(apart)
            .ok_or_else(|| Failure::internal("a kill before the fall it follows"))?;
        if ticks_ms(u64::from(ticks))? <= AFTER_A_FALL_MS {
            add(&mut self.line(seat)?.friendly_kills_after_fall, 1)?;
        }
        Ok(())
    }

    /// Add the time from `since` to `to` to `seat`'s out-of-force time.
    fn out_of_force(&mut self, seat: u8, since: u32, to: u32) -> Result<(), Failure> {
        let ticks = to
            .checked_sub(since)
            .ok_or_else(|| Failure::internal("a Stake joined before it was apart"))?;
        let ms = ticks_ms(u64::from(ticks))?;
        add(&mut self.line(seat)?.out_of_force_ms, ms)
    }

    fn finish(
        mut self,
        complete: bool,
        cost_per_voxel: Money,
        end: u32,
    ) -> Result<Network, Failure> {
        if self.last_tick > end {
            return Err(Failure::internal(
                "the sim told an event past the last tick the replay played",
            ));
        }
        let rolls: Vec<Roll> = self.rolls.values().copied().collect();
        for roll in rolls {
            if let Some(since) = roll.apart_since() {
                self.out_of_force(roll.seat, since, end)?;
            }
            if !roll.ever_joined {
                add(&mut self.line(roll.seat)?.never_joined, 1)?;
            }
        }
        let open: Vec<u8> = self.cut.keys().map(|(seat, _, _)| *seat).collect();
        for seat in open {
            add(&mut self.line(seat)?.still_cut, 1)?;
        }
        let price = u64::try_from(cost_per_voxel.raw())
            .map_err(|_| Failure::internal("a cable voxel priced below nothing"))?;
        for line in &mut self.seats {
            line.laid_dollars = line
                .voxels_laid
                .checked_mul(price)
                .ok_or_else(|| Failure::internal("more dollars than a u64 counts"))?;
        }
        Ok(Network {
            complete,
            seats: self.seats,
        })
    }
}

/// A line's subject, which every line this module reads by it carries.
fn subject(event: &Event) -> Result<AssetId, Failure> {
    event.subject.ok_or_else(|| {
        Failure::internal(format!(
            "the sim emitted `{}` about nothing",
            event.kind.name()
        ))
    })
}

/// `ticks` in game milliseconds.
fn ticks_ms(ticks: u64) -> Result<u64, Failure> {
    ticks
        .checked_mul(u64::from(MS_PER_TICK.unsigned_abs()))
        .ok_or_else(|| Failure::internal("more milliseconds than a u64 counts"))
}

/// A value this build cannot read.
fn unreadable(kind: &str, value: i64) -> Failure {
    Failure::internal(format!(
        "the sim emitted `{kind}` with a value this build cannot read: {value}"
    ))
}

/// Add `more` to `count`, refusing a count past a `u64`.
fn add(count: &mut u64, more: u64) -> Result<(), Failure> {
    *count = count
        .checked_add(more)
        .ok_or_else(|| Failure::internal("more events than a u64 counts"))?;
    Ok(())
}

/// The counts as the tally's `network` member.
#[must_use]
pub fn render(network: &Network) -> Json {
    let object = |members: Vec<(&str, Json)>| {
        Json::Object(
            members
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        )
    };
    object(vec![
        ("complete", Json::Bool(network.complete)),
        (
            "seats",
            Json::Array(
                network
                    .seats
                    .iter()
                    .map(|line| {
                        let mut by: Vec<(&str, Json)> = CutCause::ALL
                            .iter()
                            .zip(line.cut_by.iter())
                            .map(|(cause, count)| (cause.name(), number(count)))
                            .collect();
                        by.push(("untold", number(&line.cut_untold)));
                        object(vec![
                            ("seat", number(&line.seat)),
                            ("voxels_laid", number(&line.voxels_laid)),
                            ("laid_dollars", number(&line.laid_dollars)),
                            ("drone_ms", number(&line.drone_ms)),
                            ("cuts", number(&line.cuts)),
                            ("cut_by", object(by)),
                            ("relaid", number(&line.relaid)),
                            ("relay_ms", number(&line.relay_ms)),
                            ("relay_ms_max", number(&line.relay_ms_max)),
                            ("still_cut", number(&line.still_cut)),
                            ("stakes", number(&line.stakes)),
                            ("commissioned", number(&line.commissioned)),
                            ("never_joined", number(&line.never_joined)),
                            ("set_apart", number(&line.set_apart)),
                            ("out_of_force_ms", number(&line.out_of_force_ms)),
                            ("cable_waits", number(&line.cable_waits)),
                            ("skips_on_enemy", number(&line.skips_on_enemy)),
                            (
                                "skips_on_enemy_for_network",
                                number(&line.skips_on_enemy_for_network),
                            ),
                            (
                                "skips_on_enemy_while_set_apart",
                                number(&line.skips_on_enemy_while_set_apart),
                            ),
                            (
                                "friendly_kills_after_fall",
                                number(&line.friendly_kills_after_fall),
                            ),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::{AFTER_A_FALL_MS, network_of};
    use crate::scenario::run::Kept;
    use core::num::NonZeroU32;
    use pharmakos_sim::cable::CableRows;
    use pharmakos_sim::events::{
        CableCutValue, CardSkipped, CutCause, Event, EventKind, KillingShot,
    };
    use pharmakos_sim::holdfast::Grade;
    use pharmakos_sim::knowledge::AssetId;
    use pharmakos_sim::mandate::TargetBlocked;
    use pharmakos_sim::math::quantity::{MS_PER_TICK, Money, Tick};
    use pharmakos_sim::tables::{SeatId, StructureKind};

    fn line(tick: u32, kind: EventKind, seat: u8, subject: u32, value: i64) -> Kept {
        Kept {
            round: 1,
            event: Event {
                tick: Tick::new(tick),
                seq: 0,
                kind,
                seat: Some(SeatId::new(seat)),
                subject: Some(AssetId::new(subject)),
                at: None,
                value,
                told_at: None,
                knower: None,
            },
        }
    }

    fn ms(ticks: u32) -> u64 {
        u64::from(ticks) * u64::from(MS_PER_TICK.unsigned_abs())
    }

    /// The cable rows: `cost` a voxel, and five ticks of work.
    fn rows(cost: i64) -> CableRows {
        CableRows {
            cost_per_voxel: Money::new(cost),
            ticks_per_voxel: NonZeroU32::new(5).expect("five"),
            depth_voxels: 2,
            mark_ticks: NonZeroU32::new(1).expect("one"),
        }
    }

    /// The first tick past the window after a fall at tick `fall`.
    fn past_the_window(fall: u32) -> u32 {
        let window = AFTER_A_FALL_MS
            .checked_div(ms(1))
            .and_then(|ticks| u32::try_from(ticks).ok())
            .expect("a window in ticks");
        fall + window + 1
    }

    /// Seat 0's core (100) and a driven Stake (101) on the roll, a cable
    /// between them laid, cut by another seat's shell, re-laid, cut again
    /// with no cause told, and the Stake struck; skips and friendly kills
    /// between.
    fn a_match() -> Vec<Kept> {
        let core = 100;
        let stake = 101;
        let cut = |cause| {
            CableCutValue {
                far: AssetId::new(stake),
                cause,
            }
            .value()
        };
        let skip = |needs, contact| {
            CardSkipped {
                place: 1,
                needs,
                in_force: Grade::Vouched,
                contact_kind: 1,
                contact_seat: SeatId::new(contact),
                machine: pharmakos_sim::rote::Machine::Core,
            }
            .value()
        };
        let friendly = KillingShot {
            victim: AssetId::new(7),
            victim_seat: SeatId::new(0),
            victim_kind: None,
            firer_kind: None,
            victim_pursuing: false,
            victim_attacking: false,
        }
        .value();
        let cable_wait = 1 | (i64::from(StructureKind::Cable.id()) << 8);
        vec![
            line(10, EventKind::BeaconPlaced, 0, stake, 0),
            line(20, EventKind::StakeCommissioned, 0, core, 0),
            line(30, EventKind::CableLaid, 0, core, 12),
            line(31, EventKind::CableLaid, 0, core, 10),
            line(32, EventKind::BuildTargetBlocked, 0, core, cable_wait),
            line(40, EventKind::StakeCommissioned, 0, stake, 0),
            line(40, EventKind::StakeJoined, 0, core, 0),
            line(40, EventKind::StakeJoined, 0, stake, 0),
            line(
                100,
                EventKind::CableCut,
                0,
                core,
                cut(Some(CutCause::EnemyStray)),
            ),
            line(100, EventKind::StakeSetApart, 0, core, 0),
            line(100, EventKind::StakeSetApart, 0, stake, 0),
            line(
                110,
                EventKind::CardSkipped,
                0,
                50,
                skip(Grade::Commissioned, 1),
            ),
            line(111, EventKind::CardSkipped, 0, 50, skip(Grade::Vouched, 1)),
            line(
                112,
                EventKind::CardSkipped,
                0,
                50,
                skip(Grade::Commissioned, 0),
            ),
            line(120, EventKind::KillingShot, 0, 50, friendly),
            line(160, EventKind::CableWhole, 0, core, i64::from(stake)),
            line(160, EventKind::StakeJoined, 0, core, 0),
            line(160, EventKind::StakeJoined, 0, stake, 0),
            line(200, EventKind::CableCut, 0, core, cut(None)),
            line(200, EventKind::StakeSetApart, 0, core, 0),
            line(200, EventKind::StakeSetApart, 0, stake, 0),
            line(250, EventKind::StakeStruck, 0, stake, 0),
            line(
                past_the_window(200),
                EventKind::KillingShot,
                0,
                50,
                friendly,
            ),
        ]
    }

    #[test]
    fn slice_threes_measures_are_counted_from_the_lines() {
        let kept = a_match();
        let last = past_the_window(200);
        let counted = network_of(&kept, 2, 0, rows(3), last).expect("counted");
        assert!(counted.complete);
        let zero = counted.seats.first().expect("seat 0");
        assert_eq!(zero.voxels_laid, 2);
        assert_eq!(zero.laid_dollars, 6);
        // Each voxel's five ticks of work, and the 12 and 10 ticks waited.
        assert_eq!(zero.drone_ms, ms(5 + 12 + 5 + 10));
        assert_eq!(zero.cuts, 2);
        assert_eq!(zero.cut_by, [0, 1, 0, 0, 0, 0]);
        assert_eq!(zero.cut_untold, 1);
        assert_eq!(
            (zero.relaid, zero.relay_ms, zero.relay_ms_max),
            (1, ms(60), ms(60))
        );
        assert_eq!(zero.still_cut, 1);
        assert_eq!(
            (zero.stakes, zero.commissioned, zero.never_joined),
            (2, 2, 0)
        );
        assert_eq!(zero.set_apart, 4);
        assert_eq!(zero.cable_waits, 1);
        // The core: 20 to 40, 100 to 160, and 200 to the last tick played;
        // the driven Stake: 100 to 160 and 200 to its strike at 250.
        assert_eq!(
            zero.out_of_force_ms,
            ms(20) + ms(60) + ms(last - 200) + ms(60) + ms(50)
        );
        assert_eq!(
            (
                zero.skips_on_enemy,
                zero.skips_on_enemy_for_network,
                zero.skips_on_enemy_while_set_apart
            ),
            (2, 1, 1)
        );
        assert_eq!(zero.friendly_kills_after_fall, 1);
        let one = counted.seats.get(1).expect("seat 1 is listed");
        assert_eq!((one.stakes, one.voxels_laid, one.cuts), (1, 0, 0));
    }

    #[test]
    fn a_stake_put_on_the_roll_and_never_joined_is_said() {
        // No line after the commission: its time runs to the last tick the
        // replay played, not to the last line read.
        let kept = vec![line(5, EventKind::StakeCommissioned, 1, 9, 0)];
        let counted = network_of(&kept, 2, 3, rows(1), 25).expect("counted");
        assert!(!counted.complete);
        let one = counted.seats.get(1).expect("seat 1");
        assert_eq!((one.commissioned, one.never_joined), (1, 1));
        assert_eq!(one.out_of_force_ms, ms(20));
    }

    #[test]
    fn a_fallen_end_a_claimed_column_and_a_neutral_contact_are_not_counted() {
        let cut = CableCutValue {
            far: AssetId::new(101),
            cause: Some(CutCause::Collapse),
        }
        .value();
        let claimed = i64::from(TargetBlocked::ColumnClaimed.id())
            | (i64::from(StructureKind::Cable.id()) << 8);
        let neutral = CardSkipped {
            place: 1,
            needs: Grade::Commissioned,
            in_force: Grade::Vouched,
            contact_kind: 1,
            contact_seat: SeatId::NEUTRAL,
            machine: pharmakos_sim::rote::Machine::Core,
        }
        .value();
        let kept = vec![
            line(10, EventKind::CableCut, 0, 100, cut),
            line(11, EventKind::BuildTargetBlocked, 0, 100, claimed),
            line(12, EventKind::CardSkipped, 0, 50, neutral),
            line(20, EventKind::BeaconDestroyed, 0, 101, 0),
        ];
        let counted = network_of(&kept, 1, 0, rows(1), 30).expect("counted");
        let zero = counted.seats.first().expect("seat 0");
        assert_eq!((zero.cuts, zero.cut_by[4]), (1, 1));
        assert_eq!((zero.still_cut, zero.relaid), (0, 0));
        assert_eq!(zero.cable_waits, 0);
        assert_eq!(zero.skips_on_enemy, 0);
    }

    #[test]
    fn a_line_this_build_cannot_read_is_refused() {
        let kept = vec![line(1, EventKind::CableCut, 0, 1, 1 << 50)];
        assert!(network_of(&kept, 1, 0, rows(1), 1).is_err());
        // A join of a Stake never told on the roll.
        let kept = vec![line(1, EventKind::StakeJoined, 0, 9, 0)];
        assert!(network_of(&kept, 1, 0, rows(1), 1).is_err());
        // A line past the last tick played.
        let kept = vec![line(9, EventKind::StakeCommissioned, 0, 9, 0)];
        assert!(network_of(&kept, 1, 0, rows(1), 8).is_err());
        // Lines out of tick order.
        let kept = vec![
            line(5, EventKind::StakeCommissioned, 0, 9, 0),
            line(4, EventKind::StakeCommissioned, 0, 8, 0),
        ];
        assert!(network_of(&kept, 1, 0, rows(1), 9).is_err());
        // A line for no seat.
        let mut seatless = line(1, EventKind::CableLaid, 0, 9, 0);
        seatless.event.seat = None;
        assert!(network_of(&[seatless], 1, 0, rows(1), 9).is_err());
    }
}
