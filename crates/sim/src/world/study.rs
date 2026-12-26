// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The world's side of research (M5; [`crate::study`];
//! `docs/design/study.md`, sections 3.2, 3.3 and 3.9): the study pass each
//! Push tick, the settlement's entry and the Ledger's grants, the hash block,
//! and voiding an eliminated seat's proof.

use super::World;
use crate::events::{Emission, EventKind};
use crate::holdfast::Grade;
use crate::knowledge::{AssetId, Position};
use crate::picture::Holder;
use crate::study::{
    BenchRow, CreditRow, Line, StakeBook, StakeRow, StakeStanding, StakeStudy, Studied, StudyDrop,
};
use crate::tables::{BeaconId, SeatId, StructureId, StructureKind};

/// The seats, by raw id, that hold a finished Proving House: the seats whose
/// Stakes keep a run (`study.md` section 3.9).
#[derive(Clone, Copy, Default)]
struct Housed([u64; 4]);

impl Housed {
    fn add(&mut self, seat: u8) {
        let word = usize::from(seat >> 6);
        if let Some(bits) = self.0.get_mut(word) {
            *bits |= 1_u64 << (seat & 63);
        }
    }

    fn has(self, seat: u8) -> bool {
        let word = usize::from(seat >> 6);
        self.0
            .get(word)
            .is_some_and(|bits| bits & (1_u64 << (seat & 63)) != 0)
    }
}

/// An amount written into an event's value above `shift` bits, or `None`
/// when it would not fit below the sign bit.
fn shifted(amount: u64, shift: u32) -> Option<i64> {
    let room = 63_u32.checked_sub(shift)?;
    if room < 64 && amount >> room != 0 {
        return None;
    }
    i64::try_from(amount).ok()?.checked_shl(shift)
}

impl World {
    /// Research's state ([`crate::study::StudyTable`]; M5).
    #[must_use]
    pub const fn study(&self) -> &crate::study::StudyTable {
        &self.study
    }

    /// What the seat is told of the Stake `beacon`'s study (M5's `study4`;
    /// `study.md` section 3.3), or `None` where the Stake holds no bench and no
    /// finished House of its seat's is homed there (a House finished since the
    /// last study pass opens its bench at the next): a Stake that studies
    /// nothing is told nothing here, though its run may be counted for its
    /// network. Its run and its standing are its last report's
    /// ([`crate::tables::BeaconTable::studied`]; [`World::report_studies`]), so
    /// a doubt its seat is not told of does not show in them. The Push's own
    /// facts are as the last tick left them, by the open-bench test the
    /// Ledger's clean book uses. It steps and writes nothing.
    #[must_use]
    pub fn stake_study(&self, beacon: BeaconId) -> Option<StakeStudy> {
        let row = self.beacons.row_of(beacon).ok()?.index();
        let seat = *self.beacons.seats().get(row)?;
        let homed_here = || {
            self.study.houses().iter().any(|house| {
                self.finished_house(house.structure)
                    .is_some_and(|(owner, home, _)| owner == seat && home == beacon)
            })
        };
        if !self.study.has_bench_at(seat, beacon.raw()) && !homed_here() {
            return None;
        }
        let stake = self.study.stake(seat, beacon.raw());
        let flag = |flag: u8| stake.is_some_and(|stake| stake.has(flag));
        let told = *self.beacons.studied().get(row)?;
        let book = if flag(StakeRow::BOOK_MARKED) {
            StakeBook::Marked
        } else if flag(StakeRow::ONLINE_THIS_PUSH) && self.has_open_bench(seat, beacon.raw()) {
            StakeBook::Due
        } else {
            StakeBook::NotYet
        };
        Some(StakeStudy {
            run: self.run_told(beacon),
            standing: told.standing,
            book,
            countersigned: flag(StakeRow::COUNTERSIGNED),
        })
    }

    /// The run of `beacon`'s its seat was last told, in ticks: `None` where the
    /// Stake had not been online since its run last started, whether it never
    /// was or a scan restarted it.
    #[must_use]
    pub fn run_told(&self, beacon: BeaconId) -> Option<u64> {
        let row = self.beacons.row_of(beacon).ok()?.index();
        let run = self.beacons.studied().get(row)?.run;
        (run > 0).then_some(run)
    }

