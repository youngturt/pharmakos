// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Research: the Proving House, proof and the Ledger's grants of algs (M5;
//! `docs/design/study.md`, sections 3.1 to 3.3, 3.8 and 3.9; decisions-log
//! item 324). The code name is `study`, never `research`, which is the
//! sim's fork feature (AGENTS.md section 3, rule 1).
//!
//! # What is kept
//!
//! - **The Houses' lines** ([`HouseRow`]): each Proving House's line, keyed
//!   by its structure id (row and generation), written when a Build target
//!   raises it and rewritten by an install row's `reline`.
//! - **The Stakes' runs** ([`StakeRow`]): for every Stake of a seat that has
//!   a finished House, how many ticks it has been online, and three flags
//!   for the Push (online at least one tick, countersigned, its book
//!   marked). The run waits through an outage and a doubt, and only a scan
//!   that found something or ended a doubt restarts it.
//! - **The benches** ([`BenchRow`]): per Stake per line, while at least one
//!   finished House on the line stands there, the proof kept and loose.
//! - **The seats' lines** ([`LineRow`]): per seat per line, the step the
//!   Ledger has granted up to, the proof banked from benches that went, and
//!   the proof entered at settlements toward the next step.
//! - **The challenge-credit table**: each (machine, stranger) pair already
//!   credited this Push, so a challenge passed is credited once per machine
//!   per stranger per Push.
//!
//! All of it is **hashed state** (AGENTS.md section 4.8), one block after
//! the marks ([`StudyTable::HASH_TAG`]) that writes nothing while the table
//! holds nothing and no Build target names a line, so a match with no House
//! keeps its chain (item 136's block rule); and it is carried in the
//! snapshot from version 24 ([`crate::snapshot::SNAPSHOT_VERSION`]).
//!
//! Whether a Stake is online and whether it is witnessed are derived each
//! tick, like the grade in force, and never stored (`study.md` 3.9).
//!
//! # Doubt
//!
//! A mark against a Stake puts it in doubt (M6's `tamp1`;
//! [`crate::world::World::mark_stakes`]; `study.md` 3.4): it is offline, its
//! benches' loose proof is void, and every Push in which it is in doubt on any
//! tick has its book marked, which pays no clean book. Its own commander's
//! scan ends the doubt. The doubt itself is a beacon column, not a row here.

use crate::reserved::Reserved;
use crate::rules::RulesError;
use core::num::NonZeroU32;
use pharmakos_proto::gp;
use pharmakos_proto::gp::v1::Licence;

/// A line of research (`gp.v1.BuildTarget.Line`; `study.md` section 3.1).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Line {
    /// The judgement line: arming, clear line, clear blast, target choice.
    Judgement,
    /// The kin line: the kin tag, kin on the network.
    Kin,
}

/// The judgement line's steps, in the order the Ledger grants them.
const JUDGEMENT_STEPS: [Licence; 4] = [
    Licence::Arming,
    Licence::ClearLine,
    Licence::ClearBlast,
    Licence::TargetChoice,
];

/// The kin line's steps, in the order the Ledger grants them.
const KIN_STEPS: [Licence; 2] = [Licence::KinTag, Licence::KinNetwork];

impl Line {
    /// Every line, in ascending id.
    pub const ALL: [Line; 2] = [Line::Judgement, Line::Kin];

    /// The id the hash, the snapshot and the events write: the line's
    /// `gp.v1.BuildTarget.Line` wire value. Additive only.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Line::Judgement => 1,
            Line::Kin => 2,
        }
    }

    /// The line an id names, or `None` for zero or an id this build does
    /// not define.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<Line> {
        match id {
            1 => Some(Line::Judgement),
            2 => Some(Line::Kin),
            _ => None,
        }
    }

    /// The line a playbook's `gp.v1.BuildTarget.Line` names, or `None` for the
    /// unspecified zero and a value this build does not define.
    #[must_use]
    pub fn of_wire(value: i32) -> Option<Line> {
        match gp::v1::build_target::Line::try_from(value).ok()? {
            gp::v1::build_target::Line::Judgement => Some(Line::Judgement),
            gp::v1::build_target::Line::Kin => Some(Line::Kin),
            gp::v1::build_target::Line::Unspecified => None,
        }
    }

    /// The line's steps, the algs and parts the Ledger grants in turn.
    #[must_use]
    pub const fn steps(self) -> &'static [Licence] {
        match self {
            Line::Judgement => &JUDGEMENT_STEPS,
            Line::Kin => &KIN_STEPS,
        }
    }

    /// The line `licence` is a step of, or `None` for a licence no study
    /// grants: a structure's.
    #[must_use]
    pub fn of_step(licence: Licence) -> Option<Line> {
        Line::ALL
            .into_iter()
            .find(|line| line.steps().contains(&licence))
    }
}

/// One step of the log's pace, in ticks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RampStep {
    /// From how many ticks into the run.
    pub after_ticks: u64,
    /// Proof per online tick from then on; at least 1.
    pub pace: u64,
}

/// How many reasons [`StudyDrop`] counts: one counter each.
const STUDY_DROPS: usize = 15;
const _: () = assert!(StudyDrop::ALL.len() == STUDY_DROPS);

/// The most steps the log's ramp may have: a table with more is refused at
/// load. A bound on the rules text, not on play.
pub const MAX_RAMP_STEPS: usize = 16;

/// The most machines one Stake can hold stripped: every structure the world's
/// table holds, and a core's own gun.
const MOST_STRIPPED: u32 = crate::world::STRUCTURE_ROWS + 1;

/// The `scan` block of the rules table, typed at load.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ScanRows {
    base_ticks: NonZeroU32,
    base_ms: i32,
    per_stripped_ticks: NonZeroU32,
}

impl ScanRows {
    /// Read the block.
    ///
    /// # Errors
    ///
    /// [`RulesError::MissingBlock`] without it, and [`RulesError::OutOfRange`]
    /// naming the row for a time that is nought or no whole number of ticks, a
    /// base past the longest time a row prices, and a time a machine that
    /// would let the longest scan pass the tick counter.
    fn read(message: &gp::v1::RulesTable) -> Result<ScanRows, RulesError> {
        let scan = message
            .scan
            .as_ref()
            .ok_or(RulesError::MissingBlock("scan"))?;
        let base_ticks = whole_ticks("scan.base_ms", scan.base_ms)?;
        let base_ticks = u32::try_from(base_ticks)
            .ok()
            .and_then(NonZeroU32::new)
            .ok_or_else(|| RulesError::OutOfRange {
                field: "scan.base_ms".to_owned(),
                value: format!("{}; a scan takes a positive time", scan.base_ms),
            })?;
        let base_ms = i32::try_from(scan.base_ms).map_err(|_| RulesError::OutOfRange {
            field: "scan.base_ms".to_owned(),
            value: format!("{}; past the longest time a row prices", scan.base_ms),
        })?;
        let per_stripped_refused = |why: &str| RulesError::OutOfRange {
            field: "scan.per_stripped_ms".to_owned(),
            value: format!("{}; {why}", scan.per_stripped_ms),
        };
        let per_stripped_ticks =
            u32::try_from(whole_ticks("scan.per_stripped_ms", scan.per_stripped_ms)?)
                .ok()
                .and_then(NonZeroU32::new)
                .ok_or_else(|| per_stripped_refused("a stripped machine takes a positive time"))?;
        // The longest scan there can be, every structure the world holds and
        // a core's own gun stripped, is a time a tick count holds: refused
        // here, so no scan's length is ever capped while the match runs.
        per_stripped_ticks
            .get()
            .checked_mul(MOST_STRIPPED)
            .and_then(|found| found.checked_add(base_ticks.get()))
            .ok_or_else(|| per_stripped_refused("the longest scan passes the tick counter"))?;
        Ok(ScanRows {
            base_ticks,
            base_ms,
            per_stripped_ticks,
        })
    }
}

/// The `study` and `scan` blocks of the rules table, typed at load
/// (`study.md` section 3.9's rules door).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StudyRows {
    /// The ramp's steps; the first, at 0 ticks, always holds (the load
    /// refuses a ramp that starts later), and `later_steps` of the rest.
    ramp: [RampStep; MAX_RAMP_STEPS],
    later_steps: usize,
    witness_pace: u64,
    witness_after_ticks: u64,
    challenge_proof: u64,
    countersign_proof: u64,
    clean_book_proof: u64,
    judgement: [u64; 4],
    kin: [u64; KIN_STEPS.len()],
    clear_line_voxels: i16,
    scan: ScanRows,
}

