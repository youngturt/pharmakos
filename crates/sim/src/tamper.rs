// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tampering by hand (M6's `tamp0`; `docs/design/study.md`, section 3.5;
//! `gp.v1.TamperRow`): a commander works at another seat's machine, or at its
//! Stake's key-core, and strips it.
//!
//! **A stripped machine** ignores the rote its Stake installed and runs its
//! kind's basic rote ([`crate::rote::Runs`]), until its own seat's commander
//! installs a rote for its kind there again or scans the Stake. A strip changes
//! nothing else: no grade, no record, no order.
//!
//! **Doubt** (M6's `tamp1`; `study.md`, sections 3.4 and 3.8). A hand its
//! seat's sensors see at work at a Stake, and a stripped machine its Proving
//! House's log finds, are each a mark against the Stake ([`Mark`]), and
//! nothing else is. A marked Stake is **in doubt** until its own seat's
//! commander scans it ([`ScanFound`]): it keeps its grade and its joins, and
//! studies nothing.
//!
//! **The work.** The commander walks to the target, spends the visit
//! handshake, then works for the act's own time ([`TamperRows::work`]), which
//! is fixed when the work starts. The work is broken, with nothing applied,
//! when the commander is hit, leaves reach, or the target falls. "Hit" is an
//! enemy's damage landing on it ([`crate::tables::Arms::attacked_at`]), healed
//! since or not, or the interpreter's own damage marker
//! ([`crate::interpreter::PlanState::last_damage`]), which reads its hit points
//! falling whatever took them, a fall among them.
//!
//! **Nothing is read from afar.** What the act finds -- whether the Stake
//! stands, whether a machine stands on the named column -- is read on arrival
//! and never as the step starts, so a step answers nothing about a place its
//! commander has not walked to. A Stake is walked to where the commander's own
//! seat last saw it.

use core::num::NonZeroU32;

use crate::holdfast::Grade;
use crate::rote::Machine;
use crate::rules::RulesError;
use crate::tables::{BeaconId, SeatId, StructureKind};
use pharmakos_proto::gp;

/// What one act's work takes: a positive whole number of ticks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Work {
    ticks: NonZeroU32,
    ms: i32,
}

impl Work {
    /// The rules row `field`, or the refusal naming it.
    fn read(field: &str, ms: u32) -> Result<Work, RulesError> {
        let ticks = u32::try_from(crate::study::whole_ticks(field, ms)?)
            .ok()
            .and_then(NonZeroU32::new)
            .ok_or_else(|| RulesError::OutOfRange {
                field: field.to_owned(),
                value: format!("{ms}; work at a machine takes a positive time"),
            })?;
        let ms = i32::try_from(ms).map_err(|_| RulesError::OutOfRange {
            field: field.to_owned(),
            value: format!("{ms}; past the longest time a row prices"),
        })?;
        Ok(Work { ticks, ms })
    }

    /// In ticks, as the interpreter charges it.
    #[must_use]
    pub const fn ticks(self) -> NonZeroU32 {
        self.ticks
    }

    /// In game milliseconds, as the Ledger and the editor price it.
    #[must_use]
    pub const fn ms(self) -> i32 {
        self.ms
    }
}

/// The `tamper` block of the rules table, typed at load.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TamperRows {
    machine: Work,
    unkeyed: Work,
    vouched: Work,
    commissioned: Work,
}

impl TamperRows {
    /// Read the block.
    ///
    /// # Errors
    ///
    /// [`RulesError::MissingBlock`] for a table with no `tamper` block or no
    /// `strip_core_ms` in it, and [`RulesError::OutOfRange`] for a time that
    /// is nought, no whole number of ticks or past an `i32` of milliseconds.
    pub fn read(message: &gp::v1::RulesTable) -> Result<TamperRows, RulesError> {
        let tamper = message
            .tamper
            .as_ref()
            .ok_or(RulesError::MissingBlock("tamper"))?;
        let core = tamper
            .strip_core_ms
            .as_ref()
            .ok_or(RulesError::MissingBlock("tamper.strip_core_ms"))?;
        Ok(TamperRows {
            machine: Work::read("tamper.strip_machine_ms", tamper.strip_machine_ms)?,
            unkeyed: Work::read("tamper.strip_core_ms.unkeyed", core.unkeyed)?,
            vouched: Work::read("tamper.strip_core_ms.vouched", core.vouched)?,
            commissioned: Work::read("tamper.strip_core_ms.commissioned", core.commissioned)?,
        })
    }