    /// Keep the run and the standing of every Stake that reported this tick, as
    /// the tick leaves them: the runs the study pass counted, and the joins as
    /// the next tick's reads them, the cable pass having run since. So in the
    /// tick a cable is cut a Stake can be told "not witnessed" of a tick the
    /// pass credited.
    ///
    /// A Stake out of touch keeps what it last told, but for one whose seat's
    /// commander stands by it as the Push closes, `closed`: the commander tells
    /// its seat what it has read there.
    pub(super) fn report_studies(&mut self, closed: bool) {
        let now = self.tick.raw();
        let housed = self.housed();
        for row in 0..self.beacons.ids().len() {
            let told = self.beacons.reported_at().get(row) == Some(&now)
                || (closed && self.its_commander_stands_by(row));
            if !told || !self.beacons.stands(row) {
                continue;
            }
            let studied = self.studied_now(row, housed);
            if let Some(slot) = self.beacons.studied_mut().get_mut(row) {
                *slot = studied;
            }
        }
    }

    /// Whether the commander of the seat of the Stake in beacon row `row` stands
    /// by a Stake of its group.
    fn its_commander_stands_by(&self, row: usize) -> bool {
        self.beacons.seats().get(row).is_some_and(|seat| {
            Some(self.commander_picture(SeatId::new(*seat))) == self.holder_of_beacon_row(row)
        })
    }

    /// The run and the standing of the Stake in beacon row `row` now, by the
    /// study pass's own tests.
    fn studied_now(&self, row: usize, housed: Housed) -> Studied {
        let stake = self
            .beacons
            .seats()
            .get(row)
            .zip(self.beacons.ids().get(row))
            .and_then(|(seat, id)| self.study.stake(*seat, *id));
        let standing = if !self.stake_online(row, housed) {
            StakeStanding::Offline
        } else if self.witnessed(row, housed) {
            StakeStanding::Witnessed
        } else {
            StakeStanding::Online
        };
        Studied {
            // E7: rule: a Stake with no row has never been online
            run: stake.map_or(0, |stake| stake.run),
            standing,
        }
    }

    /// The Stakes' told runs and standings (M7's `sense1c-reads`): nothing while
    /// no Stake was told to have studied, and otherwise its tag and each beacon
    /// row's. The table's own count fixes its length.
    pub(super) fn encode_studied(&self, enc: &mut crate::encoding::Enc) {
        let studied = self.beacons.studied();
        if studied.iter().all(|told| *told == Studied::NOTHING) {
            return;
        }
        enc.u8(crate::tables::BeaconTable::STUDIED_HASH_TAG);
        for told in studied {
            enc.u64(told.run);
            enc.u8(told.standing.id());
        }
    }

    /// The seats that hold a finished House, as [`World::settle_benches`]
    /// finds them, without opening or closing a bench.
    fn housed(&self) -> Housed {
        let mut housed = Housed::default();
        for house in self.study.houses() {
            if let Some((seat, _, _)) = self.finished_house(house.structure) {
                housed.add(seat);
            }
        }
        housed
    }

    /// Put a **finished** Proving House studying `line` in the world
    /// directly, at full hit points ([`World::raise_structure`]). Its seat is
    /// told of the study as it stands, where its Stake is in touch.
    ///
    /// Fixture API: a playbook raises a House by a Build target that names
    /// its line.
    pub fn raise_house(
        &mut self,
        seat: SeatId,
        home: BeaconId,
        at: [crate::math::fixed::Fx; 3],
        line: Line,
    ) -> Option<StructureId> {
        let id = self.raise_structure(seat, home, StructureKind::ProvingHouse, at)?;
        if !self.study.set_house(id.raw(), line) {
            return None;
        }
        let housed = self.housed();
        if let Ok(row) = self.beacons.row_of(home)
            && self.holder_of_beacon_row(row.index()) == Some(Holder::Seat(seat))
        {
            let studied = self.studied_now(row.index(), housed);
            if let Some(slot) = self.beacons.studied_mut().get_mut(row.index()) {
                *slot = studied;
            }
        }
        Some(id)
    }