/// `ms` as whole ticks, or the refusal naming `field`.
pub(crate) fn whole_ticks(field: &str, ms: u32) -> Result<u64, RulesError> {
    let tick_ms = crate::math::quantity::MS_PER_TICK.unsigned_abs();
    if ms.checked_rem(tick_ms) != Some(0) {
        return Err(RulesError::OutOfRange {
            field: field.to_owned(),
            value: format!(
                "{ms}; a time must be a whole number of ticks, or when it passes would need \
                 a rounding rule"
            ),
        });
    }
    ms.checked_div(tick_ms)
        .map(u64::from)
        .ok_or_else(|| RulesError::OutOfRange {
            field: field.to_owned(),
            value: format!("{ms}; no tick length divides it"),
        })
}

/// `study.clear_line_voxels` as the voxels the sim reads, or the refusal: at
/// least 1, and no wider than the map's widest extent (`map.size_x`,
/// `size_y`, `size_z`), past which a width says nothing more.
fn clear_line_of(voxels: u32, map: Option<&gp::v1::rules_table::Map>) -> Result<i16, RulesError> {
    let widest = map
        .map(|map| map.size_x.max(map.size_y).max(map.size_z))
        .ok_or(RulesError::MissingBlock("map"))?;
    i16::try_from(voxels)
        .ok()
        .filter(|width| *width >= 1 && voxels <= widest)
        .ok_or_else(|| RulesError::OutOfRange {
            field: "study.clear_line_voxels".to_owned(),
            value: format!(
                "{voxels}; the clear line is at least a voxel wide, and no wider than the map's \
                 widest extent, {widest}"
            ),
        })
}

/// A line's thresholds, exactly `N`, the first at least 1 and rising.
fn thresholds<const N: usize>(field: &str, values: &[u32]) -> Result<[u64; N], RulesError> {
    let refused = |why: &str| RulesError::OutOfRange {
        field: field.to_owned(),
        value: format!("{values:?}; {why}"),
    };
    if values.len() != N {
        return Err(refused(&format!(
            "the line has {N} steps in this build, a threshold each"
        )));
    }
    let mut out = [0_u64; N];
    let mut before: u64 = 0;
    for (slot, value) in out.iter_mut().zip(values) {
        let value = u64::from(*value);
        if value <= before {
            return Err(refused(
                "each threshold is at least 1 and above the one before, or a step would be \
                 granted for nothing",
            ));
        }
        *slot = value;
        before = value;
    }
    Ok(out)
}

impl StudyRows {
    /// Read the `study` and `scan` blocks of `message`.
    ///
    /// # Errors
    ///
    /// [`RulesError::MissingBlock`] without either block, and
    /// [`RulesError::OutOfRange`] naming the row for a ramp that does not
    /// start at 0, does not rise, has a pace of 0 or more than
    /// [`MAX_RAMP_STEPS`] steps, or lists more times than paces or fewer; a
    /// time that is not a whole number of ticks; a scan of no time; a
    /// line's thresholds that are not its build's count of rising values;
    /// and a proof of zero, which would make its witness worth nothing.
    pub fn read(message: &gp::v1::RulesTable) -> Result<StudyRows, RulesError> {
        let study = message
            .study
            .as_ref()
            .ok_or(RulesError::MissingBlock("study"))?;
        let scan = ScanRows::read(message)?;
        let ramp_refused = |why: &str| RulesError::OutOfRange {
            field: "study.ramp_after_ms".to_owned(),
            value: format!("{:?} / {:?}; {why}", study.ramp_after_ms, study.ramp_pace),
        };
        if study.ramp_after_ms.len() != study.ramp_pace.len() {
            return Err(ramp_refused("each step needs a time and a pace"));
        }
        if study.ramp_after_ms.is_empty() || study.ramp_after_ms.len() > MAX_RAMP_STEPS {
            return Err(ramp_refused(&format!(
                "the ramp has 1 to {MAX_RAMP_STEPS} steps"
            )));
        }
        let mut ramp = [RampStep {
            after_ticks: 0,
            pace: 0,
        }; MAX_RAMP_STEPS];
        let mut before: Option<u64> = None;
        for ((slot, after), pace) in ramp
            .iter_mut()
            .zip(&study.ramp_after_ms)
            .zip(&study.ramp_pace)
        {
            let after_ticks = whole_ticks("study.ramp_after_ms", *after)?;
            match before {
                None if after_ticks != 0 => {
                    return Err(ramp_refused(
                        "the first step starts the run, at 0, or a new run would have no pace",
                    ));
                }
                Some(earlier) if after_ticks <= earlier => {
                    return Err(ramp_refused("the steps' times rise"));
                }
                _ => {}
            }
            if *pace == 0 {
                return Err(RulesError::OutOfRange {
                    field: "study.ramp_pace".to_owned(),
                    value: format!("{:?}; every pace is at least 1", study.ramp_pace),
                });
            }
            *slot = RampStep {
                after_ticks,
                pace: u64::from(*pace),
            };
            before = Some(after_ticks);
        }
        let positive = |field: &str, value: u32| -> Result<u64, RulesError> {
            if value == 0 {
                Err(RulesError::OutOfRange {
                    field: field.to_owned(),
                    value: "0; a witness worth nothing is no witness".to_owned(),
                })
            } else {
                Ok(u64::from(value))
            }
        };
        let clear_line_voxels = clear_line_of(study.clear_line_voxels, message.map.as_ref())?;
        Ok(StudyRows {
            ramp,
            later_steps: study.ramp_after_ms.len().checked_sub(1).ok_or_else(|| {
                RulesError::OutOfRange {
                    field: "study.ramp_after_ms".to_owned(),
                    value: "[]; the log's pace needs a first step".to_owned(),
                }
            })?,
            witness_pace: positive("study.witness_pace", study.witness_pace)?,
            witness_after_ticks: whole_ticks("study.witness_after_ms", study.witness_after_ms)?,
            challenge_proof: positive("study.challenge_proof", study.challenge_proof)?,
            countersign_proof: positive("study.countersign_proof", study.countersign_proof)?,
            clean_book_proof: positive("study.clean_book_proof", study.clean_book_proof)?,
            judgement: thresholds("study.judgement_thresholds", &study.judgement_thresholds)?,
            kin: thresholds("study.kin_thresholds", &study.kin_thresholds)?,
            clear_line_voxels,
            scan,
        })
    }

    /// The log's pace for a run of `run` ticks: the pace of the last step
    /// whose time the run has reached. The first step starts at 0, so every
    /// run has one.
    #[must_use]
    pub fn pace(&self, run: u64) -> u64 {
        let [first, later @ ..] = &self.ramp;
        later
            .iter()
            .take(self.later_steps)
            .take_while(|step| step.after_ticks <= run)
            .fold(first.pace, |_, step| step.pace)
    }

    /// `study.clear_line_voxels`: the clear-line alg's width, at least 1.
    #[must_use]
    pub const fn clear_line_voxels(&self) -> i16 {
        self.clear_line_voxels
    }

    /// `study.witness_pace`.
    #[must_use]
    pub const fn witness_pace(&self) -> u64 {
        self.witness_pace
    }

    /// `study.witness_after_ms`, in ticks.
    #[must_use]
    pub const fn witness_after_ticks(&self) -> u64 {
        self.witness_after_ticks
    }

    /// `study.challenge_proof`.
    #[must_use]
    pub const fn challenge_proof(&self) -> u64 {
        self.challenge_proof
    }

    /// `study.countersign_proof`.
    #[must_use]
    pub const fn countersign_proof(&self) -> u64 {
        self.countersign_proof
    }

    /// `study.clean_book_proof`.
    #[must_use]
    pub const fn clean_book_proof(&self) -> u64 {
        self.clean_book_proof
    }

    /// A line's thresholds, a step each in the line's order.
    #[must_use]
    pub fn thresholds(&self, line: Line) -> &[u64] {
        match line {
            Line::Judgement => &self.judgement,
            Line::Kin => &self.kin,
        }
    }

    /// `scan.base_ms`, in ticks.
    #[must_use]
    pub const fn scan_ticks(&self) -> NonZeroU32 {
        self.scan.base_ticks
    }