    /// What `act` takes at a Stake with `grade` in force.
    #[must_use]
    pub const fn work(&self, act: Act, grade: Grade) -> Work {
        match act {
            Act::StripMachine { .. } => self.machine,
            Act::StripStake => match grade {
                Grade::Unkeyed => self.unkeyed,
                Grade::Vouched => self.vouched,
                Grade::Commissioned => self.commissioned,
            },
        }
    }
}

/// What the commander does at the target (`gp.v1.TamperRow.Act`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    /// Strip the one machine on this voxel's column, at any height.
    StripMachine {
        /// The voxel the playbook wrote.
        at: [i16; 3],
    },
    /// Strip the whole Stake, at its key-core: every finished machine homed
    /// to it, the core's own gun among them at a core.
    StripStake,
}

/// The enemy Stake a tampering step names: its `e_NN` handle, and what the
/// seal pinned the handle to ([`crate::interpreter::Plan::pin_foreign`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target {
    /// The handle's number.
    pub handle: u32,
    /// The beacon the handle names for the sealing seat, or `None` while the
    /// plan is not sealed, or for a handle that names nothing.
    pub pinned: Option<BeaconId>,
}

/// What a strip found at its target on arrival.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Found {
    /// One finished machine: its structure row and its kind.
    Machine {
        /// The structure table's row.
        row: usize,
        /// Its kind, one that runs a rote.
        kind: StructureKind,
    },
    /// The Stake, standing.
    Stake,
}

/// What a `tamper_done` line's value holds
/// ([`crate::events::EventKind::TamperDone`]): the act's wire number
/// (`gp.v1.TamperRow.Act`) in bits 0-7 and, for one machine, its
/// [`StructureKind::id`] in bits 8-15, which are zero for a Stake. Bits 16-63
/// are zero, so the value is never negative.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stripped {
    /// One machine, by its kind.
    Machine(StructureKind),
    /// The whole Stake.
    Stake,
}

impl Stripped {
    /// `STRIP_MACHINE` on the wire.
    const MACHINE: i64 = 1;
    /// `STRIP_STAKE` on the wire.
    const STAKE: i64 = 2;

    /// The line's value.
    #[must_use]
    pub fn encode(self) -> i64 {
        match self {
            Stripped::Machine(kind) => Self::MACHINE | (i64::from(kind.id()) << 8),
            Stripped::Stake => Self::STAKE,
        }
    }

    /// The value a line carries, read back; `None` when it names no act or no
    /// kind that runs a rote, or holds bits the layout does not use.
    #[must_use]
    pub fn of_value(value: i64) -> Option<Stripped> {
        match value & 0xFF {
            Self::MACHINE => {
                let kind = StructureKind::from_id(u8::try_from(value >> 8).ok()?)?;
                Machine::of_kind(kind).map(|_| Stripped::Machine(kind))
            }
            Self::STAKE if value == Self::STAKE => Some(Stripped::Stake),
            _ => None,
        }
    }
}

/// What broke a commander's work before it was done ([`Broken::by`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BrokenBy {
    /// The commander was hit, or fell.
    Hit,
    /// It left reach of the target.
    OutOfReach,
    /// The machine or the Stake it worked at is gone.
    TargetGone,
    /// Its orders stopped there: the Push ended, or
    /// its seat left the match.
    Stopped,
}

impl BrokenBy {
    /// Every cause, in id order.
    pub const ALL: [BrokenBy; 4] = [
        BrokenBy::Hit,
        BrokenBy::OutOfReach,
        BrokenBy::TargetGone,
        BrokenBy::Stopped,
    ];

    /// The id a line's value holds. Additive only: never reuse, never
    /// renumber; 0 is no cause said.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            BrokenBy::Hit => 1,
            BrokenBy::OutOfReach => 2,
            BrokenBy::TargetGone => 3,
            BrokenBy::Stopped => 4,
        }
    }
}

/// What a `tamper_broken` line's value holds
/// ([`crate::events::EventKind::TamperBroken`]): how many ticks of the work
/// were left in bits 0-31, and what broke it ([`BrokenBy::id`]) in bits
/// 32-39, 0 in a line written before the cause was said (M6's `tamp4a`). Bits
/// 40-63 are zero.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Broken {
    /// Ticks of the work left when it broke.
    pub left: u32,
    /// What broke it, or `None` for a line that does not say.
    pub by: Option<BrokenBy>,
}

impl Broken {
    /// The line's value.
    #[must_use]
    pub fn encode(self) -> i64 {
        i64::from(self.left) | (i64::from(self.by.map_or(0, BrokenBy::id)) << 32)
    }