    /// Scan the Stake `beacon` directly, as a `scan` press row's commit does
    /// ([`World::commit_press`]): what it finds is mended at once, and one
    /// that finds nothing files the countersign the study pass applies.
    ///
    /// Fixture API.
    pub fn scan_directly(&mut self, beacon: BeaconId) {
        self.scan(beacon, &());
    }

    /// The study pass (`study.md` section 3.9), once each Push tick in the
    /// Match phase, after the tick's deaths have settled and before the
    /// segment may close: the Houses and their benches, the marks against
    /// Stakes ([`World::mark_stakes`]; M6), the runs, the pace,
    /// then the challenges passed and the countersigns this tick filed.
    /// The network and the grade in force are as the last tick's end worked
    /// them out, as every reader in the tick sees them.
    pub(super) fn study_pass(&mut self) {
        let tick = self.tick.raw();
        self.study.forget_landed_before(tick);
        self.forget_fallen_houses();
        let housed = self.settle_benches();
        self.mark_stakes();
        self.count_runs(housed);
        self.pace_benches(housed);
        self.credit_due(housed);
    }

    /// Forget every House whose structure is gone: freed, fallen, or a
    /// structure of another kind in its row.
    fn forget_fallen_houses(&mut self) {
        let structures = &self.structures;
        self.study.retain_houses(|house| {
            structures
                .row_of(StructureId::new(house.structure))
                .ok()
                .map(crate::ids::Row::index)
                .is_some_and(|row| {
                    structures.kinds().get(row).copied() == Some(StructureKind::ProvingHouse.id())
                        && structures
                            .hit_points()
                            .get(row)
                            .is_some_and(|hp| hp.is_alive())
                })
        });
    }

    /// The finished, standing House of a seat still in the match in
    /// structure row `row`, with its seat, its Stake and its line.
    fn finished_house(&self, structure: u32) -> Option<(u8, BeaconId, Line)> {
        let row = self
            .structures
            .row_of(StructureId::new(structure))
            .ok()?
            .index();
        if self.structures.building().get(row).copied() != Some(false) {
            return None;
        }
        let seat = *self.structures.seats().get(row)?;
        if !self.seat_is_in_match(seat) {
            return None;
        }
        let home = *self.structures.homes().get(row)?;
        Some((seat, home, self.study.house_line(structure)?))
    }

    /// Whether the Stake `beacon` of `owner`'s keeps a log that can say what
    /// its machines run (`study.md`, section 3.4): a finished House homed
    /// there, at a Stake that is lit, since a dark House records nothing. One
    /// dark when a machine was stripped finds it when it is lit again.
    pub(super) fn keeps_a_log(&self, owner: SeatId, beacon: BeaconId) -> bool {
        crate::power::beacon_is_live(self, beacon)
            && self.study.houses().iter().any(|house| {
                self.finished_house(house.structure)
                    .is_some_and(|(seat, home, _)| seat == owner.raw() && home == beacon)
            })
    }

    /// Whether the seat `seat` is still in the match.
    pub(super) fn seat_is_in_match(&self, seat: u8) -> bool {
        self.seats
            .seats()
            .iter()
            .position(|raw| *raw == seat)
            .is_some_and(|index| self.is_in_match(index))
    }

    /// Open a bench for every finished House's Stake and line, and close
    /// every bench no finished House holds any more: its kept proof is
    /// banked for the seat's line and its loose proof is lost
    /// (`bench_lost`). Answers the seats that hold a finished House.
    fn settle_benches(&mut self) -> Housed {
        let mut housed = Housed::default();
        let mut index: usize = 0;
        while let Some(house) = self.study.houses().get(index).copied() {
            index = index.saturating_add(1);
            if let Some((seat, home, line)) = self.finished_house(house.structure) {
                housed.add(seat);
                self.study.open_bench(seat, home.raw(), line);
            }
        }
        let mut at: usize = 0;
        while let Some(bench) = self.study.benches().get(at).copied() {
            let held = self.study.houses().iter().any(|house| {
                self.finished_house(house.structure)
                    .is_some_and(|(seat, home, line)| {
                        seat == bench.seat && home.raw() == bench.beacon && line.id() == bench.line
                    })
            });
            if held {
                at = at.saturating_add(1);
                continue;
            }
            if let Some(gone) = self.study.close_bench(at) {
                self.bench_lost(gone);
            }
        }
        housed
    }