    /// How many ticks a scan that finds `stripped` stripped machines takes
    /// (M6's `tamp1`; section 3.8): `scan.base_ms`, plus
    /// `scan.per_stripped_ms` for each.
    #[must_use]
    pub const fn scan_length(&self, stripped: u32) -> u32 {
        // E7: rule: the load refuses a table whose longest scan, every machine a world holds stripped, passes a u32, so neither sum saturates
        self.scan
            .per_stripped_ticks
            .get()
            .saturating_mul(stripped)
            .saturating_add(self.scan.base_ticks.get())
    }

    /// `scan.base_ms`, as the interpreter prices a row.
    #[must_use]
    pub const fn scan_ms(&self) -> i32 {
        self.scan.base_ms
    }

    /// The log's proof over `ticks` online ticks of a Stake whose run is
    /// `run` now: each tick's pace at the run that tick reaches, summed
    /// (section 3.9: pass 1 counts the tick into the run before pass 2 reads
    /// the ramp), so the runs `run + 1` to `run + ticks`. `None` where the
    /// run or the sum passes a `u64`, never a capped figure.
    #[must_use]
    pub fn log_proof(&self, run: u64, ticks: u64) -> Option<u64> {
        if ticks == 0 {
            return Some(0);
        }
        let low = run.checked_add(1)?;
        let high = run.checked_add(ticks)?;
        let [first, later @ ..] = &self.ramp;
        let later = later.get(..self.later_steps)?;
        let mut total: u64 = 0;
        // Each step holds from its own time to the tick before the next
        // step's; the last holds for good.
        let mut steps = core::iter::once(first).chain(later).peekable();
        while let Some(step) = steps.next() {
            let ends = match steps.peek() {
                Some(next) => next.after_ticks.checked_sub(1),
                None => Some(u64::MAX),
            };
            let (Some(ends), from) = (ends, step.after_ticks.max(low)) else {
                // The next step starts at 0, so this one holds for no run.
                continue;
            };
            let to = ends.min(high);
            if from > to {
                continue;
            }
            let count = to.checked_sub(from)?.checked_add(1)?;
            total = total.checked_add(step.pace.checked_mul(count)?)?;
        }
        Some(total)
    }

    /// What one Push of `ticks` adds to a bench at a Stake whose run is
    /// `run` now, if the Stake is online every tick of it and nothing marks
    /// it: the log's ramp ([`StudyRows::log_proof`]) and the clean book at
    /// its settlement; and the same witnessed by the network every tick.
    /// Arithmetic over the rules table alone, which steps nothing and reads
    /// no world (AGENTS.md section 3 rule 2): a challenge passed and a
    /// countersign are a Push's to earn and are not counted. `None` past a
    /// `u64`.
    #[must_use]
    pub fn if_online(&self, run: u64, ticks: u64) -> Option<IfOnline> {
        if ticks == 0 {
            return Some(IfOnline {
                alone: 0,
                witnessed: 0,
            });
        }
        let alone = self
            .log_proof(run, ticks)?
            .checked_add(self.clean_book_proof)?;
        let witnessed = alone.checked_add(self.witness_pace.checked_mul(ticks)?)?;
        Some(IfOnline { alone, witnessed })
    }

    /// What one Push of `ticks` adds to a bench at a Stake in doubt, at most:
    /// as [`StudyRows::if_online`] were its commander's scan done at once. The
    /// scan restarts the run, and a Push that opens in doubt pays no clean
    /// book. `None` past a `u64`.
    #[must_use]
    pub fn if_scanned(&self, ticks: u64) -> Option<IfOnline> {
        let alone = self.log_proof(0, ticks)?;
        let witnessed = alone.checked_add(self.witness_pace.checked_mul(ticks)?)?;
        Some(IfOnline { alone, witnessed })
    }

    /// The Ledger's grant of a settlement on `line` to a seat that holds
    /// `step` of its steps with `entered` proof toward the next (section
    /// 3.3): each next step whose threshold the proof meets is granted in
    /// turn, its threshold paid out of the proof, until a threshold is not
    /// met or the line is complete, when the proof left is 0. The sim's
    /// settlement and the briefing's estimate both read it.
    #[must_use]
    pub fn grant(&self, line: Line, step: u8, entered: u64) -> Grant {
        let thresholds = self.thresholds(line);
        let mut grant = Grant { step, entered };
        while let (Some(threshold), Some(_)) = (
            thresholds.get(usize::from(grant.step)).copied(),
            line.steps().get(usize::from(grant.step)),
        ) {
            let (Some(rest), Some(next)) = (
                grant.entered.checked_sub(threshold),
                grant.step.checked_add(1),
            ) else {
                break;
            };
            grant.entered = rest;
            grant.step = next;
        }
        if usize::from(grant.step) >= line.steps().len() {
            grant.entered = 0;
        }
        grant
    }
}

/// What one Push online adds to a bench ([`StudyRows::if_online`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct IfOnline {
    /// Unwitnessed by the network.
    pub alone: u64,
    /// Witnessed every tick.
    pub witnessed: u64,
}

/// Where a line stands after a settlement's grant ([`StudyRows::grant`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Grant {
    /// The steps held.
    pub step: u8,
    /// The proof carried toward the next step; 0 on a complete line.
    pub entered: u64,
}

/// A Proving House and its line.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct HouseRow {
    /// The House's structure id, row and generation
    /// ([`crate::tables::StructureId::raw`]).
    pub structure: u32,
    /// Its line's [`Line::id`].
    pub line: u8,
}

/// A Stake's run, for a seat with a finished House, and the Push's marks on
/// its book, which any Stake in doubt keeps.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct StakeRow {
    /// The Stake's seat.
    pub seat: u8,
    /// The Stake's beacon id, row and generation.
    pub beacon: u32,
    /// Ticks online since the run last started: an outage and a doubt pause
    /// it, and only a scan that found something or ended a doubt restarts it.
    pub run: u64,
    /// [`StakeRow::ONLINE_THIS_PUSH`], [`StakeRow::COUNTERSIGNED`] and
    /// [`StakeRow::BOOK_MARKED`].
    pub flags: u8,
}

impl StakeRow {
    /// Online at least one tick of this Push.
    pub const ONLINE_THIS_PUSH: u8 = 1;
    /// Countersigned by its seat's commander this Push.
    pub const COUNTERSIGNED: u8 = 2;
    /// Its book was marked this Push: in doubt on at least one tick of it
    /// (M6's `tamp1`), whether or not the Stake was ever online.
    pub const BOOK_MARKED: u8 = 4;
    /// Every flag this build defines.
    pub const KNOWN: u8 = Self::ONLINE_THIS_PUSH | Self::COUNTERSIGNED | Self::BOOK_MARKED;

    /// Whether `flag` is set.
    #[must_use]
    pub const fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
}

/// What a seat is told of one of its Stakes' study (M5's `study4`; `study.md`
/// section 3.3): the facts the House's panel draws, read by
/// [`crate::world::World::stake_study`]. Read-only.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StakeStudy {
    /// The Stake's run in ticks as its seat was last told it: its time online,
    /// which an outage pauses and a scan that found something restarts. `None`
    /// where it had not been online since the run last started.
    pub run: Option<u64>,
    /// Whether it was online then, and witnessed.
    pub standing: StakeStanding,
    /// Its book this Push.
    pub book: StakeBook,
    /// Countersigned by its seat's commander this Push.
    pub countersigned: bool,
}

/// Whether a Stake is studying ([`StakeStudy::standing`]): a witnessed
/// Stake is online, so the three are one state, never two flags that could
/// disagree.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StakeStanding {
    /// Not online: the study pass's test fails (its seat holds no finished
    /// House, or it fell, is dark, is in doubt, or is below Vouched in force).
    Offline,
    /// Online, its network not witnessing it.
    Online,
    /// Online and witnessed by the network: another Stake its network joins
    /// to it is online with a run of at least the rules' `witness_after_ms`.
    Witnessed,
}

/// A Stake's run and standing as its seat was last told them
/// ([`crate::tables::BeaconTable::studied`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Studied {
    /// Its run in ticks, 0 where it had not been online since it last started.
    pub run: u64,
    /// Whether it was online, and witnessed.
    pub standing: StakeStanding,
}

impl Studied {
    /// A Stake nothing was ever told of.
    pub const NOTHING: Studied = Studied {
        run: 0,
        standing: StakeStanding::Offline,
    };
}

