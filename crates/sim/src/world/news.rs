// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How news is seen, moved and told (M7's `sense1b3`;
//! `docs/design/sensing.md`, sections 6 and 7; [`crate::news`]).
//!
//! A sensor writes what it sees to its holder, as it writes a look
//! ([`World::holder_at_walk`]), and what a holder learns goes one way in,
//! [`World::learn`]: it keeps the row, makes the mark a hand makes against a
//! Stake whose own group learns of it, and tells the seat what no other line
//! says. The rest of the module is who sees each of the three kinds, and what
//! drops a row that no longer stands.

use super::World;
use crate::events::{Emission, EventKind, HandReport, NewsLine};
use crate::knowledge::{AssetId, Position};
use crate::math::fixed::Fx;
use crate::news::{
    Fallen, Gathered, HAND_MARKED, NO_ACTOR, News, NewsBlocks, NewsKind, NewsTables, NewsWrote,
};
use crate::picture::{Holder, Medium, NO_KEY};
use crate::rules::RulesTable;
use crate::sight::Target;
use crate::tables::{BeaconId, NO_CABLE, SeatId, StructureKind, UnitKind};
use crate::tamper::Mark;
use crate::voxels::VoxelStore;

/// How a piece of news came to a holder ([`World::learn`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum How {
    /// A sensor of the holder's saw it on this tick.
    Seen,
    /// It was brought: by the unit or the commander that stood at the Stake
    /// named, or, with none named, over a cable that joined or by a commander
    /// in the field.
    Brought(Option<BeaconId>),
    /// It was brought by the group that marked its own Stake for it, whose own
    /// line says it.
    Marked,
    /// It is a copy of what the seat's picture holds, which its seat was told.
    Copied,
    /// A voice on the air said it. What its seat is told of a report is the hearing's to
    /// say ([`crate::voices`]).
    Radio,
}

/// The cable a cut is news of, its seat and its two ends, while the table
/// names it.
fn cable_of(
    cables: &crate::cable::CableTable,
    beacons: &crate::tables::BeaconTable,
    news: &News,
) -> Option<crate::cable::Cable> {
    let near = beacon_named(news.subject)?;
    let far = beacon_named(news.detail)?;
    let seat = *beacons.seats().get(beacons.row_of(near).ok()?.index())?;
    let at = cables.find(SeatId::new(seat), crate::cable::ends_of(near, far))?;
    cables.rows().get(at).copied()
}

/// The beacon a raw asset id names, or `None` for any other asset.
fn beacon_named(asset: u32) -> Option<BeaconId> {
    let asset = AssetId::new(asset);
    (asset.tag() == AssetId::TAG_BEACON).then(|| BeaconId::new(asset.index()))
}

/// How many columns either way of where it stands a mending crew looks for a
/// cut: as far as a build drone sees.
pub(super) fn crew_sees(rules: &RulesTable) -> usize {
    // E7: cannot miss: the rules table refuses at load a kind that sees no whole voxel
    usize::try_from(rules.unit(UnitKind::BuildDrone).vision_radius_voxels).unwrap_or(0)
}

/// The run of `cable`, column by column from its lower id's end.
fn run_of(
    beacons: &crate::tables::BeaconTable,
    cable: &crate::cable::Cable,
) -> Option<impl Iterator<Item = [i32; 2]> + Clone + use<>> {
    let column = |end: BeaconId| {
        let row = beacons.row_of(end).ok()?;
        let at = *beacons.positions().get(row.index())?;
        Some(crate::targeting::column_of(at))
    };
    Some(crate::cable::laid_columns(
        column(cable.ends[0])?,
        column(cable.ends[1])?,
    ))
}

/// The bare column of `run` nearest the column `at`, `at` itself among them,
/// at most `reach` columns along the run from it, ties to the nearer to the
/// run's first end; `None` for none, and for a column off the run.
fn bare_near(
    voxels: &VoxelStore,
    seat: SeatId,
    run: impl Iterator<Item = [i32; 2]> + Clone,
    at: [i32; 2],
    reach: usize,
) -> Option<[i32; 2]> {
    let here = run.clone().position(|column| column == at)?;
    run.enumerate()
        .filter(|(place, _)| place.abs_diff(here) <= reach)
        .filter(|(_, column)| !crate::cable::column_holds(voxels, seat, *column))
        // item 62: the key ends in the column's place in the run, one a column.
        .min_by_key(|(place, _)| (place.abs_diff(here), *place))
        .map(|(_, column)| column)
}