    /// Bank a bench that went, toward its line while the line is open (a
    /// finished line enters nothing more, so its benches gain nothing), and
    /// tell it.
    fn bench_lost(&mut self, bench: BenchRow) {
        let Some(line) = Line::from_id(bench.line) else {
            return;
        };
        if self.line_is_open(bench.seat, line)
            && let Some(row) = self.study.line_mut(bench.seat, line)
        {
            match row.banked.checked_add(bench.kept) {
                Some(banked) => row.banked = banked,
                None => self.study.drop(StudyDrop::BankedOverflow),
            }
        }
        let Some(lost) = shifted(bench.loose, 8) else {
            self.study.drop(StudyDrop::ValueTooLarge);
            return;
        };
        let value = lost | i64::from(bench.line);
        self.emit_at_stake(EventKind::BenchLost, bench.seat, bench.beacon, value);
    }

    /// Emit `kind` for the Stake `beacon` of `seat`, with its place.
    pub(super) fn emit_at_stake(&mut self, kind: EventKind, seat: u8, beacon: u32, value: i64) {
        let beacon = BeaconId::new(beacon);
        let mut emission = Emission::of(kind).seat(SeatId::new(seat)).value(value);
        if let Ok(asset) = AssetId::of_beacon(beacon) {
            emission = emission.subject(asset);
        }
        if let Some(at) = self
            .beacons
            .row_of(beacon)
            .ok()
            .and_then(|row| self.beacons.positions().get(row.index()).copied())
        {
            emission = emission.at(Position::from_array(at));
        }
        self.emit(self.tick, emission);
    }

    /// Whether the Stake in beacon row `row` is online (`study.md` section
    /// 3.2): its seat holds a finished House; it stands, of a seat still in
    /// the match; it is not in doubt; it is lit; and Vouched or better is in
    /// force.
    fn stake_online(&self, row: usize, housed: Housed) -> bool {
        let Some(seat) = self.beacons.seats().get(row).copied() else {
            return false;
        };
        let Some(id) = self.beacons.ids().get(row).copied().map(BeaconId::new) else {
            return false;
        };
        housed.has(seat)
            && self.beacons.stands(row)
            && self.seat_is_in_match(seat)
            && self.beacons.in_doubt().get(row) == Some(&false)
            && crate::power::beacon_is_live(self, id)
            && self
                .grade_in_force(id)
                .is_some_and(|grade| grade >= Grade::Vouched)
    }

    /// Pass 1: each online Stake's run grows by a tick, and it is marked
    /// online this Push; a Stake that no longer stands, or whose seat has
    /// left the match, is forgotten.
    fn count_runs(&mut self, housed: Housed) {
        let rows = self.beacons.ids().len();
        for row in 0..rows {
            if !self.stake_online(row, housed) {
                continue;
            }
            let (Some(seat), Some(id)) = (
                self.beacons.seats().get(row).copied(),
                self.beacons.ids().get(row).copied(),
            ) else {
                continue;
            };
            let Some(stake) = self.study.stake_mut(seat, id) else {
                continue;
            };
            match stake.run.checked_add(1) {
                Some(run) => {
                    stake.run = run;
                    stake.flags |= StakeRow::ONLINE_THIS_PUSH;
                }
                None => self.study.drop(StudyDrop::RunOverflow),
            }
        }
        let beacons = &self.beacons;
        self.study.retain_stakes(|stake| {
            beacons
                .row_of(BeaconId::new(stake.beacon))
                .is_ok_and(|row| {
                    beacons.stands(row.index())
                        && beacons.seats().get(row.index()) == Some(&stake.seat)
                })
        });
    }