    /// The value a line carries, read back; `None` when it names a cause this
    /// build does not, or holds bits the layout does not use.
    #[must_use]
    pub fn of_value(value: i64) -> Option<Broken> {
        let [l0, l1, l2, l3, cause, rest @ ..] = value.to_le_bytes();
        if rest.iter().any(|byte| *byte != 0) {
            return None;
        }
        let by = match cause {
            0 => None,
            id => Some(BrokenBy::ALL.into_iter().find(|by| by.id() == id)?),
        };
        Some(Broken {
            left: u32::from_le_bytes([l0, l1, l2, l3]),
            by,
        })
    }
}

/// A commander at another seat's machine or key-core now, with its handshake
/// or its work under way ([`crate::world::World::hand_at_work`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HandAtWork {
    /// The enemy Stake it works at.
    pub beacon: BeaconId,
    /// The machine's place, or the key-core's.
    pub at: [crate::math::fixed::Fx; 3],
    /// What it strips once it is done.
    pub strips: Stripped,
    /// Whether the work has started: `false` while the handshake runs.
    pub working: bool,
    /// Ticks left of the work, or of the handshake before it.
    pub left: u32,
}

/// Why a Stake was marked, as a `marked_against` line's value holds it
/// ([`crate::events::EventKind::MarkedAgainst`]): the cause's id in bits 0-7
/// (1 a hand seen, 2 a log anomaly); the machine's [`StructureKind::id`] in
/// bits 8-15, 0 for the key-core and a core's own gun; and, for a hand seen,
/// the commander's seat plus one in bits 16-23, which are zero for a log
/// anomaly, whose log cannot know. Bits 24-63 are zero.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    /// The Stake's seat saw an enemy commander at work on a tampering act.
    HandSeen {
        /// Whose commander.
        by: SeatId,
        /// The machine it worked at, or `None` for the key-core.
        machine: Option<StructureKind>,
    },
    /// The House's log found a machine that runs other than the rote its
    /// Stake installed for it.
    LogAnomaly {
        /// The machine, or `None` for a core's own gun.
        machine: Option<StructureKind>,
    },
}

impl Mark {
    const HAND_SEEN: i64 = 1;
    const LOG_ANOMALY: i64 = 2;

    /// The value of a line told `carried` ticks after the mark's cause was
    /// seen: [`Mark::encode`], and that time in bits 32-62 in game
    /// milliseconds, as a [`crate::events::SightingLine`] carries one (M7's
    /// `sense1b3`). 0 for a hand its Stake's own sensors saw, as every line
    /// written before it.
    #[must_use]
    pub fn told(self, carried: u32) -> i64 {
        self.encode() | crate::events::carried_bits(carried)
    }

    /// How long the mark's cause was carried before it was told, in game
    /// milliseconds: bits 32-62 of a line's value. `None` for a negative value,
    /// which no line writes.
    #[must_use]
    pub fn carried_ms(value: i64) -> Option<u32> {
        crate::events::SightingLine::of_value(value).map(|line| line.carried_ms)
    }

    /// The mark's own bits of a line's value: its cause in bits 0-7, the
    /// machine's kind in bits 8-15 and a hand's seat plus one in bits 16-23.
    #[must_use]
    pub fn encode(self) -> i64 {
        let kind = |machine: Option<StructureKind>| {
            machine.map_or(0, |machine| i64::from(machine.id()) << 8)
        };
        match self {
            Mark::HandSeen { by, machine } => {
                Self::HAND_SEEN | kind(machine) | ((i64::from(by.raw()) + 1) << 16)
            }
            Mark::LogAnomaly { machine } => Self::LOG_ANOMALY | kind(machine),
        }
    }

    /// The value a line carries, read back; `None` when it names no cause, no
    /// seat for a hand, a kind that runs no rote, or holds bits the layout
    /// does not use.
    #[must_use]
    pub fn of_value(value: i64) -> Option<Mark> {
        // Bits 32-62 are how long it was carried ([`Mark::carried_ms`]).
        let [cause, kind, seat, 0, ..] = value.to_le_bytes() else {
            return None;
        };
        if value < 0 {
            return None;
        }
        let machine = match kind {
            0 => None,
            id => {
                let kind = StructureKind::from_id(id)?;
                Some(Machine::of_kind(kind).map(|_| kind)?)
            }
        };
        match i64::from(cause) {
            Self::HAND_SEEN => {
                let by = SeatId::new(seat.checked_sub(1)?);
                by.is_some().then_some(Mark::HandSeen { by, machine })
            }
            Self::LOG_ANOMALY if seat == 0 => Some(Mark::LogAnomaly { machine }),
            _ => None,
        }
    }
}