impl World {
    /// How many pieces of news made way for want of room since the world was
    /// built or last restored. Diagnostic, as [`World::last_reports_refused`]
    /// is.
    #[must_use]
    pub const fn news_dropped(&self) -> u64 {
        self.news_dropped
    }

    /// The news `holder` holds, ascending by [`News::key`].
    pub(super) fn news_of(&self, holder: Holder) -> &[News] {
        let news = &self.pictures.news;
        let (blocks, block) = match holder {
            Holder::Seat(seat) => return news.seats.rows(usize::from(seat.raw())),
            Holder::Group(row) => (&news.groups, row),
            Holder::Unit(row) => (&news.units, row),
        };
        if self.block_key(holder).is_some() && blocks.key(block) == self.block_key(holder) {
            blocks.rows(block)
        } else {
            &[]
        }
    }

    /// The row `holder` holds of what `news` is about.
    fn held_news(&self, holder: Holder, news: &News) -> Option<News> {
        let rows = self.news_of(holder);
        rows.binary_search_by_key(&news.key(), News::key)
            .ok()
            .and_then(|at| rows.get(at).copied())
    }

    /// What the Stake `beacon`'s group knows beside its looks (M7's
    /// `sense1b3`), ascending by [`News::key`]: the seat's own for a Stake in
    /// touch; empty for a `beacon` that no longer stands. A read, as
    /// [`World::picture_holds`] is.
    #[must_use]
    pub fn beacon_news(&self, beacon: BeaconId) -> &[News] {
        self.picture_of_beacon(beacon)
            .map_or(&[], |holder| self.news_of(holder))
    }

    /// The news unit `unit` carries (M7's `sense1b3`): its own in the field, and
    /// its Stake's group's at one; empty for a unit no longer in the world. A
    /// read, as [`World::unit_knows`] is.
    #[must_use]
    pub fn unit_news(&self, unit: crate::tables::UnitId) -> &[News] {
        self.units
            .row_of(unit)
            .ok()
            .and_then(|row| self.holder_of_unit_row(row.index()))
            .map_or(&[], |holder| self.news_of(holder))
    }

    /// Write `news` into `holder`'s block, and count what made way for it
    /// unless the row is a copy, of which nothing is lost.
    fn write_news(&mut self, holder: Holder, news: News, copy: bool) -> NewsWrote {
        let key = match holder {
            Holder::Seat(seat) => Some(u32::from(seat.raw())),
            Holder::Group(_) | Holder::Unit(_) => self.block_key(holder),
        };
        let Some(key) = key else {
            return NewsWrote::Refused;
        };
        let tables = &mut self.pictures.news;
        let (blocks, block) = match holder {
            Holder::Seat(seat) => (&mut tables.seats, usize::from(seat.raw())),
            Holder::Group(row) => (&mut tables.groups, row),
            Holder::Unit(row) => (&mut tables.units, row),
        };
        blocks.claim(block, key);
        let wrote = blocks.write(block, news);
        if wrote.dropped() && !copy {
            self.news_dropped = self.news_dropped.saturating_add(1);
        }
        wrote
    }

    /// `holder` learns `news`, on this tick. The row is kept, the fresher word
    /// winning; a hand at a Stake whose own group learns of it puts that Stake
    /// in doubt, unless the Stake was scanned since; and the seat is told what
    /// it did not know. News of a Stake that has fallen, or of a cut mended
    /// since, is nothing. News of the fall of a raider reaches the Stake of
    /// `holder` that made it ([`World::hear_of_the_loss`]). What became of it, or `None`
    /// for what is nothing.
    pub(super) fn learn(&mut self, holder: Holder, news: News, how: How) -> Option<NewsWrote> {
        let stands = match news.kind {
            NewsKind::HandSeen => self.stake_of(&news).is_some(),
            NewsKind::CableCut => self.is_still_cut(&news),
            NewsKind::Lost | NewsKind::UnderAttack | NewsKind::TargetGone | NewsKind::Hunted => {
                true
            }
        };
        if !stands {
            return None;
        }
        let marks = news.kind == NewsKind::HandSeen && self.marks_for(holder, &news, how);
        let kept = News {
            detail: match news.kind {
                NewsKind::HandSeen if marks && matches!(holder, Holder::Group(_)) => {
                    news.detail | HAND_MARKED
                }
                NewsKind::HandSeen => news.detail & !HAND_MARKED,
                NewsKind::CableCut
                | NewsKind::Lost
                | NewsKind::UnderAttack
                | NewsKind::TargetGone
                | NewsKind::Hunted => news.detail,
            },
            ..news
        };
        let wrote = self.write_news(holder, kept, how == How::Copied);
        match news.kind {
            NewsKind::HandSeen => self.learn_hand(holder, news, how, wrote),
            // By radio it is a report, whoever brings it.
            NewsKind::CableCut if news.medium == Medium::Radio => {
                self.tell_of_what_was_brought(holder, &news, how, wrote);
            }
            NewsKind::CableCut => self.tell_news(EventKind::CutFound, holder, news, how, wrote),
            NewsKind::Lost => {
                self.hear_of_the_loss(holder, news.subject);
                self.tell_news(EventKind::LossReported, holder, news, how, wrote);
            }
            // Only ever said by radio, and told its seat as the report it was.
            NewsKind::UnderAttack | NewsKind::TargetGone | NewsKind::Hunted => {
                self.tell_of_what_was_brought(holder, &news, how, wrote);
            }
        }
        Some(wrote)
    }