    /// Whether the online Stake in beacon row `row` is witnessed by the
    /// network (`study.md` section 3.3): joined, and another Stake its
    /// network joins to it is online with a run of at least
    /// `study.witness_after_ms`.
    fn witnessed(&self, row: usize, housed: Housed) -> bool {
        let Some(component) = self.network.component(row) else {
            return false;
        };
        let after = self.rules.study().witness_after_ticks();
        (0..self.beacons.ids().len()).any(|other| {
            other != row
                && self.network.component(other) == Some(component)
                && self.stake_online(other, housed)
                && match (
                    self.beacons.seats().get(other).copied(),
                    self.beacons.ids().get(other).copied(),
                ) {
                    (Some(seat), Some(id)) => self
                        .study
                        .stake(seat, id)
                        .is_some_and(|stake| stake.run >= after),
                    _ => false,
                }
        })
    }

    /// The online Stake in `beacon`'s row, with whether it is witnessed,
    /// or `None` for a Stake that is not online.
    fn online_stake(&self, beacon: u32, housed: Housed) -> Option<bool> {
        let row = self.beacons.row_of(BeaconId::new(beacon)).ok()?.index();
        self.stake_online(row, housed)
            .then(|| self.witnessed(row, housed))
    }

    /// Whether a bench of `seat`'s at `beacon` is on a line the seat has
    /// still to complete: the one test a challenge's credit, a countersign,
    /// the Ledger's clean book and the panel's book all read.
    fn has_open_bench(&self, seat: u8, beacon: u32) -> bool {
        self.study.benches().iter().any(|bench| {
            bench.seat == seat
                && bench.beacon == beacon
                && Line::from_id(bench.line).is_some_and(|line| self.line_is_open(seat, line))
        })
    }

    /// Whether `seat`'s `line` is still open: the seat does not yet hold its
    /// last step.
    fn line_is_open(&self, seat: u8, line: Line) -> bool {
        self.study
            .line(seat, line)
            .is_none_or(|row| !row.is_complete())
    }

    /// Add `amount` to every bench at `beacon` on an open line, kept or
    /// loose as `kept` says; answers how many benches took it.
    fn add_to_benches(&mut self, beacon: u32, amount: u64, kept: bool) -> u64 {
        let mut took: u64 = 0;
        let mut index: usize = 0;
        while let Some(bench) = self.study.benches().get(index).copied() {
            index = index.saturating_add(1);
            if bench.beacon != beacon
                || !Line::from_id(bench.line)
                    .is_some_and(|line| self.line_is_open(bench.seat, line))
            {
                continue;
            }
            let Some(slot) = self.study.benches_mut().get_mut(index.saturating_sub(1)) else {
                continue;
            };
            let (counter, overflow) = if kept {
                (&mut slot.kept, StudyDrop::KeptOverflow)
            } else {
                (&mut slot.loose, StudyDrop::LooseOverflow)
            };
            match counter.checked_add(amount) {
                Some(sum) => {
                    *counter = sum;
                    took = took.saturating_add(1);
                }
                None => self.study.drop(overflow),
            }
        }
        took
    }

    /// Pass 2: each online Stake's benches on open lines gain the log's pace
    /// for its run, and the network witness's while it is witnessed; kept
    /// when witnessed, loose otherwise.
    fn pace_benches(&mut self, housed: Housed) {
        let mut last: Option<u32> = None;
        let mut index: usize = 0;
        while let Some(bench) = self.study.benches().get(index).copied() {
            index = index.saturating_add(1);
            if last == Some(bench.beacon) {
                continue;
            }
            last = Some(bench.beacon);
            let Some(witnessed) = self.online_stake(bench.beacon, housed) else {
                continue;
            };
            // An online Stake has a run row unless its list was full, which
            // was counted as `StakesFull` where the run could not be kept.
            let Some(run) = self
                .study
                .stake(bench.seat, bench.beacon)
                .map(|stake| stake.run)
            else {
                continue;
            };
            let rows = self.rules.study();
            let pace = if witnessed {
                rows.pace(run).checked_add(rows.witness_pace())
            } else {
                Some(rows.pace(run))
            };
            match pace {
                Some(pace) => {
                    self.add_to_benches(bench.beacon, pace, witnessed);
                }
                None => self.study.drop(StudyDrop::KeptOverflow),
            }
        }
    }