/// What a scan found, as a `stake_scanned` line's value holds it
/// ([`crate::events::EventKind::StakeScanned`]): how many of the Stake's
/// Sentries were stripped in bits 0-15, its autocannons in bits 16-31 and its
/// mortars in bits 32-47; whether a core's own gun was in bit 48; and whether
/// the scan ended a doubt in bit 49. Bits 50-63 are zero.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ScanFound {
    /// Stripped Sentries.
    pub sentries: u16,
    /// Stripped autocannons.
    pub autocannons: u16,
    /// Stripped mortars.
    pub mortars: u16,
    /// Whether the core's own gun was stripped.
    pub core: bool,
    /// Whether the Stake was in doubt.
    pub doubt: bool,
}

impl ScanFound {
    /// How many machines were stripped: what the scan's time grows with.
    #[must_use]
    pub fn stripped(self) -> u32 {
        u32::from(self.sentries)
            .saturating_add(u32::from(self.autocannons))
            .saturating_add(u32::from(self.mortars))
            .saturating_add(u32::from(self.core))
    }

    /// Whether the scan found nothing to mend and no doubt to end: then it is
    /// the countersign, and the Stake's run stands.
    #[must_use]
    pub fn is_clean(self) -> bool {
        self == ScanFound::default()
    }

    /// The line's value.
    #[must_use]
    pub fn encode(self) -> i64 {
        i64::from(self.sentries)
            | (i64::from(self.autocannons) << 16)
            | (i64::from(self.mortars) << 32)
            | (i64::from(self.core) << 48)
            | (i64::from(self.doubt) << 49)
    }