impl StakeStanding {
    /// Its id in the state hash and in a snapshot.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Self::Offline => 0,
            Self::Online => 1,
            Self::Witnessed => 2,
        }
    }

    /// The standing of `id`, or `None` for an id this build does not define.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<StakeStanding> {
        match id {
            0 => Some(Self::Offline),
            1 => Some(Self::Online),
            2 => Some(Self::Witnessed),
            _ => None,
        }
    }

    /// Whether the Stake is online, witnessed or not.
    #[must_use]
    pub const fn online(self) -> bool {
        !matches!(self, Self::Offline)
    }
}

/// A Stake's book this Push ([`StakeStudy::book`]), as the settlement reads
/// it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StakeBook {
    /// No clean book is due: not online a tick of this Push, or no bench
    /// at the Stake is on a line its seat has still to complete (the Ledger
    /// pays a clean book only to such a bench).
    NotYet,
    /// Online at least one tick of this Push, a bench at the Stake on an
    /// open line, and not marked: the Ledger's clean book is due at the
    /// settlement.
    Due,
    /// Marked this Push: the Stake was in doubt on at least one tick of it
    /// (M6's `tamp1`), so no clean book.
    Marked,
}

/// A bench: the proof at one Stake on one line.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct BenchRow {
    /// The Stake's seat.
    pub seat: u8,
    /// The Stake's beacon id.
    pub beacon: u32,
    /// The line's [`Line::id`].
    pub line: u8,
    /// Proof witnessed by the network or swept up by a countersign.
    pub kept: u64,
    /// The rest.
    pub loose: u64,
}

/// A seat's line.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct LineRow {
    /// The seat.
    pub seat: u8,
    /// The line's [`Line::id`].
    pub line: u8,
    /// How many of the line's steps the Ledger has granted.
    pub step: u8,
    /// Kept proof of benches that went, waiting for the settlement.
    pub banked: u64,
    /// Proof entered toward the next step.
    pub entered: u64,
}

impl LineRow {
    /// Whether the seat holds every step of the line, so the line enters
    /// nothing more.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        Line::from_id(self.line).is_none_or(|line| usize::from(self.step) >= line.steps().len())
    }
}

/// A challenge passed and credited this Push.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CreditRow {
    /// The machine's asset id: a structure's, or a core's beacon's.
    pub machine: u32,
    /// The stranger's asset id.
    pub stranger: u32,
}

/// A shell a machine fired on a contact that had not answered its
/// challenge, in flight: whether it passed the challenge is read where it
/// lands, by whether its blast held one of its seat's own (`study.md`
/// section 3.3).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct PendingRow {
    /// The tick it lands on.
    pub lands_at: u32,
    /// The machine's asset id, as the shell table names its firer.
    pub firer: u32,
    /// The tick it was fired on, as the shell table holds it: a gun fires
    /// once a tick at most, so with `firer` it names one shell, and two
    /// shells of one gun that land on one tick are two rows.
    pub fired_at: u32,
    /// The stranger's asset id.
    pub stranger: u32,
    /// The Stake the machine is homed to, by beacon id.
    pub beacon: u32,
}

/// Why a study row could not be written or a counter could not grow: an
/// unhashed diagnostic counted under its reason, never silent. Every room is
/// stated so a legal world cannot fill it, and every counter is a `u64`
/// that a validated match cannot fill (`study.md` section 3.9, "Types"), so
/// each count stays at zero; the tests hold it there.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum StudyDrop {
    /// A House's line found the House list full.
    HousesFull,
    /// A Stake's run found the Stake list full.
    StakesFull,
    /// A bench found the bench list full.
    BenchesFull,
    /// A seat's line found the line list full.
    LinesFull,
    /// A challenge passed found the challenge-credit table full.
    CreditsFull,
    /// A challenge or countersign due this tick found its list full.
    DueFull,
    /// A Stake's run would pass a `u64`.
    RunOverflow,
    /// A bench's kept proof would pass a `u64`.
    KeptOverflow,
    /// A bench's loose proof would pass a `u64`.
    LooseOverflow,
    /// A seat's banked proof would pass a `u64`.
    BankedOverflow,
    /// A seat's entered proof would pass a `u64`.
    EnteredOverflow,
    /// An event's amount would not fit its value's bits.
    ValueTooLarge,
    /// The Ledger granted a step the seat already held: a line whose step
    /// disagrees with the seat's licences, which no run writes and the
    /// restore refuses.
    AlreadyHeld,
    /// A shell was filed on a challenge twice: one gun, one fire tick. No
    /// gun fires twice a tick, so no run writes it; the first is kept.
    PendingTwice,
    /// A shell fired on a challenge found the list of shells in flight full,
    /// whose room is every shell the shell table holds.
    PendingFull,
}

impl StudyDrop {
    /// Every reason, in its slot's order.
    pub const ALL: [StudyDrop; 15] = [
        StudyDrop::HousesFull,
        StudyDrop::StakesFull,
        StudyDrop::BenchesFull,
        StudyDrop::LinesFull,
        StudyDrop::CreditsFull,
        StudyDrop::DueFull,
        StudyDrop::RunOverflow,
        StudyDrop::KeptOverflow,
        StudyDrop::LooseOverflow,
        StudyDrop::BankedOverflow,
        StudyDrop::EnteredOverflow,
        StudyDrop::ValueTooLarge,
        StudyDrop::AlreadyHeld,
        StudyDrop::PendingTwice,
        StudyDrop::PendingFull,
    ];

    /// Its counter's place, below [`STUDY_DROPS`] for every reason.
    const fn slot(self) -> usize {
        match self {
            StudyDrop::HousesFull => 0,
            StudyDrop::StakesFull => 1,
            StudyDrop::BenchesFull => 2,
            StudyDrop::LinesFull => 3,
            StudyDrop::CreditsFull => 4,
            StudyDrop::DueFull => 5,
            StudyDrop::RunOverflow => 6,
            StudyDrop::KeptOverflow => 7,
            StudyDrop::LooseOverflow => 8,
            StudyDrop::BankedOverflow => 9,
            StudyDrop::EnteredOverflow => 10,
            StudyDrop::ValueTooLarge => 11,
            StudyDrop::AlreadyHeld => 12,
            StudyDrop::PendingTwice => 13,
            StudyDrop::PendingFull => 14,
        }
    }
}

/// Why a restored study table was refused ([`StudyTable::restore`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StudyRowError {
    /// A list is not strictly ascending by its key.
    Order,
    /// A row names a line this build does not define.
    UnknownLine,
    /// A Stake's flags hold a bit this build does not define.
    UnknownFlag,
    /// A seat's line has granted more steps than the line has.
    PastTheLastStep,
    /// A finished line still holds banked or entered proof, which the
    /// settlement and a bench's loss never leave there.
    FinishedLineHoldsProof,
    /// The rows would not fit the room the world reserved for them.
    Room,
}

/// Each list's room, as the world states them ([`StudyTable::with_room`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StudyRooms {
    /// Houses: every structure row.
    pub houses: usize,
    /// Stakes and benches' Stakes: every beacon row.
    pub stakes: usize,
    /// Benches: every beacon row times every line.
    pub benches: usize,
    /// Seats' lines: every seat times every line.
    pub lines: usize,
    /// Credits: every machine the tables can hold alive at once times every
    /// unit ([`credit_room_of`]).
    pub credits: usize,
    /// Challenges and countersigns due in one tick: every shot a tick can
    /// file, and every beacon row.
    pub due: usize,
    /// Shells fired on a challenge, in flight: every shell the shell table
    /// can hold.
    pub pending: usize,
}

/// The challenge-credit table's room: every machine the world's tables can
/// hold alive at once (the live structures and the beacons, a core's gun
/// being its beacon's) times every unit, as `study.md` section 3.9 states
/// it and as the sighting table's room is stated
/// ([`crate::world::sighting_room_of`]).
///
/// The world's validated limits (300 units, 40 beacons and 120 structures at
/// most today) keep the product far below a `u32`'s room; the saturating
/// product is the room's statement past that, never a quiet cap on play, and
/// a restore holds the table to it ([`StudyTable::restore`]).
#[must_use]
pub const fn credit_room_of(unit_limit: u32, beacon_limit: u32, structures: u32) -> u32 {
    structures
        .saturating_add(beacon_limit)
        .saturating_mul(unit_limit)
}

/// A captured study table's rows, as a snapshot carries them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct StudyParts {
    /// The Houses' lines.
    pub houses: Vec<HouseRow>,
    /// The Stakes' runs.
    pub stakes: Vec<StakeRow>,
    /// The benches.
    pub benches: Vec<BenchRow>,
    /// The seats' lines.
    pub lines: Vec<LineRow>,
    /// The challenges credited this Push.
    pub credits: Vec<CreditRow>,
    /// The shells fired on a challenge, in flight.
    pub pending: Vec<PendingRow>,
}