    /// The Attack Stake that goes by `holder`'s picture and takes itself to have the
    /// raider `subject` has heard that it fell
    /// ([`crate::attack::AttackTable::unheard`]; M8's `orders1`).
    fn hear_of_the_loss(&mut self, holder: Holder, subject: u32) {
        if !self.attack.is_unheard(subject) {
            return;
        }
        let mut attack = core::mem::take(&mut self.attack);
        attack.tell_the_loss(subject, |beacon| {
            self.picture_of_beacon(beacon) == Some(holder)
        });
        self.attack = attack;
    }

    /// Whether the Stake `news` has a hand at is marked against for it, or was:
    /// `holder` is that Stake's own group, and either it marked for the hand
    /// before, with no scan since, or no doubt stands and it sees the hand, or
    /// is told of one seen since the last scan.
    fn marks_for(&self, holder: Holder, news: &News, how: How) -> bool {
        let Some((_, _, row)) = self.stake_of(news) else {
            return false;
        };
        let clear = self.beacons.in_doubt().get(row) == Some(&false);
        // E7: rule: a row the table does not hold was never scanned
        let scanned = self.beacons.scanned_at().get(row).copied().unwrap_or(0);
        let marked = |held: News| held.detail & HAND_MARKED != 0 && held.seen > scanned;
        self.holder_of_beacon_row(row) == Some(holder)
            && match how {
                How::Seen => clear || self.held_news(holder, news).is_some_and(marked),
                How::Marked => true,
                How::Brought(_) => clear && news.seen > scanned,
                How::Copied | How::Radio => false,
            }
    }

    /// Tell the seat of `news` as a line of `kind`, where `holder` is its
    /// picture and did not know of it.
    fn tell_news(
        &mut self,
        kind: EventKind,
        holder: Holder,
        news: News,
        how: How,
        wrote: NewsWrote,
    ) {
        let Holder::Seat(seat) = holder else {
            return;
        };
        let stake = match how {
            How::Seen => None,
            How::Brought(stake) => stake,
            How::Marked | How::Copied | How::Radio => return,
        };
        if !wrote.is_new() {
            return;
        }
        // E7: rule: news is told on the tick it was seen or later, so its telling is never before it
        let carried = self.tick.raw().saturating_sub(news.seen);
        self.emit(
            self.tick,
            Emission::of(kind)
                .seat(seat)
                .subject(AssetId::new(news.subject))
                .at(Position::from_array(news.at))
                .value(NewsLine::of_ticks(news.detail, carried).value())
                .told_at(stake),
        );
    }

    /// `holder`'s seat is told of `news`, which one of its machines took by radio out of
    /// touch, as somebody brings it. What home takes itself is told by the hearing.
    fn tell_of_what_was_brought(
        &mut self,
        holder: Holder,
        news: &News,
        how: How,
        wrote: NewsWrote,
    ) {
        let Some(what) = crate::say::What::by_radio(news.kind) else {
            return;
        };
        let (Holder::Seat(seat), How::Brought(stake)) = (holder, how) else {
            return;
        };
        if wrote.is_new() {
            let line = self.report_line(seat, what, news.subject, (news.at, news.seen));
            self.emit(self.tick, line.told_at(stake));
        }
    }