    /// The value a line carries, read back; `None` when it holds bits the
    /// layout does not use.
    #[must_use]
    pub fn of_value(value: i64) -> Option<ScanFound> {
        let [s0, s1, a0, a1, m0, m1, flags, rest] = value.to_le_bytes();
        (flags <= 3 && rest == 0).then_some(ScanFound {
            sentries: u16::from_le_bytes([s0, s1]),
            autocannons: u16::from_le_bytes([a0, a1]),
            mortars: u16::from_le_bytes([m0, m1]),
            core: flags & 1 != 0,
            doubt: flags & 2 != 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Act, Broken, BrokenBy, Mark, ScanFound, Stripped, TamperRows};
    use crate::holdfast::Grade;
    use crate::tables::{SeatId, StructureKind};
    use pharmakos_proto::gp::v1::rules_table::tamper::StripCore;
    use pharmakos_proto::gp::v1::{RulesTable, rules_table::Tamper, tamper_row};

    fn table(machine: u32, core: [u32; 3]) -> RulesTable {
        let [unkeyed, vouched, commissioned] = core;
        RulesTable {
            tamper: Some(Tamper {
                strip_machine_ms: machine,
                strip_core_ms: Some(StripCore {
                    unkeyed,
                    vouched,
                    commissioned,
                }),
            }),
            ..RulesTable::default()
        }
    }

    #[test]
    fn each_act_takes_its_own_time_and_a_stakes_grade_sets_its() {
        let rows = TamperRows::read(&table(8_000, [20_000, 30_000, 40_000]))
            .unwrap_or_else(|error| panic!("{error:?}"));
        let gun = Act::StripMachine { at: [1, 2, 3] };
        for grade in [Grade::Unkeyed, Grade::Vouched, Grade::Commissioned] {
            assert_eq!(rows.work(gun, grade).ticks().get(), 160);
        }
        let stake = |grade| rows.work(Act::StripStake, grade);
        assert_eq!(stake(Grade::Unkeyed).ms(), 20_000);
        assert_eq!(stake(Grade::Vouched).ticks().get(), 600);
        assert_eq!(stake(Grade::Commissioned).ticks().get(), 800);
    }

    #[test]
    fn a_time_of_nought_or_no_whole_tick_is_refused() {
        assert!(TamperRows::read(&table(0, [50, 50, 50])).is_err());
        assert!(TamperRows::read(&table(75, [50, 50, 50])).is_err());
        assert!(TamperRows::read(&table(50, [0, 50, 50])).is_err());
        assert!(TamperRows::read(&table(50, [50, 60, 50])).is_err());
        assert!(TamperRows::read(&table(50, [50, 50, 4_294_967_250])).is_err());
        assert!(TamperRows::read(&table(50, [50, 50, 50])).is_ok());
        assert!(TamperRows::read(&RulesTable::default()).is_err());
        let mut coreless = table(50, [50, 50, 50]);
        if let Some(tamper) = coreless.tamper.as_mut() {
            tamper.strip_core_ms = None;
        }
        assert!(TamperRows::read(&coreless).is_err());
    }

    #[test]
    fn a_done_lines_value_reads_back_and_nothing_else_does() {
        for kind in [
            StructureKind::Sentry,
            StructureKind::Autocannon,
            StructureKind::Mortar,
        ] {
            let said = Stripped::Machine(kind);
            assert_eq!(Stripped::of_value(said.encode()), Some(said));
            assert_eq!(Stripped::of_value(said.encode() | (1 << 16)), None);
        }
        let stake = Stripped::Stake;
        assert_eq!(Stripped::of_value(stake.encode()), Some(stake));
        assert_eq!(Stripped::of_value(stake.encode() | (1 << 8)), None);
        let generator = Stripped::Machine(StructureKind::Generator).encode();
        for value in [0, 1, 3, generator, -1, i64::MIN, i64::MAX] {
            assert_eq!(Stripped::of_value(value), None, "{value}");
        }
    }

    /// A value written before the cause was said holds the ticks alone, and
    /// reads back as a break with no cause.
    #[test]
    fn a_broken_lines_value_reads_back_and_nothing_else_does() {
        for left in [0, 40, u32::MAX] {
            assert_eq!(
                Broken::of_value(i64::from(left)),
                Some(Broken { left, by: None })
            );
            for by in BrokenBy::ALL {
                let said = Broken { left, by: Some(by) };
                assert_eq!(Broken::of_value(said.encode()), Some(said));
                assert_eq!(Broken::of_value(said.encode() | (1 << 40)), None);
            }
        }
        for value in [5_i64 << 32, -1, i64::MIN, i64::MAX] {
            assert_eq!(Broken::of_value(value), None, "{value}");
        }
    }

    #[test]
    fn a_marks_value_reads_back_and_nothing_else_does() {
        let by = SeatId::new(2);
        for machine in [
            None,
            Some(StructureKind::Sentry),
            Some(StructureKind::Autocannon),
            Some(StructureKind::Mortar),
        ] {
            for mark in [
                Mark::HandSeen { by, machine },
                Mark::HandSeen {
                    by: SeatId::new(0),
                    machine,
                },
                Mark::LogAnomaly { machine },
            ] {
                assert_eq!(Mark::of_value(mark.encode()), Some(mark));
                assert_eq!(Mark::of_value(mark.encode() | (1 << 24)), None);
            }
        }
        let generator = i64::from(StructureKind::Generator.id()) << 8;
        let log = Mark::LogAnomaly { machine: None }.encode();
        // No cause, a hand of no seat, a cause past the last, a log that names
        // a seat, and a Generator.
        for value in [0, 1, 3, log | (1 << 16), log | generator] {
            assert_eq!(Mark::of_value(value), None, "{value}");
        }
        assert_eq!(Mark::of_value(i64::MIN), None);
        assert_eq!(Mark::of_value(-1), None);
    }

    #[test]
    fn a_scans_value_reads_back_and_nothing_else_does() {
        let full = ScanFound {
            sentries: u16::MAX,
            autocannons: 2,
            mortars: u16::MAX,
            core: true,
            doubt: true,
        };
        let quiet = ScanFound::default();
        let doubt = ScanFound {
            doubt: true,
            ..quiet
        };
        for found in [
            full,
            quiet,
            doubt,
            ScanFound {
                core: true,
                ..quiet
            },
        ] {
            assert_eq!(ScanFound::of_value(found.encode()), Some(found));
            assert_eq!(ScanFound::of_value(found.encode() | (1 << 50)), None);
        }
        assert_eq!(ScanFound::of_value(-1), None);
        assert!(quiet.is_clean() && !doubt.is_clean());
        assert_eq!((doubt.stripped(), full.stripped()), (0, 131_073));
    }

    #[test]
    fn the_value_writes_the_acts_wire_numbers() {
        let machine = Stripped::Machine(StructureKind::Sentry).encode() & 0xFF;
        assert_eq!(machine, i64::from(i32::from(tamper_row::Act::StripMachine)));
        let stake = Stripped::Stake.encode();
        assert_eq!(stake, i64::from(i32::from(tamper_row::Act::StripStake)));
    }
}
