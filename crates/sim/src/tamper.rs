// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tampering by hand (M6's `tamp0`; `docs/design/study.md`, section 3.5;
//! `gp.v1.TamperRow`): a commander works at another seat's machine, or at its
//! Stake's key-core, and strips it.
//!
//! **A stripped machine** ignores the rote its Stake installed and runs its
//! kind's basic rote ([`crate::rote::Runs`]), until its own seat's commander
//! installs a rote for its kind there again. A strip changes nothing else: no
//! grade, no record, no order.
//!
//! **The work.** The commander walks to the target, spends the visit
//! handshake, then works for the act's own time ([`TamperRows::work`]), which
//! is fixed when the work starts. The work is broken, with nothing applied,
//! when the commander is hit, leaves reach, or the target falls. "Hit" is the
//! interpreter's own damage marker
//! ([`crate::interpreter::PlanState::last_damage`]), the one the reflex reads.
//!
//! **Nothing is read from afar.** What the act finds -- whether the Stake
//! stands, whether a machine stands on the named column -- is read on arrival
//! and never as the step starts, so a step answers nothing about a place its
//! commander has not walked to.

use core::num::NonZeroU32;

use crate::holdfast::Grade;
use crate::math::fixed::Fx;
use crate::rote::Machine;
use crate::rules::RulesError;
use crate::tables::{BeaconId, StructureKind};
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
    /// Where that beacon stands, written by the seal
    /// ([`crate::world::World::seal_playbook`]): a beacon never moves, and one
    /// that falls before the commander arrives may have left its row, so the
    /// place it walks to is kept here.
    pub at: Option<[Fx; 3]>,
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

#[cfg(test)]
mod tests {
    use super::{Act, Stripped, TamperRows};
    use crate::holdfast::Grade;
    use crate::tables::StructureKind;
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

    #[test]
    fn the_value_writes_the_acts_wire_numbers() {
        let machine = Stripped::Machine(StructureKind::Sentry).encode() & 0xFF;
        assert_eq!(machine, i64::from(i32::from(tamper_row::Act::StripMachine)));
        let stake = Stripped::Stake.encode();
        assert_eq!(stake, i64::from(i32::from(tamper_row::Act::StripStake)));
    }
}