/// The rooms the world states for its study table, from its limits.
#[must_use]
pub fn rooms_of(
    unit_limit: u32,
    beacon_limit: u32,
    seats: u32,
    structure_rows: u32,
    shell_room: u32,
) -> StudyRooms {
    let lines = Line::ALL.len();
    let beacons = crate::math::index::row(beacon_limit);
    StudyRooms {
        houses: crate::math::index::row(structure_rows),
        stakes: beacons,
        benches: beacons.saturating_mul(lines),
        lines: crate::math::index::row(seats).saturating_mul(lines),
        credits: crate::math::index::row(credit_room_of(
            unit_limit,
            beacon_limit,
            crate::world::STRUCTURE_TABLE_ROOM,
        )),
        due: crate::math::index::row(
            unit_limit
                .saturating_add(structure_rows)
                .saturating_add(beacon_limit),
        )
        .max(beacons),
        pending: crate::math::index::row(shell_room),
    }
}

/// Whether `rows` are strictly ascending by `key`.
fn strictly_ascending<T, K: Ord>(rows: &[T], key: impl Fn(&T) -> K) -> bool {
    rows.windows(2).all(|pair| match pair {
        [a, b] => key(a) < key(b),
        _ => true,
    })
}

/// The study table (this module's docs).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct StudyTable {
    houses: Reserved<HouseRow>,
    stakes: Reserved<StakeRow>,
    benches: Reserved<BenchRow>,
    lines: Reserved<LineRow>,
    credits: Reserved<CreditRow>,
    /// Shells fired on a challenge, in flight, ascending by landing tick,
    /// firer, then fire tick.
    pending: Reserved<PendingRow>,
    /// Challenges passed this tick, waiting for the pass: (Stake, machine,
    /// stranger). Emptied by the pass that reads it, so it is empty between
    /// ticks and is never state.
    challenges_due: Reserved<(u32, CreditRow)>,
    /// Countersigns this tick, waiting for the pass: the Stake's beacon id.
    /// Emptied as `challenges_due` is.
    countersigns_due: Reserved<u32>,
    rooms: Option<StudyRooms>,
    /// What the table could not write, by reason; never hashed or saved.
    drops: [u64; STUDY_DROPS],
}

impl StudyTable {
    /// The table's tag in the state hash, after the marks' 16.
    pub const HASH_TAG: u8 = 17;

    /// An empty table with `rooms`, so nothing it writes inside the tick
    /// allocates (`tests/allocations.rs`).
    #[must_use]
    pub fn with_room(rooms: StudyRooms) -> StudyTable {
        let mut table = StudyTable::default();
        table.reserve(rooms);
        table
    }

    /// Give every list its room again, as a restore does.
    pub fn reserve(&mut self, rooms: StudyRooms) {
        self.houses.reserve_total(rooms.houses);
        self.stakes.reserve_total(rooms.stakes);
        self.benches.reserve_total(rooms.benches);
        self.lines.reserve_total(rooms.lines);
        self.credits.reserve_total(rooms.credits);
        self.pending.reserve_total(rooms.pending);
        self.challenges_due.reserve_total(rooms.due);
        self.countersigns_due.reserve_total(rooms.due);
        self.rooms = Some(rooms);
    }