    /// The tick's challenges passed and countersigns, in a total order: a
    /// challenge at an online Stake with a bench on an open line, whose
    /// pair is new this Push, adds `study.challenge_proof` to each such
    /// bench; a countersign at an online Stake not yet countersigned this
    /// Push sweeps each such bench's loose proof to kept and adds
    /// `study.countersign_proof` kept.
    fn credit_due(&mut self, housed: Housed) {
        let (challenges, countersigns) = self.study.take_due();
        let challenge_proof = self.rules.study().challenge_proof();
        for (beacon, credit) in challenges.iter().copied() {
            self.credit_challenge(beacon, credit, challenge_proof, housed);
        }
        let countersign_proof = self.rules.study().countersign_proof();
        for beacon in countersigns.iter().copied() {
            self.countersign(beacon, countersign_proof, housed);
        }
        self.study.give_back_due(challenges, countersigns);
    }

    /// One challenge passed ([`World::credit_due`]).
    fn credit_challenge(&mut self, beacon: u32, credit: CreditRow, proof: u64, housed: Housed) {
        let Some(witnessed) = self.online_stake(beacon, housed) else {
            return;
        };
        let Some(seat) = self
            .beacons
            .row_of(BeaconId::new(beacon))
            .ok()
            .and_then(|row| self.beacons.seats().get(row.index()).copied())
        else {
            return;
        };
        if !self.has_open_bench(seat, beacon) || !self.study.credit(credit) {
            return;
        }
        self.add_to_benches(beacon, proof, witnessed);
        let value = i64::from(credit.stranger) | (i64::from(witnessed) << 32);
        let mut emission = Emission::of(EventKind::ChallengePassed)
            .seat(SeatId::new(seat))
            .subject(AssetId::new(credit.machine))
            .value(value);
        if let Some(at) = self
            .beacons
            .row_of(BeaconId::new(beacon))
            .ok()
            .and_then(|row| self.beacons.positions().get(row.index()).copied())
        {
            emission = emission.at(Position::from_array(at));
        }
        self.emit(self.tick, emission);
    }

    /// One countersign ([`World::credit_due`]).
    fn countersign(&mut self, beacon: u32, proof: u64, housed: Housed) {
        if self.online_stake(beacon, housed).is_none() {
            return;
        }
        let Some(seat) = self
            .beacons
            .row_of(BeaconId::new(beacon))
            .ok()
            .and_then(|row| self.beacons.seats().get(row.index()).copied())
        else {
            return;
        };
        // A Stake with no bench on an open line has nothing to sign for, so
        // the scan leaves it as it was and the countersign stays free for a
        // House that finishes there later in the Push.
        if !self.has_open_bench(seat, beacon) {
            return;
        }
        let Some(stake) = self.study.stake_mut(seat, beacon) else {
            return;
        };
        if stake.has(StakeRow::COUNTERSIGNED) {
            return;
        }
        stake.flags |= StakeRow::COUNTERSIGNED;
        let mut swept: u64 = 0;
        let mut index: usize = 0;
        while let Some(bench) = self.study.benches().get(index).copied() {
            index = index.saturating_add(1);
            if bench.seat != seat
                || bench.beacon != beacon
                || !Line::from_id(bench.line).is_some_and(|line| self.line_is_open(seat, line))
            {
                continue;
            }
            let gained = bench.loose.checked_add(proof);
            let kept = gained.and_then(|gained| bench.kept.checked_add(gained));
            let (Some(gained), Some(kept)) = (gained, kept) else {
                self.study.drop(StudyDrop::KeptOverflow);
                continue;
            };
            if let Some(slot) = self.study.benches_mut().get_mut(index.saturating_sub(1)) {
                slot.kept = kept;
                slot.loose = 0;
            }
            swept = swept.saturating_add(gained);
        }
        let Some(value) = shifted(swept, 0) else {
            self.study.drop(StudyDrop::ValueTooLarge);
            return;
        };
        self.emit_at_stake(EventKind::StakeCountersigned, seat, beacon, value);
    }