    /// The line that tells `seat` of a report that `what` is so of `subject`, at the place
    /// and seen on the tick given.
    pub(super) fn report_line(
        &self,
        seat: SeatId,
        what: crate::say::What,
        subject: u32,
        (at, seen): ([Fx; 3], u32),
    ) -> Emission {
        // E7: rule: a thing is told on the tick it was seen or later, so its telling is never before it
        let carried = self.tick.raw().saturating_sub(seen);
        Emission::of(EventKind::ReportTaken)
            .seat(seat)
            .subject(AssetId::new(subject))
            .at(Position::from_array(at))
            .value(NewsLine::of_ticks(u32::from(what.id()), carried).value())
    }

    /// The Stake a hand was seen at, its seat and its row, while it stands.
    fn stake_of(&self, news: &News) -> Option<(SeatId, BeaconId, usize)> {
        let row = self.beacons.row_of(beacon_named(news.subject)?).ok()?;
        let (owner, stake) = self.standing_stake(row.index())?;
        Some((owner, stake, row.index()))
    }

    /// What a hand seen does once `holder` knows of it ([`World::learn`]).
    fn learn_hand(&mut self, holder: Holder, news: News, how: How, wrote: NewsWrote) {
        let Some((owner, stake, row)) = self.stake_of(&news) else {
            return;
        };
        // E7: rule: a row the table does not hold was never scanned
        let scanned = self.beacons.scanned_at().get(row).copied().unwrap_or(0);
        let machine = u8::try_from(news.detail & !HAND_MARKED)
            .ok()
            .and_then(StructureKind::from_id);
        let by = SeatId::new(news.actor);
        let own = self.holder_of_beacon_row(row) == Some(holder);
        if own
            && self.beacons.in_doubt().get(row) == Some(&false)
            && (how == How::Seen || news.seen > scanned)
        {
            let stake_told_at = match how {
                How::Brought(told_at) => told_at,
                How::Seen | How::Marked | How::Copied | How::Radio => None,
            };
            // E7: rule: news is told on the tick it was seen or later, so its telling is never before it
            let carried = self.tick.raw().saturating_sub(news.seen);
            let mark = Mark::HandSeen { by, machine };
            self.mark(owner, stake, row, (mark, news.at), (carried, stake_told_at));
            return;
        }
        // A hand the Stake was marked for is told by that mark's line, and is
        // known from then on. One seen again since the scan that ended the last
        // doubt is news.
        let wrote = match wrote {
            NewsWrote::Fresher { over } if scanned > 0 && over <= scanned => NewsWrote::New,
            other => other,
        };
        let detail = HandReport { by, machine }.detail();
        let news = News { detail, ..news };
        self.tell_news(EventKind::HandReported, holder, news, how, wrote);
    }

    /// Whether the column a cut is news of is still bare, on a cable the table
    /// still names.
    fn is_still_cut(&self, news: &News) -> bool {
        cable_of(&self.cables, &self.beacons, news).is_some_and(|cable| {
            let column = crate::targeting::column_of(news.at);
            !crate::cable::column_holds(&self.voxels, SeatId::new(cable.seat), column)
        })
    }

    /// `by`'s commander is at work on a tampering act at the Stake `beacon` of
    /// `owner`'s, at `at`: every sensor of `owner`'s that sees it tells its own
    /// holder (`sensing.md`, section 6), and the Stake's own group marks the
    /// Stake for it at once. Nothing where the machine it worked at is gone:
    /// that work breaks at its commander's next decision, and a hand at nothing
    /// is no mark. `meter` counts one unit a sensor and a structure row read.
    pub(super) fn see_hand(
        &mut self,
        owner: SeatId,
        by: SeatId,
        beacon: BeaconId,
        at: [Fx; 3],
        meter: &dyn crate::seams::Meter,
    ) {
        let Some((target, machine)) = self.hand_seen_at(owner, by, beacon, at, meter) else {
            return;
        };
        let Ok(subject) = AssetId::of_beacon(beacon) else {
            return;
        };
        let news = News {
            kind: NewsKind::HandSeen,
            subject: subject.raw(),
            actor: by.raw(),
            detail: machine.map_or(0, |machine| u32::from(machine.id())),
            at,
            seen: self.tick.raw(),
            medium: Medium::Told,
        };
        let mut walk: usize = 0;
        while let Some((sensor, next)) = self.sensor_at_metered(walk, meter) {
            walk = next;
            if sensor.seat != owner {
                continue;
            }
            let Some(holder) = self.holder_at_walk(next.saturating_sub(1)) else {
                continue;
            };
            let known = self
                .held_news(holder, &news)
                .is_some_and(|held| held.seen >= news.seen);
            if !known && sensor.sees_metered(self.land().heights, target, meter) {
                self.learn(holder, news, How::Seen);
            }
        }
    }