    /// Whether the table holds no state at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.houses.is_empty()
            && self.stakes.is_empty()
            && self.benches.is_empty()
            && self.lines.is_empty()
            && self.credits.is_empty()
            && self.pending.is_empty()
    }

    /// The shells fired on a challenge, in flight, ascending by landing
    /// tick, firer, then fire tick.
    #[must_use]
    pub fn pending(&self) -> &[PendingRow] {
        &self.pending
    }

    /// Hold a shell fired on a challenge until it lands. Refused, and
    /// counted, past the room, and a second filing of one shell is counted
    /// and the first kept.
    pub(crate) fn file_pending(&mut self, row: PendingRow) {
        let Err(at) = self
            .pending
            .binary_search_by_key(&(row.lands_at, row.firer, row.fired_at), |held| {
                (held.lands_at, held.firer, held.fired_at)
            })
        else {
            self.drop(StudyDrop::PendingTwice);
            return;
        };
        if self.pending.len() >= self.room(|rooms| rooms.pending) {
            self.drop(StudyDrop::PendingFull);
            return;
        }
        self.pending.insert(at, row);
    }

    /// Take the shell `firer` fired on `fired_at` that lands on `tick`, if
    /// it was fired on a challenge.
    pub(crate) fn take_pending(
        &mut self,
        tick: u32,
        firer: u32,
        fired_at: u32,
    ) -> Option<PendingRow> {
        let at = self
            .pending
            .binary_search_by_key(&(tick, firer, fired_at), |held| {
                (held.lands_at, held.firer, held.fired_at)
            })
            .ok()?;
        (at < self.pending.len()).then(|| self.pending.remove(at))
    }

    /// Forget every shell that should have landed before `tick`: one the
    /// shell table could not land (its weapon unknown) passed nothing.
    pub(crate) fn forget_landed_before(&mut self, tick: u32) {
        self.pending.retain(|row| row.lands_at >= tick);
    }

    /// The Houses, ascending by structure id.
    #[must_use]
    pub fn houses(&self) -> &[HouseRow] {
        &self.houses
    }

    /// The Stakes' runs, ascending by seat then beacon id.
    #[must_use]
    pub fn stakes(&self) -> &[StakeRow] {
        &self.stakes
    }

    /// The benches, ascending by seat, beacon id and line.
    #[must_use]
    pub fn benches(&self) -> &[BenchRow] {
        &self.benches
    }

    /// The seats' lines, ascending by seat then line.
    #[must_use]
    pub fn lines(&self) -> &[LineRow] {
        &self.lines
    }

    /// The challenges credited this Push, ascending by machine then
    /// stranger.
    #[must_use]
    pub fn credits(&self) -> &[CreditRow] {
        &self.credits
    }

    /// How many writes were dropped for `reason`.
    #[must_use]
    pub fn dropped(&self, reason: StudyDrop) -> u64 {
        let Some(count) = self.drops.get(reason.slot()) else {
            return 0;
        };
        *count
    }

    /// Count one drop. A `u64` of drops is never reached, so the add
    /// saturates by rule rather than failing a tick over a diagnostic.
    pub(crate) fn drop(&mut self, reason: StudyDrop) {
        if let Some(count) = self.drops.get_mut(reason.slot()) {
            *count = count.saturating_add(1);
        }
    }

    fn room(&self, pick: fn(&StudyRooms) -> usize) -> usize {
        self.rooms.as_ref().map_or(0, pick)
    }

    /// The line of the House `structure`, or `None` for a structure that
    /// is no House this table knows.
    #[must_use]
    pub fn house_line(&self, structure: u32) -> Option<Line> {
        let at = self
            .houses
            .binary_search_by_key(&structure, |row| row.structure)
            .ok()?;
        self.houses.get(at).and_then(|row| Line::from_id(row.line))
    }

    /// Set the House `structure` to study `line`, adding its row. Refused,
    /// and counted, past the room.
    pub(crate) fn set_house(&mut self, structure: u32, line: Line) -> bool {
        match self
            .houses
            .binary_search_by_key(&structure, |row| row.structure)
        {
            Ok(at) => {
                if let Some(row) = self.houses.get_mut(at) {
                    row.line = line.id();
                }
                true
            }
            Err(at) => {
                if self.houses.len() >= self.room(|rooms| rooms.houses) {
                    self.drop(StudyDrop::HousesFull);
                    return false;
                }
                self.houses.insert(
                    at,
                    HouseRow {
                        structure,
                        line: line.id(),
                    },
                );
                true
            }
        }
    }

    /// Forget every House `keep` refuses.
    pub(crate) fn retain_houses(&mut self, keep: impl FnMut(&HouseRow) -> bool) {
        self.houses.retain(keep);
    }

    /// The Stake row of `beacon`'s, by seat and beacon id.
    #[must_use]
    pub fn stake(&self, seat: u8, beacon: u32) -> Option<&StakeRow> {
        let at = self
            .stakes
            .binary_search_by_key(&(seat, beacon), |row| (row.seat, row.beacon))
            .ok()?;
        self.stakes.get(at)
    }

    /// The Stake row of `beacon`'s, added at a run of 0 if absent. `None`,
    /// counted, past the room.
    pub(crate) fn stake_mut(&mut self, seat: u8, beacon: u32) -> Option<&mut StakeRow> {
        let at = match self
            .stakes
            .binary_search_by_key(&(seat, beacon), |row| (row.seat, row.beacon))
        {
            Ok(at) => at,
            Err(at) => {
                if self.stakes.len() >= self.room(|rooms| rooms.stakes) {
                    self.drop(StudyDrop::StakesFull);
                    return None;
                }
                self.stakes.insert(
                    at,
                    StakeRow {
                        seat,
                        beacon,
                        run: 0,
                        flags: 0,
                    },
                );
                at
            }
        };
        self.stakes.get_mut(at)
    }

    /// Restart the run of `beacon`'s, where it has one: a scan that found
    /// something or ended a doubt (M6's `tamp1`; section 3.8).
    pub(crate) fn restart_run(&mut self, seat: u8, beacon: u32) {
        if self.stake(seat, beacon).is_some()
            && let Some(stake) = self.stake_mut(seat, beacon)
        {
            stake.run = 0;
        }
    }

    /// Mark the Push's book at `beacon`, a Stake in doubt (M6's `tamp1`;
    /// section 3.9): the Ledger pays it no clean book.
    pub(crate) fn mark_book(&mut self, seat: u8, beacon: u32) {
        if let Some(stake) = self.stake_mut(seat, beacon) {
            stake.flags |= StakeRow::BOOK_MARKED;
        }
    }

    /// Void the loose proof of every bench at `beacon`, the Stake marked
    /// against (M6's `tamp1`; section 3.4).
    pub(crate) fn void_loose(&mut self, beacon: u32) {
        for bench in &mut self.benches {
            if bench.beacon == beacon {
                bench.loose = 0;
            }
        }
    }

    /// Every Stake row, to write into.
    pub(crate) fn stakes_mut(&mut self) -> &mut [StakeRow] {
        &mut self.stakes
    }

    /// Forget every Stake row `keep` refuses.
    pub(crate) fn retain_stakes(&mut self, keep: impl FnMut(&StakeRow) -> bool) {
        self.stakes.retain(keep);
    }

    /// The bench at `beacon` on `line`.
    #[must_use]
    pub fn bench(&self, seat: u8, beacon: u32, line: Line) -> Option<&BenchRow> {
        let at = self
            .benches
            .binary_search_by_key(&(seat, beacon, line.id()), |row| {
                (row.seat, row.beacon, row.line)
            })
            .ok()?;
        self.benches.get(at)
    }

    /// Whether any bench stands at `beacon`.
    #[must_use]
    pub fn has_bench_at(&self, seat: u8, beacon: u32) -> bool {
        let at = self
            .benches
            .partition_point(|row| (row.seat, row.beacon) < (seat, beacon));
        self.benches
            .get(at)
            .is_some_and(|row| row.seat == seat && row.beacon == beacon)
    }

    /// Add an empty bench at `beacon` on `line`, unless one stands. Refused,
    /// and counted, past the room.
    pub(crate) fn open_bench(&mut self, seat: u8, beacon: u32, line: Line) -> bool {
        match self
            .benches
            .binary_search_by_key(&(seat, beacon, line.id()), |row| {
                (row.seat, row.beacon, row.line)
            }) {
            Ok(_) => true,
            Err(at) => {
                if self.benches.len() >= self.room(|rooms| rooms.benches) {
                    self.drop(StudyDrop::BenchesFull);
                    return false;
                }
                self.benches.insert(
                    at,
                    BenchRow {
                        seat,
                        beacon,
                        line: line.id(),
                        kept: 0,
                        loose: 0,
                    },
                );
                true
            }
        }
    }

    /// Every bench, to write into.
    pub(crate) fn benches_mut(&mut self) -> &mut [BenchRow] {
        &mut self.benches
    }

    /// Remove the bench at `index`, answering it.
    pub(crate) fn close_bench(&mut self, index: usize) -> Option<BenchRow> {
        (index < self.benches.len()).then(|| self.benches.remove(index))
    }

    /// The seat's row for `line`.
    #[must_use]
    pub fn line(&self, seat: u8, line: Line) -> Option<&LineRow> {
        let at = self
            .lines
            .binary_search_by_key(&(seat, line.id()), |row| (row.seat, row.line))
            .ok()?;
        self.lines.get(at)
    }

    /// The seat's row for `line`, added at step 0 if absent. `None`,
    /// counted, past the room.
    pub(crate) fn line_mut(&mut self, seat: u8, line: Line) -> Option<&mut LineRow> {
        let at = match self
            .lines
            .binary_search_by_key(&(seat, line.id()), |row| (row.seat, row.line))
        {
            Ok(at) => at,
            Err(at) => {
                if self.lines.len() >= self.room(|rooms| rooms.lines) {
                    self.drop(StudyDrop::LinesFull);
                    return None;
                }
                self.lines.insert(
                    at,
                    LineRow {
                        seat,
                        line: line.id(),
                        step: 0,
                        banked: 0,
                        entered: 0,
                    },
                );
                at
            }
        };
        self.lines.get_mut(at)
    }

    /// Credit the pair `credit`, answering whether it is new this Push.
    /// Refused, and counted, past the room.
    pub(crate) fn credit(&mut self, credit: CreditRow) -> bool {
        match self.credits.binary_search(&credit) {
            Ok(_) => false,
            Err(at) => {
                if self.credits.len() >= self.room(|rooms| rooms.credits) {
                    self.drop(StudyDrop::CreditsFull);
                    return false;
                }
                self.credits.insert(at, credit);
                true
            }
        }
    }

    /// Empty the challenge-credit table, as each settlement does.
    pub(crate) fn clear_credits(&mut self) {
        self.credits.clear();
    }

    /// File a challenge passed at the Stake `beacon` for this tick's pass.
    pub(crate) fn file_challenge(&mut self, beacon: u32, credit: CreditRow) {
        if self.challenges_due.len() >= self.room(|rooms| rooms.due) {
            self.drop(StudyDrop::DueFull);
            return;
        }
        self.challenges_due.push((beacon, credit));
    }

    /// File a countersign at the Stake `beacon` for this tick's pass.
    pub(crate) fn file_countersign(&mut self, beacon: u32) {
        if self.countersigns_due.len() >= self.room(|rooms| rooms.due) {
            self.drop(StudyDrop::DueFull);
            return;
        }
        self.countersigns_due.push(beacon);
    }

    /// Take this tick's challenges and countersigns, sorted, leaving the
    /// lists empty with their room. The caller hands them back
    /// ([`StudyTable::give_back_due`]).
    pub(crate) fn take_due(&mut self) -> (Reserved<(u32, CreditRow)>, Reserved<u32>) {
        let mut challenges = core::mem::take(&mut self.challenges_due);
        let mut countersigns = core::mem::take(&mut self.countersigns_due);
        challenges.sort_unstable();
        countersigns.sort_unstable();
        countersigns.dedup();
        (challenges, countersigns)
    }

    /// Hand back the lists [`StudyTable::take_due`] took, emptied.
    pub(crate) fn give_back_due(
        &mut self,
        mut challenges: Reserved<(u32, CreditRow)>,
        mut countersigns: Reserved<u32>,
    ) {
        challenges.clear();
        countersigns.clear();
        self.challenges_due = challenges;
        self.countersigns_due = countersigns;
    }

    /// Void every row of `seat`'s, as its elimination voids its licences.
    pub(crate) fn void_seat(&mut self, seat: u8) {
        self.stakes.retain(|row| row.seat != seat);
        self.benches.retain(|row| row.seat != seat);
        self.lines.retain(|row| row.seat != seat);
    }

    /// Put back a captured table's rows, checked.
    ///
    /// # Errors
    ///
    /// [`StudyRowError`] naming what a row breaks.
    pub fn restore(&mut self, parts: &StudyParts) -> Result<(), StudyRowError> {
        let StudyParts {
            houses,
            stakes,
            benches,
            lines,
            credits,
            pending,
        } = parts;
        let rooms = self.rooms.ok_or(StudyRowError::Room)?;
        if !strictly_ascending(houses, |row| row.structure)
            || !strictly_ascending(stakes, |row| (row.seat, row.beacon))
            || !strictly_ascending(benches, |row| (row.seat, row.beacon, row.line))
            || !strictly_ascending(lines, |row| (row.seat, row.line))
            || !strictly_ascending(credits, |row| *row)
            || !strictly_ascending(pending, |row| (row.lands_at, row.firer, row.fired_at))
        {
            return Err(StudyRowError::Order);
        }
        if houses.iter().any(|row| Line::from_id(row.line).is_none())
            || benches.iter().any(|row| Line::from_id(row.line).is_none())
            || lines.iter().any(|row| Line::from_id(row.line).is_none())
        {
            return Err(StudyRowError::UnknownLine);
        }
        if stakes.iter().any(|row| row.flags & !StakeRow::KNOWN != 0) {
            return Err(StudyRowError::UnknownFlag);
        }
        if lines.iter().any(|row| {
            Line::from_id(row.line).is_some_and(|line| usize::from(row.step) > line.steps().len())
        }) {
            return Err(StudyRowError::PastTheLastStep);
        }
        if lines
            .iter()
            .any(|row| row.is_complete() && (row.banked != 0 || row.entered != 0))
        {
            return Err(StudyRowError::FinishedLineHoldsProof);
        }
        if houses.len() > rooms.houses
            || stakes.len() > rooms.stakes
            || benches.len() > rooms.benches
            || lines.len() > rooms.lines
            || credits.len() > rooms.credits
            || pending.len() > rooms.pending
        {
            return Err(StudyRowError::Room);
        }
        self.houses.clear();
        self.houses.extend_from_slice(houses);
        self.stakes.clear();
        self.stakes.extend_from_slice(stakes);
        self.benches.clear();
        self.benches.extend_from_slice(benches);
        self.lines.clear();
        self.lines.extend_from_slice(lines);
        self.credits.clear();
        self.credits.extend_from_slice(credits);
        self.pending.clear();
        self.pending.extend_from_slice(pending);
        self.challenges_due.clear();
        self.countersigns_due.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn committed() -> gp::v1::RulesTable {
        let path = crate::default_rules_path()
            .unwrap_or_else(|| std::path::PathBuf::from("../../rules/rules.v1.json"));
        crate::rules::RulesTable::load(&path)
            .unwrap_or_else(|error| panic!("the committed table: {error}"))
            .message()
            .clone()
    }

    #[test]
    fn the_committed_rows_load_as_study_md_states_them() {
        let rows = StudyRows::read(&committed()).unwrap_or_else(|error| panic!("{error:?}"));
        assert_eq!(rows.pace(0), 1);
        assert_eq!(rows.pace(1_199), 1);
        assert_eq!(rows.pace(1_200), 2);
        assert_eq!(rows.pace(3_600), 3);
        assert_eq!(rows.pace(9_600), 4);
        assert_eq!(rows.pace(u64::MAX), 4);
        assert_eq!(rows.witness_after_ticks(), 600);
        assert_eq!(
            rows.thresholds(Line::Judgement),
            &[4_800, 7_200, 14_400, 21_600]
        );
        assert_eq!(rows.thresholds(Line::Kin), &[7_200, 14_400]);
        assert_eq!(rows.scan_ticks().get(), 60);
    }

    #[test]
    fn the_rules_door_refuses_a_ramp_that_does_not_start_at_nought_or_rise() {
        let mut message = committed();
        let study = message.study.get_or_insert_with(Default::default);
        study.ramp_after_ms = vec![50, 100];
        study.ramp_pace = vec![1, 2];
        assert!(StudyRows::read(&message).is_err());
        let study = message.study.get_or_insert_with(Default::default);
        study.ramp_after_ms = vec![0, 0];
        assert!(StudyRows::read(&message).is_err());
        let study = message.study.get_or_insert_with(Default::default);
        study.ramp_after_ms = vec![0, 75];
        assert!(StudyRows::read(&message).is_err(), "75 ms is no whole tick");
        let study = message.study.get_or_insert_with(Default::default);
        study.ramp_after_ms = vec![0, 100];
        study.ramp_pace = vec![1, 0];
        assert!(StudyRows::read(&message).is_err(), "a pace of nought");
        let study = message.study.get_or_insert_with(Default::default);
        study.ramp_pace = vec![1];
        assert!(StudyRows::read(&message).is_err(), "a time without a pace");
    }

    #[test]
    fn the_rules_door_refuses_thresholds_that_do_not_rise_or_miscount() {
        let mut message = committed();
        let study = message.study.get_or_insert_with(Default::default);
        study.judgement_thresholds = vec![10, 10, 20, 30];
        assert!(StudyRows::read(&message).is_err());
        let study = message.study.get_or_insert_with(Default::default);
        study.judgement_thresholds = vec![10, 20, 30];
        assert!(StudyRows::read(&message).is_err());
        let study = message.study.get_or_insert_with(Default::default);
        study.judgement_thresholds = vec![10, 20, 30, 40];
        // The kin line's two steps, one threshold each (M7): the one-step
        // table of every revision before 22 is refused, as is a third.
        for kin in [
            vec![],
            vec![7_200],
            vec![0, 7_200],
            vec![7_200, 7_200],
            vec![7_200, 14_400, 21_600],
        ] {
            let study = message.study.get_or_insert_with(Default::default);
            study.kin_thresholds.clone_from(&kin);
            assert!(StudyRows::read(&message).is_err(), "{kin:?}");
        }
        let study = message.study.get_or_insert_with(Default::default);
        study.kin_thresholds = vec![7_200, 14_400];
        assert!(StudyRows::read(&message).is_ok());
    }

    #[test]
    fn the_rules_door_refuses_a_scan_of_no_time() {
        let mut message = committed();
        let mut read = |base_ms: u32, per_stripped_ms: u32| {
            message.scan = Some(gp::v1::rules_table::Scan {
                base_ms,
                per_stripped_ms,
            });
            StudyRows::read(&message)
        };
        for (base_ms, per_stripped_ms) in [(0, 2_000), (30, 2_000), (3_000, 0), (3_000, 30)] {
            assert!(read(base_ms, per_stripped_ms).is_err());
        }
        assert!(read(3_000, 2_000).is_ok());
        message.scan = None;
        assert!(StudyRows::read(&message).is_err());
    }

    /// A scan's length is its base and its time for each machine, and no table
    /// the door lets in can make one that a tick count does not hold: the
    /// longest that loads is said exactly, and a tick a machine more is refused.
    #[test]
    fn the_longest_scan_the_rules_allow_is_exact() {
        let rows = StudyRows::read(&committed()).unwrap_or_else(|error| panic!("{error:?}"));
        assert_eq!(rows.scan_length(0), 60);
        assert_eq!(rows.scan_length(1), 100);
        assert_eq!(rows.scan_length(3), 180);
        let widest = (u32::MAX - 60)
            .checked_div(super::MOST_STRIPPED)
            .unwrap_or_else(|| panic!("a world holds a machine"));
        let mut message = committed();
        let mut read = |ticks: u32| {
            message.scan = Some(gp::v1::rules_table::Scan {
                base_ms: 3_000,
                per_stripped_ms: ticks * 50,
            });
            StudyRows::read(&message)
        };
        let rows = read(widest).unwrap_or_else(|error| panic!("{error:?}"));
        assert_eq!(
            u64::from(rows.scan_length(super::MOST_STRIPPED)),
            u64::from(widest) * u64::from(super::MOST_STRIPPED) + 60
        );
        assert!(read(widest + 1).is_err());
    }

    #[test]
    fn each_line_names_its_steps_and_its_wire_value() {
        for line in Line::ALL {
            assert_eq!(Line::from_id(line.id()), Some(line));
            assert_eq!(Line::of_wire(i32::from(line.id())), Some(line));
        }
        assert_eq!(Line::of_wire(0), None);
        assert_eq!(Line::from_id(0), None);
        assert_eq!(Line::Judgement.steps().len(), 4);
        assert_eq!(Line::Kin.steps(), &[Licence::KinTag, Licence::KinNetwork]);
        for line in Line::ALL {
            for step in line.steps() {
                assert!(
                    crate::licence::AWARDED.contains(step),
                    "the licence table's room counts {step:?}"
                );
            }
        }
    }

    /// Two shells of one gun that land on one tick are two rows, each taken
    /// by its own fire tick; the same shell filed twice is counted, and the
    /// first kept (the review of PR #370).
    #[test]
    fn a_shell_in_flight_is_named_by_its_gun_and_fire_tick() {
        let mut table = StudyTable::with_room(rooms());
        let shell = |fired_at: u32, stranger: u32| PendingRow {
            lands_at: 40,
            firer: 7,
            fired_at,
            stranger,
            beacon: 3,
        };
        table.file_pending(shell(10, 100));
        table.file_pending(shell(12, 200));
        assert_eq!(table.pending().len(), 2);
        table.file_pending(shell(10, 300));
        assert_eq!(table.pending().len(), 2);
        assert_eq!(table.dropped(StudyDrop::PendingTwice), 1);
        assert_eq!(
            table.take_pending(40, 7, 12).map(|row| row.stranger),
            Some(200)
        );
        assert_eq!(
            table.take_pending(40, 7, 10).map(|row| row.stranger),
            Some(100)
        );
        assert!(table.take_pending(40, 7, 10).is_none());
        table.file_pending(shell(20, 1));
        table.file_pending(shell(21, 2));
        table.file_pending(shell(22, 3));
        assert_eq!(table.pending().len(), 2, "the room is the shell table's");
        assert_eq!(table.dropped(StudyDrop::PendingFull), 1);
    }

    /// `study.md` section 3.9's bound: a match plays at most `u32::MAX`
    /// Pushes of at most `i32::MAX` milliseconds, so a run counted in ticks,
    /// one a tick, stays inside a `u64`; and at the committed rows a Push of
    /// that length at the largest pace, witnessed, adds less than `u64::MAX`.
    /// Proof gathered past that, over many Pushes or at larger rows, is held
    /// by the checked sums, which count an overflow and write nothing.
    #[test]
    fn a_run_and_a_pushs_proof_at_the_committed_rows_fit_a_u64() {
        let tick_ms = crate::math::quantity::MS_PER_TICK.unsigned_abs();
        let longest = u64::from(
            i32::MAX
                .unsigned_abs()
                .checked_div(tick_ms)
                .unwrap_or_else(|| panic!("a tick")),
        );
        let run = u64::from(u32::MAX).checked_mul(longest);
        assert!(run.is_some(), "every run fits");
        let rows = StudyRows::read(&committed()).unwrap_or_else(|error| panic!("{error:?}"));
        let per_tick = rows.pace(u64::MAX) + rows.witness_pace();
        assert!(
            longest.checked_mul(per_tick).is_some(),
            "a Push's pace fits"
        );
    }

    #[test]
    fn every_drop_has_its_own_slot() {
        for (index, reason) in StudyDrop::ALL.into_iter().enumerate() {
            assert_eq!(reason.slot(), index);
        }
    }

    fn rooms() -> StudyRooms {
        StudyRooms {
            houses: 2,
            stakes: 2,
            benches: 2,
            lines: 2,
            credits: 2,
            due: 2,
            pending: 2,
        }
    }

    #[test]
    fn a_credit_is_new_once_a_push_and_refused_past_its_room() {
        let mut table = StudyTable::with_room(rooms());
        let pair = CreditRow {
            machine: 7,
            stranger: 9,
        };
        assert!(table.credit(pair));
        assert!(!table.credit(pair));
        assert!(table.credit(CreditRow {
            machine: 7,
            stranger: 10
        }));
        assert!(!table.credit(CreditRow {
            machine: 8,
            stranger: 1
        }));
        assert_eq!(table.dropped(StudyDrop::CreditsFull), 1);
        table.clear_credits();
        assert!(table.credit(pair));
    }

    #[test]
    fn a_restore_refuses_rows_out_of_order_or_past_the_last_step() {
        let mut table = StudyTable::with_room(rooms());
        let house = |structure| HouseRow { structure, line: 1 };
        assert_eq!(
            table.restore(&StudyParts {
                houses: vec![house(2), house(1)],
                stakes: vec![],
                benches: vec![],
                lines: vec![],
                credits: vec![],
                pending: vec![]
            }),
            Err(StudyRowError::Order)
        );
        assert_eq!(
            table.restore(&StudyParts {
                houses: vec![HouseRow {
                    structure: 1,
                    line: 3
                }],
                stakes: vec![],
                benches: vec![],
                lines: vec![],
                credits: vec![],
                pending: vec![]
            }),
            Err(StudyRowError::UnknownLine)
        );
        let line = LineRow {
            seat: 0,
            line: Line::Kin.id(),
            step: 3,
            banked: 0,
            entered: 0,
        };
        assert_eq!(
            table.restore(&StudyParts {
                houses: vec![],
                stakes: vec![],
                benches: vec![],
                lines: vec![line],
                credits: vec![],
                pending: vec![]
            }),
            Err(StudyRowError::PastTheLastStep)
        );
        let stake = StakeRow {
            seat: 0,
            beacon: 1,
            run: 0,
            flags: 8,
        };
        assert_eq!(
            table.restore(&StudyParts {
                houses: vec![],
                stakes: vec![stake],
                benches: vec![],
                lines: vec![],
                credits: vec![],
                pending: vec![]
            }),
            Err(StudyRowError::UnknownFlag)
        );
        assert_eq!(
            table.restore(&StudyParts {
                houses: vec![house(1), house(2), house(3)],
                stakes: vec![],
                benches: vec![],
                lines: vec![],
                credits: vec![],
                pending: vec![]
            }),
            Err(StudyRowError::Room)
        );
        assert_eq!(
            table.restore(&StudyParts {
                houses: vec![house(1)],
                stakes: vec![],
                benches: vec![],
                lines: vec![],
                credits: vec![],
                pending: vec![]
            }),
            Ok(())
        );
        assert_eq!(table.house_line(1), Some(Line::Judgement));
    }

    /// The log's proof over a Push is the sum of each tick's pace at the run
    /// that tick reaches, as the sim's two passes add it, across every
    /// step's edge (M5's `study2`).
    #[test]
    fn the_log_proof_sums_the_pace_of_each_run_the_push_reaches() {
        let rows = StudyRows::read(&committed()).unwrap_or_else(|error| panic!("{error:?}"));
        let by_tick =
            |run: u64, ticks: u64| -> u64 { (1..=ticks).map(|tick| rows.pace(run + tick)).sum() };
        for run in [0, 1, 598, 1_198, 1_199, 1_200, 3_599, 9_599, 9_600, 50_000] {
            for ticks in [0, 1, 2, 600, 1_201, 6_000] {
                assert_eq!(
                    rows.log_proof(run, ticks),
                    Some(by_tick(run, ticks)),
                    "run {run}, ticks {ticks}"
                );
            }
        }
        // A five-minute Push from a fresh run: 1,199 ticks at pace 1, 2,400
        // at 2 and 2,401 at 3.
        assert_eq!(rows.log_proof(0, 6_000), Some(13_202));
        assert_eq!(rows.log_proof(u64::MAX, 1), None, "a run past a u64");
        assert_eq!(rows.log_proof(u64::MAX, 0), Some(0));
        assert_eq!(rows.log_proof(0, u64::MAX), None, "a sum past a u64");
    }

    /// A Push online adds the log and the clean book, and witnessed the
    /// network's pace on every tick; an empty Push adds nothing.
    #[test]
    fn a_push_online_adds_the_log_and_the_clean_book() {
        let rows = StudyRows::read(&committed()).unwrap_or_else(|error| panic!("{error:?}"));
        let push = rows
            .if_online(0, 6_000)
            .unwrap_or_else(|| panic!("a five-minute Push is in range"));
        assert_eq!(push.alone, 13_202 + rows.clean_book_proof());
        assert_eq!(push.witnessed, push.alone + 6_000 * rows.witness_pace());
        assert_eq!(
            rows.if_online(0, 0),
            Some(IfOnline {
                alone: 0,
                witnessed: 0
            })
        );
    }

    /// The grant pays each met threshold in turn and carries the surplus,
    /// and a complete line carries nothing.
    #[test]
    fn the_grant_pays_each_met_threshold_and_carries_the_rest() {
        let rows = StudyRows::read(&committed()).unwrap_or_else(|error| panic!("{error:?}"));
        assert_eq!(
            rows.grant(Line::Judgement, 0, 21_600),
            Grant {
                step: 2,
                entered: 9_600
            }
        );
        assert_eq!(
            rows.grant(Line::Judgement, 0, 4_799),
            Grant {
                step: 0,
                entered: 4_799
            }
        );
        assert_eq!(
            rows.grant(Line::Judgement, 3, 30_000),
            Grant {
                step: 4,
                entered: 0
            }
        );
        assert_eq!(
            // The kin line's two steps: 7 200, then 14 400 (M7).
            rows.grant(Line::Kin, 0, 21_700),
            Grant {
                step: 2,
                entered: 0
            }
        );
    }
}