    /// The settlement's study (`study.md` sections 3.3 and 3.9), after the
    /// income and before the Ledger's licence check: the clean book, the Push's flags
    /// and the challenge-credit table reset, then each seat's open lines
    /// enter their proof, in seat then line order, and the Ledger grants
    /// every step the entered proof meets.
    pub(super) fn settle_study(&mut self) {
        if self.study.is_empty() {
            return;
        }
        self.clean_books();
        for stake in self.study.stakes_mut() {
            stake.flags = 0;
        }
        self.study.clear_credits();
        let round = self.match_state.round();
        let mut index: usize = 0;
        while let Some(seat) = self.seats.seats().get(index).copied() {
            if self.is_in_match(index) {
                for line in Line::ALL {
                    self.enter_line(seat, line, round);
                }
            }
            index = index.saturating_add(1);
        }
    }

    /// The Ledger's clean book: each bench on an open line at a Stake
    /// online at least one tick of the Push and never in doubt gains
    /// `study.clean_book_proof` kept, told once a Stake that had one.
    fn clean_books(&mut self) {
        let proof = self.rules.study().clean_book_proof();
        let mut index: usize = 0;
        while let Some(stake) = self.study.stakes().get(index).copied() {
            index = index.saturating_add(1);
            if !stake.has(StakeRow::ONLINE_THIS_PUSH) || stake.has(StakeRow::BOOK_MARKED) {
                continue;
            }
            let mut took: u64 = 0;
            let mut at: usize = 0;
            while let Some(bench) = self.study.benches().get(at).copied() {
                at = at.saturating_add(1);
                if bench.seat != stake.seat
                    || bench.beacon != stake.beacon
                    || !Line::from_id(bench.line)
                        .is_some_and(|line| self.line_is_open(bench.seat, line))
                {
                    continue;
                }
                if let Some(slot) = self.study.benches_mut().get_mut(at.saturating_sub(1)) {
                    match slot.kept.checked_add(proof) {
                        Some(kept) => {
                            slot.kept = kept;
                            took = took.saturating_add(1);
                        }
                        None => self.study.drop(StudyDrop::KeptOverflow),
                    }
                }
            }
            if took > 0 {
                let Some(value) = shifted(proof, 0) else {
                    self.study.drop(StudyDrop::ValueTooLarge);
                    continue;
                };
                self.emit_at_stake(EventKind::BookClean, stake.seat, stake.beacon, value);
            }
        }
    }

    /// Enter `seat`'s proof on `line` and grant every step it meets.
    fn enter_line(&mut self, seat: u8, line: Line, round: u32) {
        // Every bench of the seat's on the line gives up its proof.
        let mut amount: u64 = self.study.line(seat, line).map_or(0, |row| row.banked);
        let mut overflowed = false;
        for bench in self.study.benches_mut() {
            if bench.seat != seat || bench.line != line.id() {
                continue;
            }
            match amount
                .checked_add(bench.kept)
                .and_then(|sum| sum.checked_add(bench.loose))
            {
                Some(sum) => amount = sum,
                None => overflowed = true,
            }
            bench.kept = 0;
            bench.loose = 0;
        }
        if overflowed {
            self.study.drop(StudyDrop::EnteredOverflow);
        }
        if amount == 0 {
            return;
        }
        let rows = *self.rules.study();
        let Some(row) = self.study.line_mut(seat, line) else {
            return;
        };
        row.banked = 0;
        if row.is_complete() {
            return;
        }
        let Some(entered) = row.entered.checked_add(amount) else {
            self.study.drop(StudyDrop::EnteredOverflow);
            return;
        };
        // Each step whose threshold the entered proof meets is granted in
        // turn, the threshold paid out of it (`StudyRows::grant`, which the
        // briefing's estimate reads too); the steps run out with the line,
        // so `step` stays at most the line's length.
        let first = row.step;
        let grant = rows.grant(line, row.step, entered);
        row.entered = grant.entered;
        row.step = grant.step;
        let last = row.step;
        // The loop above only walks forward through the line's steps, so the
        // range is inside them and the count fits a `u8`.
        let (Some(granted), Some(steps)) = (
            line.steps().get(usize::from(first)..usize::from(last)),
            last.checked_sub(first),
        ) else {
            return;
        };
        let tick = self.tick;
        for licence in granted.iter().copied() {
            if !self.licences.award(SeatId::new(seat), licence, round) {
                self.study.drop(StudyDrop::AlreadyHeld);
                continue;
            }
            if let Some(id) = crate::licence::id_of(licence) {
                self.emit(
                    tick,
                    Emission::of(EventKind::LicenceAwarded)
                        .seat(SeatId::new(seat))
                        .value(i64::from(id)),
                );
            }
        }
        let Some(entered) = shifted(amount, 16) else {
            self.study.drop(StudyDrop::ValueTooLarge);
            return;
        };
        let value = entered | (i64::from(steps) << 8) | i64::from(line.id());
        self.emit(
            tick,
            Emission::of(EventKind::ProofEntered)
                .seat(SeatId::new(seat))
                .value(value),
        );
    }