    /// Note a thing of `seat`'s that fell on this tick, for the tick's end to
    /// ask who saw it ([`World::settle_news`]), and tell the group it stood in
    /// at once, before that group can be re-formed. `in_touch` is whether its
    /// seat knows of it already: it fell in touch, or by the seat's own hand.
    pub(super) fn note_fallen(
        &mut self,
        seat: SeatId,
        subject: Result<AssetId, crate::ids::IdError>,
        kind: u8,
        at: [Fx; 3],
        (group, in_touch): (Option<Holder>, bool),
    ) {
        let Ok(subject) = subject else {
            return;
        };
        let news = News {
            kind: NewsKind::Lost,
            subject: subject.raw(),
            actor: NO_ACTOR,
            detail: u32::from(kind),
            at,
            seen: self.tick.raw(),
            medium: Medium::Told,
        };
        if let Some(group @ Holder::Group(_)) = group
            && !in_touch
        {
            self.learn(group, news, How::Seen);
        }
        self.pictures.news.fallen_now.push(Fallen {
            seat,
            news,
            in_touch,
        });
    }

    /// The tick's news, at its end, once the groups are re-formed: rows of cuts
    /// mended or gone are dropped where the ground may have changed (`dug`),
    /// what is cut is looked at, what fell is told to who saw it, and a crew
    /// that knows where its cut is stops looking.
    pub(super) fn settle_news(&mut self, dug: bool) {
        if dug && self.pictures.news.holds_any(NewsKind::CableCut) {
            self.forget_mended();
        }
        let mut cut = core::mem::take(&mut self.pictures.news.cut_now);
        let cut_now = !cut.is_empty();
        for news in &cut {
            // The line of the cut says where, when the seat sees its first gap
            // as it is cut (item 288): the seat knows, and is told no more.
            if let Some(cable) = cable_of(&self.cables, &self.beacons, news)
                && self.told_by(SeatId::new(cable.seat), Target::place(news.at))
            {
                self.write_news(Holder::Seat(SeatId::new(cable.seat)), *news, true);
            }
        }
        cut.clear();
        self.pictures.news.cut_now = cut;
        if cut_now || self.is_decision_tick() {
            self.see_cuts();
        }
        self.see_the_fallen();
        self.settle_searches(dug);
    }

    /// Drop every row of a cut whose cable is gone or whole again. A column
    /// mended while the cable is still bare beside it hands the row on to the
    /// nearest bare one its crew sees from there.
    fn forget_mended(&mut self) {
        let mut news = core::mem::replace(&mut self.pictures.news, NewsTables::none());
        let reach = crew_sees(&self.rules);
        let still = |row: &News| {
            let cable = cable_of(&self.cables, &self.beacons, row)?;
            let run = run_of(&self.beacons, &cable)?;
            let at = crate::targeting::column_of(row.at);
            let seat = SeatId::new(cable.seat);
            let [x, y] = bare_near(&self.voxels, seat, run, at, reach)?;
            Some(News {
                at: self.standing_point([x, y, 0]),
                ..*row
            })
        };
        news.rewrite(|row| match row.kind {
            NewsKind::CableCut => still(row),
            NewsKind::HandSeen
            | NewsKind::Lost
            | NewsKind::UnderAttack
            | NewsKind::TargetGone
            | NewsKind::Hunted => Some(*row),
        });
        self.pictures.news = news;
    }

    /// Every sensor that sees the bare ground of a cable of its seat's that was
    /// whole tells its holder where, and tells its seat too where it speaks for
    /// it, as the seat's commander does wherever it stands (`sensing.md`,
    /// section 7).
    fn see_cuts(&mut self) {
        for at in 0..self.cables.rows().len() {
            let Some(cable) = self.cables.rows().get(at).copied() else {
                continue;
            };
            if !cable.ever_whole || cable.reported_whole {
                continue;
            }
            let (Ok(near), Ok(far), Some(run)) = (
                AssetId::of_beacon(cable.ends[0]),
                AssetId::of_beacon(cable.ends[1]),
                run_of(&self.beacons, &cable),
            ) else {
                continue;
            };
            let seat = SeatId::new(cable.seat);
            for [x, y] in run {
                if crate::cable::column_holds(&self.voxels, seat, [x, y]) {
                    continue;
                }
                let news = News {
                    kind: NewsKind::CableCut,
                    subject: near.raw(),
                    actor: NO_ACTOR,
                    detail: far.raw(),
                    at: self.standing_point([x, y, 0]),
                    seen: self.tick.raw(),
                    medium: Medium::Told,
                };
                self.see_cut(seat, news, [x, y]);
            }
        }
    }

    /// Who sees the bare column `[x, y]` that `news` is of ([`World::see_cuts`]).
    fn see_cut(&mut self, seat: SeatId, news: News, [x, y]: [i32; 2]) {
        let mut walk: usize = 0;
        while let Some((sensor, next)) = self.sensor_at(walk) {
            walk = next;
            if sensor.seat != seat {
                continue;
            }
            let Some(holder) = self.holder_at_walk(next.saturating_sub(1)) else {
                continue;
            };
            let picture = Holder::Seat(seat);
            // A report by radio is not yet known.
            let new_to = |to: Holder| {
                let held = self.held_news(to, &news);
                held.is_none_or(|held| held.medium == Medium::Radio)
            };
            let tells = crate::sight::tells(&sensor, Some(holder), seat) && new_to(picture);
            if (new_to(holder) || tells) && sensor.sees_ground(self.land().heights, x, y) {
                self.learn(holder, news, How::Seen);
                if tells && holder != picture {
                    self.learn(picture, news, How::Seen);
                }
            }
        }
    }

    /// What fell this tick is told to every sensor of its seat's that saw the
    /// place, and kept by those out of touch. A seat that knows of it already,
    /// from its own thing or its own sensors, keeps the row beside them, so that
    /// their word of it is no news when it comes home. It keeps it too for an
    /// Attack Stake of its that is not joined to it and takes itself to have the
    /// fallen raider ([`World::hear_of_the_loss`]), which hears of it once it is, or
    /// once a unit brings it.
    fn see_the_fallen(&mut self) {
        let mut fallen = core::mem::take(&mut self.pictures.news.fallen_now);
        for Fallen {
            seat,
            news,
            in_touch,
        } in &fallen
        {
            let target = Target::place(news.at);
            let picture = Holder::Seat(*seat);
            let mut walk: usize = 0;
            while let Some((sensor, next)) = self.sensor_at(walk) {
                walk = next;
                if sensor.seat != *seat {
                    continue;
                }
                let Some(holder) = self.holder_at_walk(next.saturating_sub(1)) else {
                    continue;
                };
                if holder != picture
                    && self.held_news(holder, news).is_none()
                    && self.sensor_sees(&sensor, target)
                {
                    self.learn(holder, *news, How::Seen);
                }
            }
            let news_tables = &self.pictures.news;
            let carried = news_tables.groups.holds(news) || news_tables.units.holds(news);
            let waited_for = self.attack.is_unheard(news.subject);
            if (carried || waited_for) && (*in_touch || self.told_by(*seat, target)) {
                self.hear_of_the_loss(picture, news.subject);
                if carried || self.attack.is_unheard(news.subject) {
                    self.write_news(picture, *news, true);
                }
            }
        }
        fallen.clear();
        self.pictures.news.fallen_now = fallen;
    }

    /// Where the crew of `beacon` knows the cable `news` names to be cut: the
    /// column its group was told of.
    pub(super) fn known_cut(
        &self,
        beacon: BeaconId,
        cable: &crate::cable::Cable,
    ) -> Option<[i32; 2]> {
        let holder = self.picture_of_beacon(beacon)?;
        let news = News {
            kind: NewsKind::CableCut,
            subject: AssetId::of_beacon(cable.ends[0]).ok()?.raw(),
            actor: NO_ACTOR,
            detail: AssetId::of_beacon(cable.ends[1]).ok()?.raw(),
            at: [Fx::ZERO; 3],
            seen: 0,
            medium: Medium::Told,
        };
        self.held_news(holder, &news)
            .map(|held| crate::targeting::column_of(held.at))
    }