    /// Void every row of an eliminated seat's (spec section 8: "An
    /// eliminated seat's licences are voided"), as its licences are.
    pub(super) fn void_study(&mut self, seat: SeatId) {
        self.study.void_seat(seat.raw());
    }

    /// The study table, as a block after the marks that **writes nothing
    /// while the table holds nothing and no Build target names a line**
    /// (item 136's block rule) and otherwise writes its tag, then each
    /// counted list in its order: the Build targets' lines (row and line,
    /// for each row that holds one), the Houses, the Stakes, the benches,
    /// the seats' lines, the credits and the shells in flight.
    pub(super) fn encode_study(&self, enc: &mut crate::encoding::Enc) {
        let target_lines = self
            .targets
            .lines()
            .iter()
            .filter(|line| **line != 0)
            .count();
        if self.study.is_empty() && target_lines == 0 {
            return;
        }
        enc.u8(crate::study::StudyTable::HASH_TAG);
        enc.len(super::table_len(target_lines));
        for (row, line) in (0_u32..).zip(self.targets.lines()) {
            if *line != 0 {
                enc.u32(row);
                enc.u8(*line);
            }
        }
        enc.len(super::table_len(self.study.houses().len()));
        for house in self.study.houses() {
            enc.u32(house.structure);
            enc.u8(house.line);
        }
        enc.len(super::table_len(self.study.stakes().len()));
        for stake in self.study.stakes() {
            enc.u8(stake.seat);
            enc.u32(stake.beacon);
            enc.u64(stake.run);
            enc.u8(stake.flags);
        }
        enc.len(super::table_len(self.study.benches().len()));
        for bench in self.study.benches() {
            enc.u8(bench.seat);
            enc.u32(bench.beacon);
            enc.u8(bench.line);
            enc.u64(bench.kept);
            enc.u64(bench.loose);
        }
        enc.len(super::table_len(self.study.lines().len()));
        for line in self.study.lines() {
            enc.u8(line.seat);
            enc.u8(line.line);
            enc.u8(line.step);
            enc.u64(line.banked);
            enc.u64(line.entered);
        }
        enc.len(super::table_len(self.study.credits().len()));
        for credit in self.study.credits() {
            enc.u32(credit.machine);
            enc.u32(credit.stranger);
        }
        enc.len(super::table_len(self.study.pending().len()));
        for pending in self.study.pending() {
            enc.u32(pending.lands_at);
            enc.u32(pending.firer);
            enc.u32(pending.fired_at);
            enc.u32(pending.stranger);
            enc.u32(pending.beacon);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::shifted;

    #[test]
    fn an_amount_fits_its_bits_or_is_refused() {
        assert_eq!(shifted(5, 8), Some(5 << 8));
        assert_eq!(shifted((1 << 47) - 1, 16), Some(((1_i64 << 47) - 1) << 16));
        assert_eq!(shifted(1 << 47, 16), None);
        assert_eq!(shifted(u64::MAX, 0), None);
        assert_eq!(shifted(i64::MAX.unsigned_abs(), 0), Some(i64::MAX));
    }
}