    /// The build drone `unit` looks over the stretch `job` names of the cable its
    /// beacon `home`'s target lays: it learns of the first bare column it sees
    /// ([`World::learn`]), and knows the column it came to as well, which it
    /// would mend from where it stands. Answers the place in the run up to which
    /// it looked: past the column it came to, to the first it cannot see, or the
    /// whole stretch once it found a cut.
    pub(super) fn look_for_cut(
        &mut self,
        unit: u32,
        home: BeaconId,
        job: super::site::SearchJob,
    ) -> u16 {
        let row = crate::math::index::row(unit);
        let [first, end] = job.over;
        // E7: rule: a stretch no drone can stand beside is passed over
        let from = job.from.map_or(end, |(at, _)| at);
        let ends = self.targets.cable_ends().get(job.target).copied();
        let cable = ends.and_then(|ends| {
            let ends = crate::cable::ends_of(ends[0], ends[1]);
            let at = self.cables.find(self.seat_of_beacon(home), ends)?;
            self.cables.rows().get(at).copied()
        });
        let Some((cable, run)) =
            cable.and_then(|cable| Some((cable, run_of(&self.beacons, &cable)?)))
        else {
            return end;
        };
        let seat = SeatId::new(cable.seat);
        let mut bare = None;
        for (at, [x, y]) in (first..end).zip(run.skip(usize::from(first))) {
            let sees = self.unit_row_sees_ground(row, x, y);
            if !sees && at > from {
                return at;
            }
            if (sees || at == from) && !crate::cable::column_holds(&self.voxels, seat, [x, y]) {
                bare = Some([x, y]);
                break;
            }
        }
        let (Some([x, y]), Ok(near), Ok(far), Some(holder)) = (
            bare,
            AssetId::of_beacon(cable.ends[0]),
            AssetId::of_beacon(cable.ends[1]),
            self.holder_of_unit_row(row),
        ) else {
            return end;
        };
        let news = News {
            kind: NewsKind::CableCut,
            subject: near.raw(),
            actor: NO_ACTOR,
            detail: far.raw(),
            at: self.standing_point([x, y, 0]),
            seen: self.tick.raw(),
            medium: Medium::Told,
        };
        self.learn(holder, news, How::Seen);
        end
    }

    /// A crew looks along a cable only while the cable is cut and its Stake does
    /// not know where: any other target's count is back at nothing. So is that
    /// of a crew that has looked at all it could, where the ground changed
    /// (`dug`): a stretch it passed over may be in reach now.
    fn settle_searches(&mut self, dug: bool) {
        for slot in 0..self.targets.searched().len() {
            if self.targets.searched().get(slot) == Some(&0) {
                continue;
            }
            let looks = self.targets.beacons().get(slot).copied().zip(
                self.targets
                    .cable_ends()
                    .get(slot)
                    .copied()
                    .filter(|ends| *ends != NO_CABLE),
            );
            let looks = looks.is_some_and(|(beacon, ends)| {
                let ends = crate::cable::ends_of(ends[0], ends[1]);
                self.cables
                    .find(self.seat_of_beacon(beacon), ends)
                    .and_then(|at| self.cables.rows().get(at))
                    .is_some_and(|cable| {
                        cable.ever_whole
                            && !cable.reported_whole
                            && self.known_cut(beacon, cable).is_none()
                    })
                    && !(dug && super::site::has_looked_all_along(self, beacon, slot))
            });
            if !looks {
                self.targets.set_searched(slot, 0);
            }
        }
    }

    /// Unit row `row`, leaving a Stake of `holder`'s, is handed what the group
    /// knows, the freshest its room holds ([`World::hand_off`]); of the seat's
    /// picture not what its own seat knows it lost, which is news to nobody but a
    /// Stake that has not heard ([`World::is_news_to_nobody`]).
    pub(super) fn hand_news(&mut self, row: usize, holder: Holder) {
        let mut moved = core::mem::take(&mut self.pictures.news.moved);
        moved.clear();
        let seats = matches!(holder, Holder::Seat(_));
        moved.extend(
            self.news_of(holder)
                .iter()
                .filter(|news| !(seats && self.is_news_to_nobody(news))),
        );
        if let Some(id) = self.units.ids().get(row).copied() {
            self.pictures.news.units.reset(row, id);
        }
        for news in &moved {
            let detail = match news.kind {
                NewsKind::HandSeen => news.detail & !HAND_MARKED,
                NewsKind::CableCut
                | NewsKind::Lost
                | NewsKind::UnderAttack
                | NewsKind::TargetGone
                | NewsKind::Hunted => news.detail,
            };
            self.write_news(Holder::Unit(row), News { detail, ..*news }, true);
        }
        moved.clear();
        self.pictures.news.moved = moved;
    }

    /// Whether `news`, which its seat holds, is of a loss that every Stake of the
    /// seat's it concerns has heard of: all but an Attack Stake that takes itself
    /// to have the raider that fell ([`crate::attack::AttackTable::unheard`]).
    fn is_news_to_nobody(&self, news: &News) -> bool {
        news.kind == NewsKind::Lost && !self.attack.is_unheard(news.subject)
    }

    /// The news unit row `row` carries, taken off it to be told
    /// ([`World::report`]); the caller hands the buffer back.
    pub(super) fn take_unit_news(&mut self, row: usize) -> crate::reserved::Reserved<News> {
        let mut moved = core::mem::take(&mut self.pictures.news.moved);
        moved.clear();
        moved.extend_from_slice(self.pictures.news.units.rows(row));
        if let Some(id) = self.units.ids().get(row).copied() {
            self.pictures.news.units.reset(row, id);
        }
        moved
    }

    /// What `holder` knows beside its looks, told to `seat` by its commander,
    /// who stands at `stake` ([`World::commanders_tell_their_seats`]); `holder`
    /// keeps it.
    pub(super) fn tell_seat_the_news(
        &mut self,
        seat: SeatId,
        holder: Holder,
        stake: Option<BeaconId>,
    ) {
        let mut moved = core::mem::take(&mut self.pictures.news.moved);
        moved.clear();
        moved.extend_from_slice(self.news_of(holder));
        for news in &moved {
            let how = if self.is_marked_by(news, holder) {
                How::Marked
            } else {
                How::Brought(stake)
            };
            self.learn(Holder::Seat(seat), *news, how);
        }
        moved.clear();
        self.pictures.news.moved = moved;
    }

    /// Whether `news` is of a hand at a Stake of `holder`'s own, which was marked
    /// against for it.
    fn is_marked_by(&self, news: &News, holder: Holder) -> bool {
        news.kind == NewsKind::HandSeen
            && news.detail & HAND_MARKED != 0
            && self
                .stake_of(news)
                .and_then(|(_, _, row)| self.holder_of_beacon_row(row))
                == Some(holder)
    }

    /// Gather what `source`, a holder under the column `old`, knows, for the
    /// holder packed as `to` ([`World::move_pictures`]). A group is told nothing
    /// of what its seat knows it lost, but what a Stake has not heard of
    /// ([`World::is_news_to_nobody`]).
    pub(super) fn gather_news(&mut self, to: (u32, Holder), source: Holder, old: &[u32]) {
        let mut gather = core::mem::take(&mut self.pictures.news.gather);
        let seats = matches!(source, Holder::Seat(_));
        let group = matches!(to.1, Holder::Group(_));
        for news in self.news_of(source) {
            if seats && group && self.is_news_to_nobody(news) {
                continue;
            }
            let marked = news.kind == NewsKind::HandSeen
                && news.detail & HAND_MARKED != 0
                && self
                    .stake_of(news)
                    .and_then(|(_, _, row)| self.holder_in(old, row, true))
                    == Some(source);
            gather.push(Gathered {
                to: to.0,
                seats,
                marked,
                news: *news,
            });
        }
        self.pictures.news.gather = gather;
    }

    /// Rebuild `holder`, packed as `key`, from what [`World::gather_news`]
    /// gathered for it: what the seat's own picture held first, so what a group
    /// brings is told only where the seat did not know it.
    pub(super) fn rebuild_news(&mut self, key: u32, holder: Holder) {
        self.forget_news(holder);
        let gather = core::mem::take(&mut self.pictures.news.gather);
        for from_seat in [true, false] {
            for row in gather
                .iter()
                .filter(|row| row.to == key && row.seats == from_seat)
            {
                let how = match (from_seat, row.marked) {
                    (true, _) => How::Copied,
                    (false, true) => How::Marked,
                    (false, false) => How::Brought(None),
                };
                self.learn(holder, row.news, how);
            }
        }
        self.pictures.news.gather = gather;
    }

    /// Empty `holder`'s news, keeping its block for it.
    fn forget_news(&mut self, holder: Holder) {
        let key = self.block_key(holder);
        let tables = &mut self.pictures.news;
        match holder {
            Holder::Seat(seat) => tables
                .seats
                .reset(usize::from(seat.raw()), u32::from(seat.raw())),
            // E7: rule: a row the table does not hold keeps its block for nobody
            Holder::Group(row) => tables.groups.reset(row, key.unwrap_or(NO_KEY)),
            // E7: rule: as a group's
            Holder::Unit(row) => tables.units.reset(row, key.unwrap_or(NO_KEY)),
        }
    }
}

impl NewsBlocks {
    /// Whether any block holds this very piece of news.
    fn holds(&self, news: &News) -> bool {
        (0..self.blocks()).any(|b| self.of(b, news.key()) == Some(*news))
    }
}
