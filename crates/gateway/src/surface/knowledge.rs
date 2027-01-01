// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The knowledge reads: what a seat is allowed to know about the match it is
//! in.
//!
//! Spec section 12's Knowledge group, minus the four methods `gateway.proto`
//! gives no request/response pair. Every one of them reads the **frozen
//! planning snapshot or the live world through the fog filter**, a seat's
//! features as it was last told them ([`pharmakos_sim::world::World::known_to`]),
//! and not one of them steps anything: `estimate_route` prices its legs through
//! [`crate::routes::RouteAdapter`], which borrows the graph of the asking
//! seat's own ground and has no `World` in its hand, and it answers only in a Lull
//! (the owner's "Refuse in a Push", 2026-11-21), its `covering` and `toward`
//! waypoints included; `get_map_summary`'s features read the hosted world
//! through the sim's own resolver, borrowed read-only ([`crate::targeting`]),
//! and rank by the cost of the walk the router serves, priced without running
//! anything; their travel times (`travel_ms`, `reachable`) are told only in a
//! Lull, over the frozen planning world, and withheld in every other phase, a
//! Push, a recap and an ended match (the owner's "Omit them in a Push",
//! 2026-11-21, built by S3's `mapw`; decisions-log item 170), so no walk is
//! priced there; and
//! `get_economy_forecast` reads the calling seat's own
//! row of the hosted world -- the frozen planning world in a Lull or a recap,
//! the live one in a Push -- and, in a Lull, prices the seat's own seal by the
//! verifier's `$` projection, which is arithmetic over the file and runs
//! nothing (AGENTS.md section 3 rule 2; spec section 11's allowed estimates).
//! `get_briefing`'s standing and `get_recap`'s settlement read the sim's own
//! audit and the Ledger's own `settled` events, and restate no rule of either.
//!
//! # Salience, per method
//!
//! [`crate::detail`] fixes the two rules T9 froze -- the `_status` footer is
//! never cut, and summaries outrank details. The per-method order is each
//! method's own, and here it is, once, so a reviewer can read it without
//! opening five functions:
//!
//! | Method | Cut first | Never cut |
//! |---|---|---|
//! | `get_briefing` | nothing: it is already one page | the notebook, the standing, the segment length, the prose |
//! | `get_recap` | nothing | the prose |
//! | `list_beacons` | beacons past the budget, **own beacons last** | the cursor that says where the cut fell |
//! | `get_beacon` | nothing: one beacon is one beacon | the summary and the prose |
//! | `get_map_summary` | nothing | the extent, the seed, the prose, every feature |
//! | `get_economy_forecast` | what-if answers past the budget | the treasury and the power figures |
//! | `estimate_route` | nothing: a route with legs missing is a wrong number | every leg |
//!
//! `list_beacons` is the only one with a real order to state, and it is worth
//! its sentence: **a seat's own beacons come last in the cut and first in the
//! answer**, because a seat that asked for a brief listing and got somebody
//! else's beacons instead of its own would have been told the least useful half
//! of what it can see.

use core::num::{NonZeroU32, NonZeroUsize};
use std::collections::BTreeMap;

use pharmakos_proto::json::grammar::Said;
use pharmakos_proto::said;

use pharmakos_proto::gp::api::v1::remembered_contact::AgeStep;
use pharmakos_proto::gp::v1::Voxel;
use pharmakos_proto::json::Json;
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::math::quantity::{Money, Ms};
use pharmakos_sim::runner::MatchEndReason;
use pharmakos_sim::tables::{SeatId, UnitId, UnitKind};
use pharmakos_sim::world::World;

use crate::detail::{self, Detail};
use crate::error::Error;
use crate::fog::{Audience, FogFilter, Viewer, Vision};
use crate::rpc::Request;
use crate::strings;
use crate::surface::{BandError, RecapFacts, Surface};
use crate::view;

/// The age step's full name, for its wire spelling (decisions-log item 80).
const AGE_STEP_ENUM: &str = "gp.api.v1.RememberedContact.AgeStep";

/// How many beacons one page of `list_beacons` carries at each rung.
///
/// PLACEHOLDER: the beacon ladder 8 / 24 / 40 — owner, at hardening, with the rest of the read-method budgets.
/// 8 / 24 / 40 are working numbers. 40 is item 63's world total
/// for beacons, so `full` is "every beacon there could be" by construction, and
/// the two rungs below it step roughly by three as spec section 12's token
/// budgets do. OWNER sets the real ladder at hardening, with the rest of the
/// read-method budgets and `crate::detail::events`.
#[must_use]
pub const fn beacon_budget(detail: Detail) -> usize {
    match detail {
        Detail::Brief => 8,
        Detail::Unspecified | Detail::Standard => 24,
        Detail::Full => 40,
    }
}

/// The most waypoints one `estimate_route` may name.
///
/// A route costs one estimate per leg (the walk the router would serve, its
/// partial routes chained, near pair or far) and there is no estimate cache
/// (decisions-log item 61), so the count is the caller's multiplier on the
/// gateway's whole single-threaded turn: measured on the shipped 384x384x64
/// map, 2 000 waypoints between two far corners is a 64 KiB request -- well
/// inside [`crate::frame::MAX_MESSAGE_BYTES`] -- that takes twelve seconds,
/// during which nothing else is answered and the match is not stepped. So the
/// count is refused before any search runs, the same shape
/// `get_economy_forecast` already refuses a surplus of what-ifs in.
///
/// PLACEHOLDER: 64 waypoints a route — owner, at hardening, with the rate limits.
/// 64 is a working number -- a route with more legs than a
/// playbook has steps at item 94's 128-unit budget is not a route an editor
/// draws. OWNER settles it at hardening with the rate limits, beside
/// [`crate::surface::MAX_WAIT_MS`] and the draft bounds.
pub const MAX_WAYPOINTS: usize = 64;

/// How many what-if answers one `get_economy_forecast` carries at each rung.
///
/// PLACEHOLDER: the what-if ladder, as [`beacon_budget`] — owner, at hardening, settled with it.
#[must_use]
pub const fn what_if_budget(detail: Detail) -> usize {
    match detail {
        Detail::Brief => 2,
        Detail::Unspecified | Detail::Standard => 8,
        Detail::Full => 24,
    }
}

impl Surface {
    /// `get_briefing`: the main read.
    ///
    /// The notebook is at the **top**, as spec section 12 asks, and it is the
    /// seat's own: [`Surface::seat_state`] is the only path to it and it takes
    /// the subject asking, so `admin` and another seat both get nothing.
    ///
    /// In a Lull the prose ends with the "this round" sentence
    /// ([`Surface::this_round`]): what the seat's sealed or carried playbook
    /// does this round wherever its route reads the map, read off the frozen
    /// world as the sim will read it. Like the notebook, it is the seat's own,
    /// and it goes only to a caller that holds `plan.submit` -- the seat's own
    /// client. The built-in advisor reads a human seat's briefing with a token
    /// that never holds that scope (`crate::serve`'s advisor scopes), and a
    /// sentence about the seat's playbook is exactly what decisions-log item
    /// 111 keeps from it: what it advises must not depend on what the seat
    /// wrote.
    ///
    /// From S3, `licences_held`: the licences the sim's licence table holds for
    /// the seat, ascending (decisions-log item 153 (3); S3's plan, E2), left
    /// out while it holds none. The seat's own, like the rest of the briefing:
    /// no seat reads another seat's set here.
    pub(super) fn get_briefing(
        &self,
        subject: crate::token::Subject,
        held: crate::scopes::ScopeSet,
        request: &Request,
    ) -> Result<Json, Error> {
        let seat = Surface::seat_of(subject, "a briefing")?;
        // Validated, then not spent: a briefing is already one page, so no rung
        // cuts it. The parameter is refused when it names a rung that does not
        // exist, because a budget the gateway ignored would be read as a
        // complete answer (`crate::detail`).
        let _ = detail::of(request)?;
        let notes = self.seat_state(subject, seat)?.notebook.clone();

        let host = self.host()?;
        let world = host.world();
        let by_report =
            crate::own::told_by_report(Viewer::Seat(seat), host.runner().phase(), &self.fog);
        let last_told = by_report.then_some(&self.last_told);
        let beacons = beacons_held(world, seat, last_told)?;
        let units = units_fielded(world, seat, last_told)?;
        let living = u32::try_from(
            (0..world.seats().seats().len())
                .filter(|row| world.seats().is_alive(*row))
                .count(),
        )
        .map_err(|_| Error::internal("more living seats than a seat id can number"))?;
        let place = self.told_place(seat, by_report)?;
        let segment_ms = host.runner().frozen().coming_segment_ms();
        let briefing = strings::briefing(
            host.runner().phase(),
            host.runner().round(),
            world.match_state().round_limit(),
            segment_ms,
            beacons,
            units,
        );
        let standing = strings::standing(
            living,
            place.rank.map(|rank| (rank.get(), place.of)),
            place.score,
            by_report,
        );
        // The Lull's "this round" sentence, after the standing: what this
        // round's playbook does wherever its route reads the map. Never to an
        // advisor, which holds no `plan.submit`.
        let this_round = if held.holds(crate::scopes::Scope::PlanSubmit) {
            self.this_round(seat)?
        } else {
            None
        };

        let (out, heard) = self.out_and_heard(seat)?;
        let prose = [
            Some(briefing),
            Some(standing),
            units_out_sentence(&out),
            heard,
            this_round,
        ];
        let prose: Vec<String> = prose.into_iter().flatten().collect();

        // The licences this seat holds, ascending (decisions-log item 153 (3);
        // S3's plan, E2): its own, and left out while it holds none.
        let licences = self.licences_told(seat)?;
        let held: Vec<Json> = (licences.iter())
            .filter(|row| row.seat == seat)
            .map(|row| Json::String(licence_wire(row.licence)))
            .collect();

        let mut entries = vec![
            (String::from("notes"), Json::String(notes)),
            (
                String::from("standing"),
                // Spec section 3: a seat's OWN score and displayed rank only,
                // both on the full audit score, and outside a Lull as the seat
                // was last told them ([`Surface::told_place`]). A seat
                // out of the match holds no place, so its `rank` is left out
                // rather than written as a 0 a reader would take for one, as
                // `beacon_summary` leaves an unknown field out; its score is
                // still its own held value.
                Json::Object(standing_entries(place, living)),
            ),
            (
                String::from("segment_length_ms"),
                Json::Number(segment_ms.raw().to_string()),
            ),
            (String::from("prose"), Json::String(prose.join(" "))),
        ];
        if !held.is_empty() {
            entries.push((String::from("licences_held"), Json::Array(held)));
        }
        // M5's `study2`: the seat's own lines of study, left out while it
        // has none.
        let study = study_lines(
            &self.held,
            world,
            seat,
            segment_ms,
            host.runner().phase() == pharmakos_sim::runner::MatchPhase::Lull,
            by_report,
        )?;
        if !study.is_empty() {
            entries.push((String::from("study"), Json::Array(study)));
        }
        // M5's `study3`: what the seat's own fire hit of its own in the last
        // Push, left out where the record does not hold it whole.
        if let Some(own_fire) = own_fire(self.recap_facts(), seat)? {
            entries.push((String::from("own_fire"), own_fire));
        }
        // M6's `tamp3`: the enemy guns the Ledger checks this seat's orders
        // by, in a Lull, when there are orders to write; and `known2`'s
        // Stakes but the cores, where a strip may be planned (item 350).
        if host.runner().phase() == pharmakos_sim::runner::MatchPhase::Lull {
            let guns = self.told_guns(seat)?;
            if !guns.is_empty() {
                entries.push((String::from("known_guns"), Json::Array(guns)));
            }
            let stakes = self.told_stakes(seat)?;
            if !stakes.is_empty() {
                entries.push((String::from("known_stakes"), Json::Array(stakes)));
            }
            if !out.is_empty() {
                entries.push((
                    String::from("units_out"),
                    Json::Array(told_units_out(&out)?),
                ));
            }
        }
        Ok(Json::Object(entries))
    }

    /// The briefing's two lines of a Lull alone: the seat's own units still out (M7's
    /// `sense2`), and what it heard and still holds (M8's `ears3`), by the names of the
    /// map's squares, for a reader that has no map to draw. The second is nothing where
    /// the seat's fog is lifted, as the view's `heard` is empty there.
    ///
    /// # Errors
    ///
    /// As [`units_out`] and [`super::heard::briefing_line`].
    fn out_and_heard(&self, seat: SeatId) -> Result<(Vec<UnitOut>, Option<String>), Error> {
        let runner = self.host()?.runner();
        if runner.phase() != pharmakos_sim::runner::MatchPhase::Lull {
            return Ok((Vec::new(), None));
        }
        let world = runner.world();
        let heard = if self.fog.unfogged(seat) {
            None
        } else {
            super::heard::briefing_line(world, seat, runner.tick())?
        };
        Ok((units_out(world, seat)?, heard))
    }

    /// `get_recap`: what the last round did.
    ///
    /// The prose is match-wide and is told to every caller: which round last
    /// ended, how many ticks its segment ran, and how the match ended when it
    /// has. Both figures come from the segment's own end as the sim reported
    /// it ([`crate::surface::RecapFacts`]): read off the match state once the
    /// segment had closed, they said "Round N ran 0 ticks" for a round that
    /// ran in full (decisions-log item 130 (4), found by the `check` lane).
    ///
    /// A **seat** is told its own settlement and shortfall as well (spec
    /// section 7, "Settlement"; the register's X-16), as `settlement` and
    /// `shortfall` and as two sentences after the match-wide ones. Both are
    /// the seat's own, like every number on this surface: another seat's
    /// income is on no wire, so a caller that is no seat -- `admin`, a
    /// spectator -- is told the prose alone.
    ///
    /// * **The settlement**: `bmi_dollars` is what the Ledger credited the
    ///   seat, the `settled` event's own value (the BMI after its band's
    ///   adjustment), and `award_dollars` is 0, as `gateway.proto` says it is
    ///   until S4 brings the awards the fund is split by. `band_rank` (from 1,
    ///   the leader first) and `band_percent` are the sim's own reads,
    ///   `economy::ladder_place` and `economy::band_percent`, over the ladder
    ///   as the Ledger read it ([`crate::surface::RecapFacts::band`];
    ///   decisions-log item 134 (2) (c)). When the sim's event bus dropped
    ///   events at the segment, a `settled` among them, the ladder cannot be
    ///   rebuilt: `band_rank` and `band_percent` are left out (a `band_rank`
    ///   of 0, which counts from 1, says "not told") and the prose says why,
    ///   while the rest of the recap is still told.
    /// * **A feed loss**: when the bus dropped any event in the segment, the
    ///   prose says how many, since the failures below may then be short. A
    ///   segment end whose own `segment_ended` was dropped has no record, and
    ///   the recap refuses as `INTERNAL`, naming the loss, rather than tell
    ///   the round before it.
    /// * **The shortfall**, only when some of the seat's own beacons were
    ///   dark as the segment ended and its grid was short of power, draw
    ///   outrunning supply with every beacon lit (the shed past the seat's
    ///   headroom; decisions-log item 333): `beacon_ids` names them, `b_NN`,
    ///   ascending, and `kw` is the grid's own shed read at that segment end
    ///   (`power::dark_load`'s `shed`; the same item). Where supply would cover
    ///   draw with them lit, the grid is short of nothing: no `shortfall`
    ///   is told, and the prose names the beacons and the rule that relights
    ///   them instead ([`strings::held_dark`]).
    /// * **Why a step found nothing**: one sentence per distinct `step_failed`
    ///   the seat's playbook met in the segment, with how often, in the order
    ///   each first happened ([`strings::recap_step_failed`]): "3 matched,
    ///   and your seat knew of no way to any" for a description that matched
    ///   and led nowhere (`docs/design/targeting.md`, "Surfaces").
    /// * **What the seat's Sentries fired on** (S4's plan, step 2): one
    ///   sentence per Sentry of the seat's own and card of its rote that
    ///   opened fire in the segment, naming where the Sentry stands, the card
    ///   and its reading, and how often it opened on the seat's own units and
    ///   on other seats' ([`strings::recap_sentry_fire`]), in ascending place
    ///   and card. The seat's own Sentries only, like every line here. A
    ///   record resumed from a save of format version 4 holds no count, and
    ///   the prose says that in place of the lines
    ///   ([`strings::recap_unkept`]).
    /// * **What it was told late** (M7's `sense2`; `docs/design/sensing.md`,
    ///   section 7): one sentence a report its scouts carried home, or its
    ///   commander told of a cut-off group's as the Push closed, in the order
    ///   it was told, with when it was told and, where the two read apart, when
    ///   it was seen ([`strings::reported_times`]). What was never told is not
    ///   here, and the recap does not say that something is missing.
    /// * **What it heard** (M8's `ears3`; `docs/design/sensing.md`, section 3.6):
    ///   one sentence with the first gunfire its feed told it of in the round, or
    ///   where it holds some of the round, or that this is too broad to place, and
    ///   never how much there was ([`super::heard::recap_line`]). Nothing where it was
    ///   told of none. Lifted fog takes nothing from it, so the last recap of a match
    ///   has it too.
    /// * **The tally** (S2's plan, E15): the seat's own kills, shared kills,
    ///   losses and enemy value destroyed for the match so far, as the sim's
    ///   hashed per-seat counters stood when the segment ended
    ///   ([`RecapFacts::tallies`]), never added up from the feed, whose bus
    ///   drops past its capacity. Like the settlement it is this recap's, so
    ///   it is the same in the recap, the Lull and the Push that follow, but
    ///   for one count: while the recap is open its losses leave out what fell
    ///   out of touch untold, and the Lull tells them (M7's `sense2-push`).
    /// * **The licence line**, `licences_awarded` (spec section 8: "announced
    ///   in the recap"; decisions-log item 153 (3)), under the tally's fog
    ///   rule: between rounds, what the seat was awarded at this settlement
    ///   and no other seat's; once the match has ended, every seat's award of
    ///   the whole match that still stands. The seat's own awards at this
    ///   settlement are said in the prose too ([`licence_line`]).
    /// * **The Ledger's memos**, `ledger_memos`: those issued to the calling
    ///   seat over the match so far, in the order they were issued, in a
    ///   Probation match (S3's plan, E5; [`crate::probation`]).
    /// * **Every seat's tally**, `seat_tallies`, ascending by seat, **only once
    ///   the match is decided** -- from the final recap on, where the outcome
    ///   is decided and the fog lifts -- (the owner's ruling, decisions-log item
    ///   145 (7)): between rounds a seat learns its own counts and nobody
    ///   else's. Told to a seat only, like everything in this block: the lobby
    ///   and a spectator read no seat's knowledge (AGENTS.md section 7).
    pub(super) fn get_recap(
        &self,
        subject: crate::token::Subject,
        request: &Request,
    ) -> Result<Json, Error> {
        let _ = detail::of(request)?;
        let host = self.host()?;
        if let Some(lost) = self.recap_loss() {
            return Err(Error::internal(said!(
                "the sim's event bus dropped {} events at the last segment end, its \
                 `segment_ended` among them, so there is no record of that round to recap",
                lost.dropped
            )));
        }
        let facts = self.recap_facts();
        // Every winner: the last seat standing, or whoever the final audit
        // names, read from the world by the sim's one audit function rather
        // than stored, which is what lets a shared win name all its seats
        // while the outcome keeps its one winner byte (register X-08).
        let outcome = host.runner().outcome().map(|outcome| {
            let winners: Vec<u8> = match (outcome.reason, outcome.winner) {
                (MatchEndReason::LastSeatStanding, winner) => {
                    winner.map(SeatId::raw).into_iter().collect()
                }
                _ => pharmakos_sim::audit::final_audit(host.world())
                    .winners
                    .into_iter()
                    .map(SeatId::raw)
                    .collect(),
            };
            (outcome.reason, winners)
        });
        let outcome = outcome
            .as_ref()
            .map(|(reason, winners)| (*reason, winners.as_slice()));
        let mut prose = match facts {
            Some(facts) => strings::recap(facts.round, facts.ticks, outcome),
            None => strings::no_recap(
                host.runner().round() <= 1
                    && matches!(
                        host.runner().phase(),
                        pharmakos_sim::runner::MatchPhase::Lull
                            | pharmakos_sim::runner::MatchPhase::Push
                    ),
                outcome,
            ),
        };
        let mut entries = vec![];
        if let (Some(seat), Some(facts)) = (subject.seat(), facts) {
            if facts.dropped > 0 {
                prose.push(' ');
                prose.push_str(&strings::feed_lost(facts.dropped));
            }
            if let Some(settlement) = settlement_of(facts, host.world().rules(), seat, &mut prose)?
            {
                entries.push((String::from("settlement"), settlement));
            }
            let ended = outcome.is_some();
            entries.push((
                String::from("tally"),
                own_tally(
                    facts,
                    seat,
                    (ended, self.untold_in_the_recap(seat)?),
                    self.untold_credit(seat)?,
                    &mut prose,
                )?,
            ));
            let margin = pharmakos_sim::power::PowerRules::of(host.world().rules()).revive_margin;
            let dark = facts.dark.iter().find(|dark| dark.seat == seat);
            if let Some(shortfall) = dark_lines(dark, margin, &mut prose)? {
                entries.push((String::from("shortfall"), shortfall));
            }
            failure_lines(facts, seat, &mut prose)?;
            let mut unkept = Vec::new();
            ward_lines(facts, seat, &mut prose, &mut unkept);
            sentry_lines(facts, seat, &mut prose, &mut unkept);
            blast_lines(facts, seat, &mut prose, &mut unkept);
            study_recap_lines(facts, seat, &mut prose, &mut unkept);
            tamper_recap_lines(facts, seat, &mut prose, &mut unkept);
            late_report_lines(facts, seat, &mut prose, &mut unkept);
            if let Some(line) = super::heard::recap_line(self.recap_heard.as_ref(), seat) {
                prose.push(' ');
                prose.push_str(&line);
            }
            if let Some(sentence) = strings::recap_unkept(&unkept) {
                prose.push(' ');
                prose.push_str(&sentence);
            }
            if let Some(all) = seat_tallies(host, facts)? {
                entries.push((String::from("seat_tallies"), all));
            }
            let licences = self.licences_told(seat)?;
            if let Some(awarded) = licence_line(&licences, facts, seat, ended, &mut prose)? {
                entries.push((String::from("licences_awarded"), awarded));
            }
        }
        // The Ledger's memos issued to the calling seat up to this recap's
        // settlement, each with its round where known, and the round this
        // recap settles beside them (the watch pass's W5b).
        if let Some(facts) = facts {
            if let Some(memos) = self.recap_memos(subject, facts.round)? {
                entries.push((String::from("ledger_memos"), memos));
            }
            entries.push((String::from("round"), Json::Number(facts.round.to_string())));
        }
        entries.insert(0, (String::from("prose"), Json::String(prose)));
        Ok(Json::Object(entries))
    }

    /// Every row of the licence table but one `seat` was awarded and has not been
    /// told of ([`crate::held::HeldLines::holds_award`]).
    ///
    /// # Errors
    ///
    /// As [`licence_rows`].
    pub(super) fn licences_told(&self, seat: SeatId) -> Result<Vec<LicenceHeld>, Error> {
        let mut rows = licence_rows(self.host()?.world())?;
        rows.retain(|row| row.seat != seat || !self.held.holds_award(seat, row.licence));
        Ok(rows)
    }

    /// `seat`'s place on the displayed standing: as the world stands in a Lull,
    /// and with `by_report` as the seat was last told it
    /// ([`super::standing::ToldStanding`]; decisions-log item 383 (14)).
    ///
    /// # Errors
    ///
    /// As [`displayed_place`] and [`super::standing::ToldStanding::audit`].
    fn told_place(&self, seat: SeatId, by_report: bool) -> Result<Place, Error> {
        let world = self.host()?.world();
        if !by_report {
            return displayed_place(world, seat);
        }
        let untold = self.held.untold_this_push(seat)?;
        let (line, audit) = self
            .told_standing
            .audit(world, &self.last_told, seat, untold)?;
        place_of_line(&line, &audit)
    }

    /// How many of `seat`'s losses the open recap leaves out: what fell out of
    /// touch in the Push just played and was not told, which the view and the
    /// briefing beside it still show (M7's `sense2-push`; `docs/design/sensing.md`,
    /// section 7). 0 in every other phase, where the last recap's losses are all
    /// told, and for a seat whose fog is lifted.
    ///
    /// # Errors
    ///
    /// As [`Surface::host`], and [`crate::error::Code::Internal`] for more
    /// losses than a `u32` counts.
    fn untold_in_the_recap(&self, seat: SeatId) -> Result<u32, Error> {
        let host = self.host()?;
        let phase = host.runner().phase();
        if phase != pharmakos_sim::runner::MatchPhase::Recap
            || !crate::own::told_by_report(Viewer::Seat(seat), phase, &self.fog)
        {
            return Ok(0);
        }
        let world = host.world();
        let untold = self.last_told.untold_losses(world, seat);
        u32::try_from(untold)
            .map_err(|_| Error::internal("a seat has more untold losses than a count holds"))
    }

    /// What the last recap leaves out of `seat`'s kills and of the value it
    /// destroyed: what its machines out of touch destroyed and it was not told
    /// of (M7's `sense1b3`), in every phase, since the Lull tells it nothing of
    /// an enemy either. None for a seat whose fog is lifted.
    ///
    /// # Errors
    ///
    /// As [`crate::held::HeldLines::untold_credit`].
    fn untold_credit(&self, seat: SeatId) -> Result<crate::held::Credits, Error> {
        if self.fog.unfogged(seat) {
            return Ok(crate::held::Credits::default());
        }
        self.held.untold_credit(seat)
    }

    /// The Ledger's memos issued to the calling seat up to the settlement of
    /// round `settled`, in the order they were issued (S3's plan, E5), each
    /// with the round whose Push issued it where known (the watch pass's W5b,
    /// decisions-log item 285); `None` when there are none, or for a caller
    /// that is no seat, since they are a seat's own. A memo issued after
    /// `settled` (one of the Push that follows, read before its recap) is the
    /// next recap's. A memo a save of format version 7 or older restored names
    /// no round and was issued before that save, so before any recap a
    /// resumed match settles: it is listed.
    fn recap_memos(
        &self,
        subject: crate::token::Subject,
        settled: u32,
    ) -> Result<Option<Json>, Error> {
        let Some(seat) = subject.seat() else {
            return Ok(None);
        };
        let mut memos = Vec::new();
        for issued in &self.seat_state(subject, seat)?.memos {
            let by_then = match issued.round {
                Some(round) => round <= settled,
                None => true,
            };
            if by_then {
                memos.push(issued.json(&issued.memo.text(&self.rules)?));
            }
        }
        Ok((!memos.is_empty()).then_some(Json::Array(memos)))
    }

    /// `list_beacons`: the beacons this seat may see or remembers, its own
    /// first.
    ///
    /// `&mut self` because naming another seat's beacon mints this viewer's
    /// `e_NN` for it the first time it is shown
    /// ([`crate::viewfeed::ViewFeed::beacon_name`]); nothing else is written.
    ///
    /// # Errors
    ///
    /// As [`Surface::known_beacons`], and
    /// [`crate::error::Code::InvalidArgument`] for a cursor this gateway did
    /// not issue.
    pub(super) fn list_beacons<V: Vision>(
        &mut self,
        subject: crate::token::Subject,
        held: crate::scopes::ScopeSet,
        request: &Request,
        vision: &V,
    ) -> Result<Json, Error> {
        let viewer = self.viewer_of(subject, held);
        let budget = beacon_budget(detail::of(request)?);
        let limit = limit_param(request, budget)?;
        let visible = self.known_beacons(viewer, vision)?;

        // The cursor holds a listing key ([`listing_key`]): every row whose
        // key is at or above it is still to come. It is built from the names
        // this viewer holds and never from an index over the unfiltered
        // table, which would be a number a fogged seat could subtract from
        // its page length to learn how many beacons it was not told about.
        // A key and not an index into this viewer's own listing, because a
        // remembered Stake leaves it while its place is in sight and comes
        // back when it leaves (decisions-log item 349): an index would skip or
        // repeat a row between two pages of one Push. A page ends its cursor
        // just past the last row it showed, so a row that rejoins above that
        // one is on the next page.
        let keys = visible
            .iter()
            .map(listing_key)
            .collect::<Result<Vec<u32>, Error>>()?;
        let snapshot = self.feed().snapshot();
        let start = match request.string_param("cursor")? {
            Some(text) if !text.is_empty() => {
                crate::feed::Cursor::parse(text, snapshot, crate::feed::Listing::Beacons)?.index()
            }
            _ => 0,
        };
        // Past the last row, the page is empty: every row was shown.
        let from = match keys.iter().position(|held| *held >= start) {
            Some(index) => index,
            None => keys.len(),
        };
        // `limit` is taken as asked, zero included: the doc above says a client
        // may always ask for less than its budget, and zero is less. A page of
        // none with the cursor where it was is the honest answer to it, and a
        // silent `.max(1)` would be the gateway deciding what the client meant.
        let page = visible
            .iter()
            .skip(from)
            .take(limit)
            .map(|known| self.beacon_summary(known))
            .collect::<Result<Vec<Json>, Error>>()?;
        let shown = from.saturating_add(page.len());
        let next = if shown >= keys.len() {
            String::new()
        } else {
            // A page of none leaves the cursor where it was.
            let after = if page.is_empty() {
                start
            } else {
                let last = shown
                    .checked_sub(1)
                    .and_then(|last| keys.get(last))
                    .ok_or_else(|| Error::internal("a page of rows has no last row"))?;
                last.checked_add(1).ok_or_else(|| {
                    Error::internal(said!("listing key {} has no key after it", last))
                })?
            };
            crate::feed::Cursor::at(snapshot, crate::feed::Listing::Beacons, after).render()
        };
        Ok(Json::Object(vec![
            (String::from("beacons"), Json::Array(page)),
            (String::from("next_cursor"), Json::String(next)),
        ]))
    }

    /// `get_beacon`: one beacon, if this seat may see it or remembers it.
    ///
    /// A `b_NN` names one of the caller's own beacons by its per-seat
    /// ordinal, and an `e_NN` the beacon this caller was shown under that
    /// handle (decisions-log item 127 (13); `docs/design/targeting.md`,
    /// "Names"). Nothing is minted here: a handle the caller was never shown
    /// names nothing, so a guess answers exactly as an absent beacon does.
    ///
    /// **The prose says what the summary says and nothing more** (S2's plan,
    /// E9, with decision 5): another seat's beacon in sight is its owner and
    /// its hit points, one remembered is its owner, its place and how long ago
    /// it was seen, and neither is ever its mandate; a seat's own beacon is
    /// its mandate and its hit points, which are the seat's own business.
    ///
    /// **A seat's own beacon carries its detail** from S3 (the register's X-17,
    /// for S3-01's Visit & change rows; [`beacon_detail`]): its writ, each
    /// setting its writ holds with what may be written there, and a Build
    /// beacon's targets in the order the Quartermaster reads them. One told at
    /// its last report carries none of it, nor does its prose say how it is
    /// now ([`Seen::OwnReported`]). One that names a Stake whose fall the seat
    /// was not told names it still, on its protect list and in its cables
    /// ([`crate::own::LastTold::fallen_lays_of`]). Another
    /// seat's beacon carries none of it, under every fog policy (decision 5).
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::NotFound`] for a name that names no beacon this
    /// caller may see or remembers, and as [`Surface::known_beacon`].
    pub(super) fn get_beacon<V: Vision>(
        &mut self,
        subject: crate::token::Subject,
        held: crate::scopes::ScopeSet,
        request: &Request,
        vision: &V,
    ) -> Result<Json, Error> {
        let _ = detail::of(request)?;
        let wanted = request
            .string_param("beacon_id")?
            .ok_or_else(|| Error::invalid("`beacon_id` names a beacon, as in `b_04`"))?;
        let Some(name) = pharmakos_sim::tables::parse_beacon_name(wanted) else {
            return Err(Error::not_found(said!(
                "`{}` is not a beacon id",
                pharmakos_proto::json::grammar::quoted(wanted)
            )));
        };
        let viewer = self.viewer_of(subject, held);
        // NOT_FOUND, deliberately, and the same refusal for every way a name
        // can name nothing: "a named beacon does not exist, or is not yours"
        // is one answer in the closed set, and two answers would let a seat
        // map the enemy's beacons by asking for every id.
        let absent = || {
            Error::not_found(said!(
                "no beacon `{}` here",
                pharmakos_proto::json::grammar::quoted(wanted)
            ))
        };
        let id = match name {
            pharmakos_sim::tables::BeaconName::Own(ordinal) => {
                let world = self.host()?.world();
                match self.views.beacon_row(viewer, world, wanted) {
                    Some(row) => world.beacons().ids().get(row).copied().ok_or_else(|| {
                        Error::internal(said!("the beacon table has no id in row {}", row))
                    })?,
                    // One whose row is gone, its fall untold.
                    None => self
                        .own_fallen(viewer)?
                        .into_iter()
                        .find_map(|(id, _, _, seen)| match seen {
                            Seen::OwnReported { ordinal: held, .. } if held == ordinal => Some(id),
                            _ => None,
                        })
                        .ok_or_else(absent)?,
                }
            }
            // By the handle's canonical spelling, so `e_7` and `e_07` name
            // the one beacon, as `parse_beacon_name` reads them.
            pharmakos_sim::tables::BeaconName::Foreign(number) => self
                .views
                .foreign_beacon_id(viewer, &pharmakos_sim::tables::foreign_beacon_name(number))
                .ok_or_else(absent)?,
        };
        let known = self.known_beacon(viewer, vision, id)?.ok_or_else(absent)?;
        let summary = self.beacon_summary(&known)?;
        let mut detail = Vec::new();
        let prose = match known.seen {
            Seen::Own { row } => {
                let host = self.host()?;
                let world = host.world();
                let last_told =
                    crate::own::told_by_report(viewer, host.runner().phase(), &self.fog)
                        .then_some(&self.last_told);
                let mandate = view::mandate_from_id(
                    world
                        .beacons()
                        .mandates()
                        .get(row)
                        .copied()
                        .ok_or_else(|| {
                            Error::internal(said!("the beacon table has no mandate in row {}", row))
                        })?,
                )?;
                detail = beacon_detail(world, row, mandate, last_told)?;
                let hp = self.beacon_hit_points(row, id)?;
                strings::own_beacon(&known.name, view::mandate_name(mandate), hp.0)
            }
            Seen::OwnReported { age_ms, .. } => {
                strings::own_beacon_reported(&known.name, known.at, age_ms)
            }
            Seen::Live { row, told } => {
                let hp = self.beacon_hit_points(row, id)?;
                with_word(
                    strings::foreign_beacon_in_sight(&known.name, known.owner, hp),
                    told,
                )
            }
            Seen::Remembered { told } => with_word(
                strings::foreign_beacon_remembered(
                    &known.name,
                    known.owner,
                    known.at,
                    told.seen_ms,
                    told.told_later(),
                ),
                told,
            ),
        };
        let mut entries = vec![
            (String::from("summary"), summary),
            (String::from("prose"), Json::String(prose)),
        ];
        entries.extend(detail);
        Ok(Json::Object(entries))
    }

    /// `get_map_summary`: the extent, the seed, and every vent and seam.
    ///
    /// The extent and the seed are "part of the match, not a secret"
    /// (`gateway.proto`), so neither is fog-filtered. **The seed is not told to
    /// a seat** from S3 (decisions-log item 127 (13); S3's plan, E18): a seat's
    /// token is answered with no `match_seed` and prose that names none, the
    /// built-in operator's in-process seat tokens included (AGENTS.md section 3
    /// rule 3: the operator is not privileged), while the lobby's and a
    /// spectator's keep it. A courtesy, not a secret kept: the generated map is
    /// still served whole (item 107 (1)), and a local agent can read the seed
    /// from the private match cache's `match.json`. The feature list is: `live`
    /// is as the seat was last told (`World::known_to`; items 361 (6) and
    /// 388 (3)), `covered` is by its own spheres, outside a Lull as it was last
    /// told of them, and `travel_ms` and `reachable` are told only in a Lull,
    /// over the ground the seat knows, and withheld in every other phase (S3's
    /// `mapw`). A caller that is no seat reads `live` as the world stands. The
    /// terrain summary stays `reserved` (item 130 (3) (b)).
    ///
    /// Each feature's id, kind, grade and anchor are a pure function of the
    /// match's inputs; `covered`, `travel_ms` and `reachable` are the asking
    /// **seat's** own (its own spheres, its own commander), so a caller that
    /// is no seat -- `admin`, a spectator -- is told the first six fields and
    /// none of the three, which would be about nobody
    /// ([`Surface::map_features`]). A seat is told `travel_ms` and
    /// `reachable` only in a Lull, and neither in any other phase (S3's
    /// `mapw`).
    pub(super) fn get_map_summary(
        &self,
        subject: crate::token::Subject,
        request: &Request,
    ) -> Result<Json, Error> {
        let _ = detail::of(request)?;
        let host = self.host()?;
        let size = host.world().voxels().size();
        // `None` for a seat's token (E18); the field is then left out, at
        // proto3's default, rather than written empty.
        let seed = subject
            .seat()
            .is_none()
            .then(|| view::seed_text(host.world().match_seed()));
        let seats = host.world().seats().len();
        let [x, y, z] = size;
        let axis = |length: u32| Json::Number(length.to_string());
        let features = self.map_features(subject.seat())?;
        let mut entries = vec![
            (
                String::from("size"),
                Json::Object(vec![
                    (String::from("x"), axis(x)),
                    (String::from("y"), axis(y)),
                    (String::from("z"), axis(z)),
                ]),
            ),
            (
                String::from("prose"),
                Json::String(strings::map_summary(size, seed.as_deref(), seats)),
            ),
        ];
        if let Some(seed) = seed {
            entries.push((String::from("match_seed"), Json::String(seed)));
        }
        entries.push((String::from("features"), Json::Array(features)));
        Ok(Json::Object(entries))
    }

    /// `get_map_summary.features`: every vent and seam, in feature id order,
    /// each a `gp.api.v1.MapFeature`.
    ///
    /// For a seat, `covered` is whether one of its own living beacons' spheres
    /// holds the feature (the opposite of a pick's `UNCOVERED`); in a Push and
    /// its recap, of the beacons and the spheres as the seat was last told of
    /// them ([`crate::own::LastTold::covers`]). **In a Lull
    /// only**, `travel_ms` and `reachable` are the walk the router serves its
    /// commander, over the frozen planning world as the seat knows its ground,
    /// from where it stands to the column "nearest" measures to, priced by the sim's own
    /// [`pharmakos_sim::targeting::Ranker`]
    /// ([`pharmakos_sim::pathing::estimate::walk_cost`]; [`crate::targeting`]):
    /// the measure `resolve_refs` binds by and `estimate_route` answers in,
    /// both of which are Lull-only too (S3's `p3fix`). A commander that is not
    /// standing anywhere (dead) reaches nothing, and the answer says so. In
    /// every other phase both members are withheld and nothing is priced (see
    /// below). Nothing is stepped.
    ///
    /// **Travel is told only in a Lull** (the owner's ruling of 2026-11-21,
    /// "Omit them in a Push", taken by S3's `mapw` to every phase that is not
    /// a Lull, as [`Surface::estimate_route`]'s door is): in a Push the hosted
    /// world is the live one, and a recap's is the Push's end state, so a
    /// time there would tell the seat about what it cannot see. Outside a Lull both members are left out of every feature
    /// (`gp.api.v1.MapFeature`'s third state, "withheld") and no walk is
    /// priced at all.
    ///
    /// The walks are priced in the match's planning scratch
    /// ([`crate::host::Host::planning_scratch`]), borrowed only when there is
    /// a walk to price, so the sim's own walk tally there
    /// ([`crate::host::Host::planning_walks`]) says whether a call priced any
    /// (`surface::tests::outside_a_lull_the_map_summary_prices_no_walk`).
    pub(super) fn map_features(&self, seat: Option<SeatId>) -> Result<Vec<Json>, Error> {
        let host = self.host()?;
        let world = host.world();
        // What the seat knows, for a caller that is one: its features, its
        // heights and its ways are all read off it.
        let known = seat.map(|seat| world.known_to(seat));
        let tally = pharmakos_sim::seams::UnitTally::new();
        let ground = match &known {
            Some(known) => Some(crate::targeting::lend(world, known, &tally)?),
            None => None,
        };
        // E7: rule: a caller that is no seat is told the map as it stands
        let land = ground.map_or_else(|| world.land(), |ground| ground.land);
        let reads = crate::targeting::reads_of(&land, seat);
        // The seat, where it is told its own things by their last reports.
        let by_report = seat.filter(|seat| {
            let phase = host.runner().phase();
            crate::own::told_by_report(Viewer::Seat(*seat), phase, &self.fog)
        });
        // `None` for a caller that is no seat, which is told none of the
        // seat's own members.
        let travel: Option<Travel> = match (seat, &ground) {
            (None, _) | (_, None) => None,
            (Some(_), Some(_)) if !self.time.planning_open() => Some(Travel::Withheld),
            (Some(seat), Some(ground)) => Some(Travel::Priced(
                match crate::targeting::commander_point(world, seat) {
                    Some(commander) => {
                        let mut scratch = host.planning_scratch(seat)?;
                        crate::targeting::ranked(
                            ground,
                            &mut scratch,
                            pharmakos_sim::targeting::column_of(commander),
                            |_| true,
                        )?
                    }
                    None => Vec::new(),
                },
            )),
        };
        reads
            .iter()
            .map(|read| {
                let mut entries = vec![
                    (String::from("feature_id"), Json::String(read.name.clone())),
                    (
                        String::from("kind"),
                        Json::String(feature_kind_wire(read.kind)),
                    ),
                    (String::from("grade"), Json::String(grade_wire(read.grade))),
                    (String::from("x"), Json::Number(read.x.to_string())),
                    (String::from("y"), Json::Number(read.y.to_string())),
                    (String::from("live"), Json::Bool(read.live)),
                ];
                let Some(travel) = &travel else {
                    return Ok(Json::Object(entries));
                };
                entries.push((
                    String::from("covered"),
                    Json::Bool(match by_report {
                        None => read.covered_by.is_some(),
                        Some(seat) => land
                            .anchor_point(read.index)
                            .is_some_and(|at| self.last_told.covers(world, seat, at)),
                    }),
                ));
                if let Travel::Priced(walks) = travel {
                    let reached = match walks.iter().find(|(index, _)| *index == read.index) {
                        // A commander with no speed walks nowhere, so the
                        // feature is not reached.
                        Some((_, walk)) => crate::targeting::travel_ms(world, *walk)?,
                        None => None,
                    };
                    // `travel_ms` only beside `reachable: true`, as
                    // `resolve_refs` writes it (decisions-log item 133 (3)
                    // (i)): a 0 beside an unreachable feature would read as
                    // a feature at the commander's feet.
                    if let Some(reached) = reached {
                        entries.push((
                            String::from("travel_ms"),
                            Json::Number(reached.raw().to_string()),
                        ));
                    }
                    entries.push((String::from("reachable"), Json::Bool(reached.is_some())));
                }
                Ok(Json::Object(entries))
            })
            .collect()
    }

    /// `get_economy_forecast`: the seat's own `$` and kW as they stand, what
    /// its sealed orders commit it to spend, and what-ifs.
    ///
    /// # The four present-state figures
    ///
    /// Decisions-log item 111, decision C7, a departure from item 105 (2)
    /// taken in the open: `treasury_now`, `supply_kw_now`, `draw_kw_now` and
    /// `headroom_kw_now` are what the sim already reads out
    /// (`SeatTable::treasuries`, `supplies` and `draws`), **not** a projection.
    /// They are the seat's **own**, as the world stands: the frozen planning
    /// world in a Lull or a recap, the live one in a Push — the world is not
    /// stepped in a Lull or a recap, so the hosted world *is* the frozen one
    /// then. Later answers land in new fields and never redefine these
    /// (`gateway.proto`). A subject that is not a seat has no economy and is
    /// refused, as it is refused a briefing; another seat's economy is on no
    /// wire at all.
    ///
    /// The live answer in a Push stays, as the owner ruled for S1
    /// (decisions-log item 128, S1's plan, decision 12; the register's
    /// S1-12): a seat's own economy is its own knowledge, which spec section 3
    /// allows it live.
    ///
    /// Whole `$` and whole kW, `int32` on the wire like the `Treasury` and
    /// `KwHeadroom` predicates a playbook compares them against. A figure past
    /// `int32` -- a treasury of two billion `$`, which no match reaches -- is
    /// refused as [`crate::error::Code::Internal`] rather than saturated: a
    /// saturated figure is a wrong answer told as a right one.
    ///
    /// # What decision 12 adds in S1 (the register's S1-46)
    ///
    /// * **`committed_dollars`**, in a Lull: the `$` this round's seal orders,
    ///   by the verifier's own projection
    ///   ([`pharmakos_verifier::projection::project`], spec section 11's "`$`
    ///   and kW projection (Quartermaster arithmetic)") -- the figure `W0602`
    ///   compares with the treasury, summed over everything the route may
    ///   order: the **upper bound** of the seal's unpaid orders, not an exact
    ///   figure, because a step that may order something is counted in full
    ///   (each cable once a route, nothing when the seat was told it is
    ///   whole and its whole run otherwise; decisions-log item 291).
    ///   In a Lull none of it has been paid, so "not yet paid" holds of all
    ///   of it; 0 when the seat has sealed nothing this round, which commits
    ///   nothing. A seal always prices, because `submit_plan` refuses one
    ///   that does not ([`Surface::seal_commitment_of`]). **Outside a Lull it
    ///   is left out:** a Push pays its seal as it goes, and how much of it is
    ///   still unpaid is the interpreter's to know, which this method does not
    ///   read.
    /// * **`bmi_next_dollars`**, in every phase: the BMI at the band the seat
    ///   holds now (`gateway.proto`'s words) -- the sim's `economy::bmi_for`
    ///   at the sim's `economy::ladder_place` over every living seat's held
    ///   value ([`bmi_next`]): as the world stands in a Lull, and outside one as
    ///   the seat was last told it, since its band is a rank (decisions-log item
    ///   383 (14); [`super::standing::ToldStanding::ladder`]). It is a prediction, not
    ///   what the next settlement will pay: held value counts a structure
    ///   still going up at what it is worth so far, so spending in a Push can
    ///   move the seat's rank before the Ledger reads the ladder. Left
    ///   out for a seat that is out of the match, which is off the ladder and
    ///   is paid no BMI, and once the match has ended, when no settlement is
    ///   next.
    ///
    /// # What-ifs
    ///
    /// `gp.api.v1.WhatIf` still reserves 1 to 15, so a what-if that names
    /// anything is refused, and the count is bounded by the detail budget.
    ///
    /// What is left of S1-46 is the what-if vocabulary and its answers, the
    /// projected income and the projection (S1's plan, decision 12;
    /// decisions-log item 130 (3) (b); the register's S1-46).
    ///
    /// PLACEHOLDER: the what-if vocabulary and answers, projected income and projection (S1-46) — owner, S6, with the segment clock (S3's plan, register row S1-46)
    pub(super) fn get_economy_forecast(
        &self,
        subject: crate::token::Subject,
        request: &Request,
    ) -> Result<Json, Error> {
        let budget = what_if_budget(detail::of(request)?);
        let seat = Surface::seat_of(subject, "an economy")?;
        let host = self.host()?;
        if let Some(Json::Array(what_ifs)) = request.param("what_ifs") {
            if what_ifs.len() > budget {
                return Err(Error::invalid(said!(
                    "this detail budget answers {} what-ifs and {} were asked",
                    budget,
                    what_ifs.len()
                )));
            }
            for (index, what_if) in what_ifs.iter().enumerate() {
                match what_if {
                    Json::Object(entries) if entries.is_empty() => {}
                    _ => {
                        return Err(Error::invalid(said!(
                            "what-if {} names something: the what-if vocabulary is \
                             `gp.api.v1.WhatIf`, which has no fields in this build",
                            index
                        )));
                    }
                }
            }
        } else if request.param("what_ifs").is_some() {
            return Err(Error::invalid("`what_ifs` is an array"));
        }

        let economy = self.seat_economy(seat)?;
        let pharmakos_sim::knowledge::SeatEconomy {
            treasury,
            supply,
            draw,
        } = economy;
        let headroom = i64::from(supply.raw())
            .checked_sub(i64::from(draw.raw()))
            .ok_or_else(|| Error::internal("a seat's headroom does not fit a kW figure"))?;
        let mut entries = vec![
            (
                String::from("treasury_now"),
                wire_number(treasury.raw(), "treasury")?,
            ),
            (
                String::from("supply_kw_now"),
                wire_number(i64::from(supply.raw()), "supply")?,
            ),
            (
                String::from("draw_kw_now"),
                wire_number(i64::from(draw.raw()), "draw")?,
            ),
            (
                String::from("headroom_kw_now"),
                wire_number(headroom, "headroom")?,
            ),
        ];
        let next = if host.runner().outcome().is_some() {
            // An ended match settles nothing more.
            None
        } else {
            let world = host.world();
            let by_report =
                crate::own::told_by_report(Viewer::Seat(seat), host.runner().phase(), &self.fog);
            let ladder = if by_report {
                let untold = self.held.untold_this_push(seat)?;
                self.told_standing
                    .ladder(world, &self.last_told, seat, untold)?
            } else {
                crate::surface::held_values(world)
            };
            bmi_next(world, ladder, seat)?
        };
        if let Some(bmi_next) = next {
            entries.push((
                String::from("bmi_next_dollars"),
                wire_number(bmi_next.raw(), "next BMI")?,
            ));
        }
        if host.runner().phase() == pharmakos_sim::runner::MatchPhase::Lull {
            let committed = self.committed_dollars(subject, seat)?;
            entries.push((
                String::from("committed_dollars"),
                Json::Number(committed.to_string()),
            ));
        }
        Ok(Json::Object(entries))
    }

    /// The `$` this round's seal orders, by the verifier's projection over it
    /// ([`Surface::get_economy_forecast`] says why), or 0 when the seat has
    /// sealed nothing this round.
    ///
    /// # Errors
    ///
    /// As [`Surface::seat_state`]. A seal always carries its price: every
    /// maker of one prices it ([`Surface::seal_commitment_of`]) and refuses one
    /// that does not.
    fn committed_dollars(
        &self,
        subject: crate::token::Subject,
        seat: SeatId,
    ) -> Result<i32, Error> {
        let round = self.host()?.runner().round();
        let Some(sealed) = self
            .seat_state(subject, seat)?
            .sealed
            .as_ref()
            .filter(|sealed| sealed.round() == round)
        else {
            return Ok(0);
        };
        // Priced once, by the seal's maker, from the decode it sealed (S3's
        // `fpstream`, part 2, fix pass 2): the spend is a function of the
        // text, the rules table and the seat's frozen snapshot of its own
        // Stakes and cables (`projection::project`'s `spend`, over
        // `Surface::price_view`; decisions-log item 291), which a Lull does
        // not change, and this reads no text. A seal always carries it.
        Ok(sealed.committed_dollars())
    }

    /// The seat's own economy, as the hosted world has it: what the forecast
    /// reads, and what a seal is priced against.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::NotFound`] for a seat this match does not have,
    /// and [`crate::error::Code::Internal`] when the seat table has no
    /// treasury, supply or draw for it -- the table's columns are one length
    /// by construction.
    pub(super) fn seat_economy(
        &self,
        seat: SeatId,
    ) -> Result<pharmakos_sim::knowledge::SeatEconomy, Error> {
        let seats = self.host()?.world().seats();
        let row = seats
            .seats()
            .iter()
            .position(|held| *held == seat.raw())
            .ok_or_else(|| Error::not_found(said!("this match has no seat {}", seat.raw())))?;
        let column = |name: &str| {
            Error::internal(said!(
                "the seat table has no {} row",
                pharmakos_proto::json::grammar::quoted(name)
            ))
        };
        Ok(pharmakos_sim::knowledge::SeatEconomy {
            treasury: seats
                .treasuries()
                .get(row)
                .copied()
                .ok_or_else(|| column("treasury"))?,
            supply: seats
                .supplies()
                .get(row)
                .copied()
                .ok_or_else(|| column("supply"))?,
            draw: seats
                .draws()
                .get(row)
                .copied()
                .ok_or_else(|| column("draw"))?,
        })
    }

    /// What a seal of `playbook` by `seat` commits, in whole `$`, by the
    /// verifier's projection over the seat's frozen snapshot as the hosted
    /// world has it ([`Surface::price_view`]: its economy, its own Stakes and
    /// its own cables, each with whether it was told whole; decisions-log
    /// item 291): the figure the forecast's `committed_dollars`
    /// answers. Every maker of one seal runs in a Lull or before the Push's
    /// first tick, or restores the Lull's world first, so all of them read one
    /// snapshot and carry one figure. It reads
    /// the canonical form a seal's maker decoded (S3's `vfyq2`, fix pass 1,
    /// item 3), and the maker carries the figure on the seal, so the forecast
    /// reads no text (S3's `fpstream`, part 2, fix pass 2).
    ///
    /// The one place a seal is priced, so the makers in `surface/sealed.rs`
    /// (`submit_plan`'s, an advised safe playbook's, the fallback's, a
    /// resume's and the harness's) cannot price it two ways. Two things make
    /// a playbook not price: its spend or draw leaving the sim's `$` and kW
    /// types ([`pharmakos_verifier::projection::ProjectionError::Overflow`]),
    /// and a spend that fits `$` but is past the wire's `int32`. Both are
    /// [`Unpriced::Playbook`], which the door refuses rather than seal a
    /// playbook whose own forecast could not answer. From S2 the verifier
    /// refuses both before a report qualifies (`E0603`, S2-14), so no
    /// qualifying playbook reaches the refusal; the door stays as defence in
    /// depth (decisions-log item 136 (5) (d)), and
    /// `the_seal_commitment_door_refuses_an_unpriced_seal` keeps it from
    /// rotting unseen.
    ///
    /// # Errors
    ///
    /// [`Unpriced::Playbook`] for a playbook the projection or the wire cannot
    /// carry, and [`Unpriced::Gateway`] for the rest: a rules table that does
    /// not price, a seat table missing a column.
    pub(super) fn seal_commitment_of(
        &self,
        seat: SeatId,
        playbook: &pharmakos_proto::gp::v1::Playbook,
    ) -> Result<i32, Unpriced> {
        let view = self.price_view(seat).map_err(Unpriced::Gateway)?;
        let rules = self.host().map_err(Unpriced::Gateway)?.rules();
        let prices = pharmakos_verifier::projection::Prices::from_rules(rules).map_err(|gap| {
            Unpriced::Gateway(Error::internal(said!(
                "the rules table does not price: {}",
                pharmakos_proto::json::grammar::Said::engine_error(&gap)
            )))
        })?;
        let projection = pharmakos_verifier::projection::project(playbook, &view, &prices)
            .map_err(|why| Unpriced::Playbook(pharmakos_plan_core::Error::from(why).said()))?;
        let spend = projection.spend.raw();
        i32::try_from(spend).map_err(|_| {
            Unpriced::Playbook(said!(
                "it orders up to $ {}, past the `int32` the forecast's `committed_dollars` carries",
                spend
            ))
        })
    }

    /// `estimate_route`: item 61's travel estimate, exposed.
    ///
    /// Each leg is the walk the router serves, near or far, with the
    /// allowance per extra route (lane `p3fix`;
    /// [`pharmakos_sim::pathing::estimate::walk_ticks`]) -- it never steps,
    /// never forks -- through the adapter item 100 (1) puts in this crate,
    /// over the graph of the ground the asking seat knows
    /// (`docs/design/sensing.md`, section 5). Never optimistic over that
    /// ground from the tick the route is served (the owner's reading of item
    /// 57, 2026-11-21), and a fogged leg comes back flagged, its text a bound
    /// ("at most") rather than an ETA (item 57).
    ///
    /// **Only in a Lull** (the owner's answer of 2026-11-21: "Refuse in a
    /// Push"): every other phase -- a Push, a recap, the lobby, an ended
    /// match -- answers `PHASE_CLOSED` before anything is parsed, as the
    /// planning door closes the `plan`-scoped methods. The method stays
    /// `observe`-scoped; the gate is its own. In a Push the hosted world is
    /// the live one and the snapshot its beacon legs read is the frozen one,
    /// so an answer would mix two worlds; outside the Lull there is nothing
    /// to plan.
    ///
    /// From S3 each leg that reaches, and the whole route when every leg
    /// does, carries `travel_text`, the figure as the player reads it (the
    /// register's S3-18, items 57 and 61): plan-core's rendering, rounded up to
    /// a whole second and labelled "at most" when it is a bound
    /// ([`pharmakos_plan_core::travel`]), so the editor draws it and does no
    /// time maths.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a travel time the rendering
    /// refuses (one past what a game millisecond count holds), never drawn as
    /// a clamped figure; and the refusals of the waypoints' reads.
    pub(super) fn estimate_route(
        &self,
        subject: crate::token::Subject,
        request: &Request,
    ) -> Result<Json, Error> {
        if !self.time.planning_open() {
            return Err(Error::phase_closed(said!(
                "`estimate_route` prices a route over the frozen planning world, which is open \
                 only in a Lull: ask in a Lull"
            )));
        }
        let seat = Surface::seat_of(subject, "a route to estimate")?;
        let Some(Json::Array(waypoints)) = request.param("waypoints") else {
            return Err(Error::invalid(
                "`waypoints` is an array of two or more `gp.v1.Location`s",
            ));
        };
        if waypoints.len() < 2 {
            return Err(Error::invalid(said!(
                "a route has two or more waypoints and this has {}",
                waypoints.len()
            )));
        }
        // Before a single search runs: see [`MAX_WAYPOINTS`].
        if waypoints.len() > MAX_WAYPOINTS {
            return Err(Error::invalid(said!(
                "a route names at most {} waypoints and this names {}",
                MAX_WAYPOINTS,
                waypoints.len()
            )));
        }
        let mut places: Vec<Voxel> = Vec::with_capacity(waypoints.len());
        for (index, waypoint) in waypoints.iter().enumerate() {
            let from = places.last().copied();
            places.push(self.place_of(seat, waypoint, index, from)?);
        }

        let host = self.host()?;
        let routes = host.routes(seat)?;
        let route = pharmakos_plan_core::travel::Route::estimate(&places, &routes);
        // A fault in a query is raised, never drawn as an unreachable leg
        // (`crate::routes`, "A fault is raised").
        routes.take_fault()?;
        let refused = |error: pharmakos_plan_core::travel::TravelError| {
            Error::internal(said!(
                "the route's travel has no rendering: {}",
                pharmakos_proto::json::grammar::Said::engine_error(&error)
            ))
        };
        let legs: Vec<Json> = route
            .legs
            .iter()
            .map(leg_json)
            .collect::<Result<Vec<Json>, Error>>()?;
        let mut entries = vec![(
            String::from("reachable"),
            Json::Bool(!route.is_unreachable()),
        )];
        // The total only for a route every leg of which reaches, as a leg's
        // own `ms` is written; and its text beside it, empty -- left out --
        // when the route does not reach.
        let total = route.total().map_err(refused)?;
        if let Some(total) = total {
            entries.push((String::from("ms"), Json::Number(total.raw().to_string())));
        }
        entries.push((String::from("legs"), Json::Array(legs)));
        if total.is_some() {
            entries.push((
                String::from("travel_text"),
                Json::String(route.render().map_err(refused)?),
            ));
        }
        Ok(Json::Object(entries))
    }

    /// One `gp.v1.Location` as the voxel it names.
    ///
    /// Three of the oneof's arms exist and all three are answered: a literal
    /// voxel; a `beacon_anchor`, fixed (`b_NN`) or a **selector** (`nearest`,
    /// `weakest`, `safest`); and the `safest` shorthand. A beacon is resolved
    /// over the **frozen planning snapshot** by the sim's own selector
    /// catalogue (`pharmakos_sim::interpreter::resolve_beacon_in`), which is
    /// the answer a decision taken on that world would give: the same own
    /// living beacons, the same ranking, the same tie to the lowest id. It
    /// used to send every ranked leg to the seat's first beacon, so a
    /// `nearest` leg was estimated to a beacon the commander would never walk
    /// to (S1's plan, the `fixs` lane). A selector the interpreter refuses at
    /// this stage (`most_threatened`, an enemy or tag filter) is refused here
    /// with the interpreter's own reason, and one that resolves to nothing is
    /// `NOT_FOUND`, as it would be a step failure at run time. Nothing is
    /// stepped: a selector ranks what the snapshot already holds.
    ///
    /// An `e_NN`, another seat's beacon, is where this seat last saw it
    /// ([`Surface::remembered_stake`]).
    ///
    /// `from` is the waypoint before this one, already resolved: a `nearest`
    /// leg ranks from there, because at run time the selector resolves when
    /// its step starts, with the commander at the end of the leg before. The
    /// first waypoint has none and ranks from where the snapshot's commander
    /// stands.
    ///
    /// A fourth arm since S1's targeting: **`covering`**, which a
    /// `place_beacon` writes in its `at` (`docs/design/targeting.md`,
    /// "Surfaces": "`estimate_route` accepts `covering` and returns the
    /// site"). It answers the **site** the beacon would stand on -- the
    /// column the sim's own [`pharmakos_sim::targeting::cover`] chooses,
    /// ranked from `from` (or from the commander, for the first waypoint) as
    /// the step would rank from the commander when it starts -- standing on
    /// the ground, so the leg's `to` is that site and Easy keeps no second
    /// site algorithm (the register's S1-20). A reference that covers
    /// nothing is `NOT_FOUND` naming the step failure it would be
    /// (`no_target`, `illegal_site`): hidden, absent and someone else's are
    /// one answer. `on` is a Build target's anchor and never a place to walk
    /// to, so it is refused as any other non-place is. A `covering` or
    /// `toward` waypoint searches in the match's planning scratch
    /// ([`crate::host::Host::planning_scratch`]), lent for that waypoint
    /// alone.
    fn place_of(
        &self,
        seat: SeatId,
        waypoint: &Json,
        index: usize,
        from: Option<Voxel>,
    ) -> Result<Voxel, Error> {
        use pharmakos_sim::interpreter::{BeaconSpec, resolve_beacon_in};
        let at = format!("waypoint {index}");
        if let Some(voxel) = waypoint.get("voxel") {
            return read_voxel(voxel, &at);
        }
        if let Some(reference) = waypoint.get("covering") {
            return self.covering_site(seat, reference, &at, from);
        }
        if let Some(toward) = waypoint.get("toward") {
            return self.toward_site(seat, toward, &at, from);
        }
        let host = self.host()?;
        let spec = if let Some(reference) = waypoint.get("beacon_anchor") {
            let reference: pharmakos_proto::gp::v1::BeaconRef =
                pharmakos_proto::json::decode_json(reference).map_err(|error| {
                    Error::invalid(said!(
                        "{}: `beacon_anchor` is a `gp.v1.BeaconRef`: {}",
                        pharmakos_proto::json::grammar::quoted_pointer(&at),
                        error.said()
                    ))
                })?;
            crate::surface::plan_words::beacon_spec(&reference, host.rules()).map_err(
                |refusal| {
                    Error::invalid(said!(
                        "{}: {}",
                        pharmakos_proto::json::grammar::quoted_pointer(&at),
                        refusal
                    ))
                },
            )?
        } else if waypoint.get("safest").is_some() {
            BeaconSpec::Safest
        } else {
            return Err(Error::invalid(said!(
                "{} names no place: a waypoint is a `voxel`, a `beacon_anchor`, `safest` or \
                 `covering`",
                pharmakos_proto::json::grammar::quoted_pointer(&at)
            )));
        };
        let snapshot = host.runner().frozen().snapshot();
        if let BeaconSpec::Foreign(handle) = spec {
            return self.remembered_stake(seat, handle, &at);
        }
        let origin = match from {
            Some(voxel) => Some(fx_point(voxel, &at)?),
            None => None,
        };
        let world = host.world();
        let graph = world
            .graph(seat)
            .ok_or_else(|| Error::internal(said!("seat {} knows no ground", seat.raw())))?;
        let beacon = {
            let mut scratch = host.planning_scratch(seat)?;
            let ground = (&graph, &mut *scratch);
            resolve_beacon_in(snapshot, host.rules(), world, seat, spec, origin, ground)
                .map_err(crate::targeting::unserved)?
        };
        let Some(beacon) = beacon else {
            let shown = pharmakos_proto::json::grammar::quoted_pointer(&at);
            return Err(Error::not_found(match spec {
                BeaconSpec::Own(ordinal) => said!(
                    "{} names `{}`, which this seat has not",
                    shown,
                    pharmakos_proto::json::grammar::quoted(
                        &pharmakos_sim::tables::own_beacon_name(ordinal)
                    )
                ),
                _ => said!(
                    "{} is a beacon of this seat's, and none answers its selector",
                    shown
                ),
            }));
        };
        // The resolved beacon's row, read through its id (S2's plan, E1): the
        // snapshot's id column at that row must hold the same id, and the row
        // must not be free.
        let row = beacon
            .row()
            .ok()
            .map(pharmakos_sim::ids::Row::index)
            .filter(|row| {
                snapshot.beacon_id.get(*row) == Some(&beacon.raw())
                    && snapshot.beacon_free.get(*row) == Some(&0)
            })
            .ok_or_else(|| {
                Error::internal(said!(
                    "{}: the resolved beacon has no row",
                    pharmakos_proto::json::grammar::quoted_pointer(&at)
                ))
            })?;
        let axis = |offset: usize| {
            row.checked_mul(3)
                .and_then(|base| base.checked_add(offset))
                .and_then(|slot| snapshot.beacon_pos.get(slot).copied())
                .map(pharmakos_sim::math::fixed::Fx::from_raw)
        };
        match (axis(0), axis(1), axis(2)) {
            (Some(x), Some(y), Some(z)) => Ok(view::voxel_of([x, y, z])),
            _ => Err(Error::internal(said!(
                "{}: the resolved beacon has no anchor",
                pharmakos_proto::json::grammar::quoted_pointer(&at)
            ))),
        }
    }

    /// Another seat's beacon as a waypoint, where this seat last saw it: the
    /// walk of a visit that tampers there (M6's `tamp0`).
    ///
    /// Read off the sightings the Ledger checks the playbook against
    /// ([`Surface::verifier_sightings`]) and never off the beacon's row, so a
    /// beacon that has fallen out of the seat's sight answers as one still
    /// standing does. A handle this seat was never shown, and one it holds no
    /// sighting of, are one answer. Every sighting, a Stake the seat sees is
    /// gone included, as the Ledger reads it: `list_beacons` and `get_beacon`
    /// tell fewer ([`Surface::remembered_stakes`]), but the walk to a handle a
    /// playbook names is priced as the Ledger checks it (decisions-log item
    /// 349 (2)), so this is not to be aligned with them.
    fn remembered_stake(&self, seat: SeatId, handle: u32, at: &str) -> Result<Voxel, Error> {
        let name = pharmakos_sim::tables::foreign_beacon_name(handle);
        self.verifier_sightings(seat)?
            .into_iter()
            .map(|look| look.sighting)
            .find(|sighting| {
                matches!(&sighting.what, pharmakos_verifier::Sighted::Beacon(held) if *held == name)
            })
            .map(|sighting| sighting.at)
            .ok_or_else(|| {
                Error::not_found(said!(
                    "{} names `{}`, which this seat has not seen",
                    pharmakos_proto::json::grammar::quoted_pointer(at),
                    pharmakos_proto::json::grammar::quoted(&name)
                ))
            })
    }

    /// A `covering` waypoint's site: where the beacon would stand, as the sim
    /// chooses it ([`Surface::place_of`] says why this is here).
    ///
    /// The site is read off the hosted world, the beacons' spheres and the
    /// commander included, and the route's beacon and `safest` legs are read
    /// off the frozen snapshot; the two are the same world in a Lull, which
    /// is the only phase [`Surface::estimate_route`] answers in, so no
    /// answer mixes two worlds.
    fn covering_site(
        &self,
        seat: SeatId,
        reference: &Json,
        at: &str,
        from: Option<Voxel>,
    ) -> Result<Voxel, Error> {
        use crate::targeting::Site;
        let reference: pharmakos_proto::gp::v1::FeatureRef =
            pharmakos_proto::json::decode_json(reference).map_err(|error| {
                Error::invalid(said!(
                    "{}: `covering` is a `gp.v1.FeatureRef`: {}",
                    pharmakos_proto::json::grammar::quoted_pointer(at),
                    error.said()
                ))
            })?;
        let spec = crate::targeting::spec_of(&reference, Site::Covering).map_err(|why| {
            Error::invalid(said!(
                "{}: {}",
                pharmakos_proto::json::grammar::quoted_pointer(at),
                why
            ))
        })?;
        let host = self.host()?;
        let world = host.world();
        let origin = match from {
            Some(voxel) => fx_point(voxel, at)?,
            None => crate::targeting::commander_point(world, seat).ok_or_else(|| {
                Error::not_found(said!(
                    "{} covers from where the commander stands, and it is standing nowhere",
                    pharmakos_proto::json::grammar::quoted_pointer(at)
                ))
            })?,
        };
        let tally = pharmakos_sim::seams::UnitTally::new();
        let known = world.known_to(seat);
        let ground = crate::targeting::lend(world, &known, &tally)?;
        let found = {
            let mut scratch = host.planning_scratch(seat)?;
            crate::targeting::ran(pharmakos_sim::targeting::cover(
                &ground,
                &mut scratch,
                seat,
                origin,
                spec,
            ))?
        }
        .map_err(|failure| {
            Error::not_found(said!(
                "{} covers nothing: its step would fail `{}`",
                pharmakos_proto::json::grammar::quoted_pointer(at),
                pharmakos_proto::json::grammar::quoted(failure.name())
            ))
        })?;
        let [x, y] = found.site;
        let point = ground.standing(x, y).ok_or_else(|| {
            Error::internal(said!(
                "{}: the sim chose a site off the map",
                pharmakos_proto::json::grammar::quoted_pointer(at)
            ))
        })?;
        Ok(view::voxel_of(point))
    }

    /// A `toward` waypoint's site: where the stepping stone would stand, as the
    /// sim chooses it (S3's `pred`, E23), ranked from `from` (or from the
    /// commander, for the first waypoint) as `covering`'s is, in the Lull
    /// [`Surface::estimate_route`] answers in. A `toward` that finds no site
    /// is `NOT_FOUND` naming the step failure it would be.
    fn toward_site(
        &self,
        seat: SeatId,
        toward: &Json,
        at: &str,
        from: Option<Voxel>,
    ) -> Result<Voxel, Error> {
        use crate::targeting::Site;
        let toward: pharmakos_proto::gp::v1::Toward = pharmakos_proto::json::decode_json(toward)
            .map_err(|error| {
                Error::invalid(said!(
                    "{}: `toward` is a `gp.v1.Toward`: {}",
                    pharmakos_proto::json::grammar::quoted_pointer(at),
                    error.said()
                ))
            })?;
        let reference = toward.feature.as_ref().ok_or_else(|| {
            Error::invalid(said!(
                "{}: `toward` names its `feature`",
                pharmakos_proto::json::grammar::quoted_pointer(at)
            ))
        })?;
        let spec = crate::targeting::spec_of(reference, Site::Toward).map_err(|why| {
            Error::invalid(said!(
                "{}: {}",
                pharmakos_proto::json::grammar::quoted_pointer(at),
                why
            ))
        })?;
        let host = self.host()?;
        let world = host.world();
        let origin = match from {
            Some(voxel) => fx_point(voxel, at)?,
            None => crate::targeting::commander_point(world, seat).ok_or_else(|| {
                Error::not_found(said!(
                    "{} steps from where the commander stands, and it is standing nowhere",
                    pharmakos_proto::json::grammar::quoted_pointer(at)
                ))
            })?,
        };
        let tally = pharmakos_sim::seams::UnitTally::new();
        let known = world.known_to(seat);
        let ground = crate::targeting::lend(world, &known, &tally)?;
        let mut stones: Vec<pharmakos_sim::targeting::StoneCandidate> = Vec::new();
        let found = {
            let mut scratch = host.planning_scratch(seat)?;
            crate::targeting::ran(pharmakos_sim::targeting::toward_counted(
                &ground,
                &mut scratch,
                &mut stones,
                seat,
                origin,
                spec,
            ))?
        }
        .map_err(|failed| {
            Error::not_found(said!(
                "{} finds no stepping stone: its step would fail `{}`",
                pharmakos_proto::json::grammar::quoted_pointer(at),
                pharmakos_proto::json::grammar::quoted(failed.reason.name())
            ))
        })?;
        let [x, y] = found.site;
        let point = ground.standing(x, y).ok_or_else(|| {
            Error::internal(said!(
                "{}: the sim chose a site off the map",
                pharmakos_proto::json::grammar::quoted_pointer(at)
            ))
        })?;
        Ok(view::voxel_of(point))
    }

    /// Name, for every seat, every other seat's beacon it remembers or sees:
    /// **the one place a seat's `e_NN` handles are minted** (the main
    /// session's ruling R1 on the reviews of #128).
    ///
    /// Called where a Lull opens and where a save resumes, before anything is
    /// verified against the planning snapshot, and nowhere else: no
    /// `get_view`, `list_beacons` or `get_beacon` call mints a seat's handle,
    /// so the names -- which a verifier scope spells its sightings with
    /// ([`Surface::verifier_sightings`]) and every `report_hash` therefore
    /// reads -- depend on the sim's hashed sighting table and the frozen world
    /// alone, never on how often a client polled during the Push. New names
    /// are minted in the table's own `(seat, asset)` order, then for the
    /// beacons in live vision the table does not hold yet, by row.
    ///
    /// The sim's table keeps the tick a beacon was **last** seen at and not
    /// the first, so the names count up in that order rather than in
    /// first-sighting order; a resume rebuilds them from the table at its
    /// Lull, which reproduces the names a match had whenever every name it
    /// held was minted at that Lull. First-sighting order, which would make
    /// the names a pure function of hashed state across every Lull, is
    /// carried to the sim.
    ///
    /// # Errors
    ///
    /// As [`Surface::known_beacons`].
    pub(crate) fn name_sightings(&mut self) -> Result<(), Error> {
        let vision = crate::host::LiveVision::of(self.host()?.world());
        let seats: Vec<SeatId> = self.seats.iter().map(|slot| slot.seat).collect();
        for seat in seats {
            let viewer = Viewer::Seat(seat);
            // First what the seat remembers, in the sim's own sighting table
            // order, `(seat, asset)` ...
            let mut ids: Vec<u32> = remembered_beacons(hosted(self.host.as_ref())?.world(), seat)?
                .into_iter()
                .map(|(id, ..)| id)
                .collect();
            // ... then any other seat's beacon in its live vision of the
            // frozen world that the table does not hold yet (one placed since
            // the last decision tick), in table row order.
            let rows = self.host()?.world().beacons().ids().len();
            for row in 0..rows {
                if let Some((id, _, _, Seen::Live { .. })) =
                    self.live_beacon(viewer, &vision, row)?
                    && !ids.contains(&id)
                {
                    ids.push(id);
                }
            }
            for id in ids {
                let _ = self.views.foreign_beacon_name(viewer, id)?;
            }
        }
        Ok(())
    }

    /// `seat`'s sightings for its verifier scope: every other seat's beacon
    /// and commander it sees now, at an age of 0, and every one it remembers,
    /// at the age its sighting has (S2's plan, task `wgw`; the layout is
    /// `pharmakos_verifier::Sighting`'s, `vfy2`'s). Only what the seat itself
    /// saw: live vision is the sim's sensor interface through the fog filter,
    /// and memory is the sim's own sighting table. The verifier keeps the
    /// freshest of two sightings of one thing, so a beacon both in sight and
    /// remembered rests on its live sighting.
    ///
    /// Each sighting comes with the seat that owns what was seen, which the
    /// scope's [`pharmakos_verifier::KnownBeacon`] for a sighted enemy beacon
    /// names (the register's S3-04; [`Surface::verifier_scope`]), and with how
    /// long ago the seat was told of it (M7's `sense2a`;
    /// `docs/design/sensing.md`, section 7): as it sees it, for one in sight,
    /// and otherwise at the tick its report or its join came. And with whether
    /// it is only rumour (M8's `rumour0`; the same, section 3.3), by the word
    /// `list_beacons` tells the same look with: one in sight by its sensors'
    /// word now ([`HeldLook::live`]), and one remembered by the table's.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a sighted beacon this seat holds
    /// no handle for, which [`Surface::name_sightings`] gives it before any
    /// verification; and as [`sightings_of`] and [`Surface::live_beacon`].
    pub(crate) fn verifier_sightings(&self, seat: SeatId) -> Result<Vec<VerifierLook>, Error> {
        let viewer = Viewer::Seat(seat);
        let world = self.host()?.world();
        let vision = crate::host::LiveVision::of(world);
        let handle = |id: u32| {
            self.views.foreign_beacon_handle(viewer, id).ok_or_else(|| {
                Error::internal(said!(
                    "seat {} sights beacon {} and holds no handle for it",
                    seat.raw(),
                    id
                ))
            })
        };
        let mut out: Vec<VerifierLook> = Vec::new();
        let beacons = world.beacons();
        for row in 0..beacons.ids().len() {
            if let Some((id, at, owner, Seen::Live { told, .. })) =
                self.live_beacon(viewer, &vision, row)?
            {
                let asset = AssetId::of_beacon(pharmakos_sim::tables::BeaconId::new(id))
                    .map_err(|_| Error::internal(said!("beacon {} has no asset id", id)))?;
                out.push(VerifierLook {
                    sighting: pharmakos_verifier::Sighting {
                        what: pharmakos_verifier::Sighted::Beacon(handle(id)?),
                        at,
                        age_ms: 0,
                    },
                    owner,
                    told_age_ms: 0,
                    only_unconfirmed: told.unconfirmed && !holds_confirmed(world, seat, asset),
                });
            }
        }
        out.extend(self.commanders_in_sight(seat, &vision)?);
        for remembered in sightings_of(world, seat)? {
            let what = match remembered.kind {
                pharmakos_sim::knowledge::AssetKind::Beacon => {
                    pharmakos_verifier::Sighted::Beacon(handle(beacon_of(&remembered)?)?)
                }
                pharmakos_sim::knowledge::AssetKind::Commander => {
                    pharmakos_verifier::Sighted::Commander(remembered.owner)
                }
                // A unit, a structure or a wreck: no Attack target or
                // freshness rule reads one (spec section 10), and the
                // verifier's layout has no place for it. `Unknown` is a kind
                // the sim never records.
                pharmakos_sim::knowledge::AssetKind::Unit
                | pharmakos_sim::knowledge::AssetKind::Structure
                | pharmakos_sim::knowledge::AssetKind::Wreck
                | pharmakos_sim::knowledge::AssetKind::Unknown => continue,
            };
            out.push(VerifierLook {
                sighting: pharmakos_verifier::Sighting {
                    what,
                    at: remembered.at,
                    age_ms: remembered.age_ms,
                },
                owner: remembered.owner,
                told_age_ms: remembered.told_age_ms,
                only_unconfirmed: remembered.unconfirmed
                    && !holds_confirmed(world, seat, remembered.asset),
            });
        }
        Ok(out)
    }

    /// The other seats' commanders `seat` sees now, at an age of 0, for
    /// [`Surface::verifier_sightings`], each with its owner.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the unit table lacks a column, or
    /// a commander has no asset id.
    fn commanders_in_sight(
        &self,
        seat: SeatId,
        vision: &crate::host::LiveVision,
    ) -> Result<Vec<VerifierLook>, Error> {
        let viewer = Viewer::Seat(seat);
        let world = self.host()?.world();
        let mut found = Vec::new();
        let filter = FogFilter::new(&self.fog, vision);
        let units = world.units();
        for row in 0..units.ids().len() {
            let missing = |name: &str| {
                Error::internal(said!(
                    "the unit table has no {} in row {}",
                    pharmakos_proto::json::grammar::quoted(name),
                    row
                ))
            };
            if units
                .frees()
                .get(row)
                .copied()
                .ok_or_else(|| missing("free flag"))?
            {
                continue;
            }
            let kind = units
                .kinds()
                .get(row)
                .copied()
                .ok_or_else(|| missing("kind"))?;
            let hp = units
                .hit_points()
                .get(row)
                .copied()
                .ok_or_else(|| missing("hit points"))?;
            if kind != pharmakos_sim::tables::UnitKind::Commander.id() || !hp.is_alive() {
                continue;
            }
            let owner = SeatId::new(
                units
                    .seats()
                    .get(row)
                    .copied()
                    .ok_or_else(|| missing("seat"))?,
            );
            if owner == seat {
                continue;
            }
            let at = view::voxel_of(
                units
                    .positions()
                    .get(row)
                    .copied()
                    .ok_or_else(|| missing("position"))?,
            );
            if filter.visible(
                viewer,
                &Audience::World {
                    owner: Some(owner),
                    at,
                    top: world
                        .rules()
                        .unit(pharmakos_sim::tables::UnitKind::Commander)
                        .heights
                        .top,
                },
            ) {
                let id = units.ids().get(row).copied().ok_or_else(|| missing("id"))?;
                let asset = AssetId::of_unit(UnitId::new(id)).map_err(|_| missing("asset id"))?;
                let told = HeldLook::live(self, seat, asset)?;
                found.push(VerifierLook {
                    sighting: pharmakos_verifier::Sighting {
                        what: pharmakos_verifier::Sighted::Commander(owner),
                        at,
                        age_ms: 0,
                    },
                    owner,
                    told_age_ms: 0,
                    only_unconfirmed: told.unconfirmed && !holds_confirmed(world, seat, asset),
                });
            }
        }
        Ok(found)
    }

    /// One `gp.api.v1.BeaconSummary`, as `viewer` may be told it.
    ///
    /// `beacon_id`, `at` and `owner` for every beacon a viewer may see or
    /// remembers. For a seat's **own** beacon, also `core`, `priority` and
    /// `powered` (decisions-log item 111, decision C7): what a client needs to
    /// tell which of its beacons would brown out first, its `hp` with its
    /// `max_hp`, and from S3 its `sphere_radius_voxels`, the sim's one radius
    /// function's answer (S3's plan, E3), so the client draws a ring it never
    /// computes. **Another seat's beacon** carries what S2's plan's decision 5
    /// shows (decisions-log item 144 (11), the register's S2-11) and nothing
    /// more, under every fog policy and to every viewer that is not its owner:
    /// in live vision its `hp` and `max_hp` and a `sighting_age_ms` of 0, and
    /// from memory the place it was last seen and that sighting's age, with no
    /// hit points. Its mandate, power state, priority, units by role and build
    /// progress are never shown. A field left unset is left out rather than
    /// written as a zero a reader would take for an answer.
    ///
    /// A seat's own beacon told at its **last report** (M7's `sense2-push`;
    /// [`Seen::OwnReported`]) carries its id, place, owner, `core` and how long
    /// ago that report was, and nothing of how it is now.
    ///
    /// **`max_hp` tells another seat's core from its other beacons**
    /// (`beacon.core_hp` against `structures.beacon.hp`), and that is accepted
    /// (the main session's ruling R3 on the reviews of #128): a seat's core is
    /// the beacon the map places for it at its spawn, public from the first
    /// tick, so the figure tells a seat nothing it could not see.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the beacon table lacks a column
    /// for the row, or a figure does not fit the wire.
    fn beacon_summary(&self, known: &KnownBeacon) -> Result<Json, Error> {
        let at = known.at;
        let mut entries = vec![
            (String::from("beacon_id"), Json::String(known.name.clone())),
            (
                String::from("at"),
                Json::Object(vec![
                    (String::from("x"), Json::Number(at.x.to_string())),
                    (String::from("y"), Json::Number(at.y.to_string())),
                    (String::from("z"), Json::Number(at.z.to_string())),
                ]),
            ),
            (
                String::from("owner"),
                Json::String(crate::token::Subject::Seat(known.owner).render()),
            ),
        ];
        let hit_points = |entries: &mut Vec<(String, Json)>, (hp, max_hp): (u32, u32)| {
            entries.push((String::from("hp"), Json::Number(hp.to_string())));
            entries.push((String::from("max_hp"), Json::Number(max_hp.to_string())));
        };
        match known.seen {
            Seen::Own { row } => {
                let world = self.host()?.world();
                let beacons = world.beacons();
                let missing = |name: &str| {
                    Error::internal(said!(
                        "the beacon table has no {} in row {}",
                        pharmakos_proto::json::grammar::quoted(name),
                        row
                    ))
                };
                let core = core_beacon_of(world, known.owner) == Some(known.id);
                let priority = beacons
                    .priorities()
                    .get(row)
                    .copied()
                    .ok_or_else(|| missing("priority"))?;
                let dormant = beacons
                    .dormant()
                    .get(row)
                    .copied()
                    .ok_or_else(|| missing("dormancy"))?;
                entries.push((String::from("core"), Json::Bool(core)));
                entries.push((
                    String::from("priority"),
                    Json::String(priority_wire_name(priority)?),
                ));
                entries.push((String::from("powered"), Json::Bool(!dormant)));
                hit_points(&mut entries, self.beacon_hit_points(row, known.id)?);
                // The sphere's radius now, from the sim's one function (S3's
                // plan, E3): the base row, grown while a finished Resonance
                // Spire stands on the beacon. Own beacons only: another
                // seat's radius would tell whether its Spire stands.
                let radius =
                    world.sphere_radius_voxels_of(pharmakos_sim::tables::BeaconId::new(known.id));
                let radius = u32::try_from(radius).map_err(|_| {
                    Error::internal(said!(
                        "the sim sized {}'s sphere at {} voxels, which is no radius",
                        pharmakos_proto::json::grammar::quoted(&known.name),
                        radius
                    ))
                })?;
                entries.push((
                    String::from("sphere_radius_voxels"),
                    Json::Number(radius.to_string()),
                ));
                let mandate = beacons.mandates().get(row).copied();
                own_works(
                    world,
                    &self.held,
                    mandate.ok_or_else(|| missing("mandate"))?,
                    known.id,
                    &mut entries,
                )?;
            }
            Seen::OwnReported { age_ms, .. } => {
                let core = core_beacon_of(self.host()?.world(), known.owner) == Some(known.id);
                entries.push((String::from("core"), Json::Bool(core)));
                entries.push((String::from("last_report_age_ms"), wire_age(age_ms)?));
            }
            Seen::Live { row, told } => {
                hit_points(&mut entries, self.beacon_hit_points(row, known.id)?);
                told.push_seen(&mut entries)?;
                told.push_told(&mut entries)?;
            }
            Seen::Remembered { told } => {
                told.push_seen(&mut entries)?;
                told.push_told(&mut entries)?;
            }
        }
        Ok(Json::Object(entries))
    }

    /// One living beacon's hit points now and at full condition, as the
    /// wire's whole HP.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for a row with no hit points, and as
    /// [`view::hp_wire`].
    fn beacon_hit_points(&self, row: usize, id: u32) -> Result<(u32, u32), Error> {
        let world = self.host()?.world();
        let hp = world
            .beacons()
            .hit_points()
            .get(row)
            .copied()
            .ok_or_else(|| {
                Error::internal(said!("the beacon table has no hit points in row {}", row))
            })?;
        let max = world.beacon_max_hp(pharmakos_sim::tables::BeaconId::new(id));
        Ok((view::hp_wire(hp)?, view::hp_wire(max)?))
    }

    /// Every beacon a viewer may see or remembers, with this viewer's name for
    /// each, own first by ordinal (`b_00` first), then everybody else's by this
    /// viewer's handle (`e_01` first).
    ///
    /// **Live vision first, then memory.** A beacon the fog filter lets the
    /// viewer see now is listed where it stands, with its hit points. A seat's
    /// own sightings of another seat's beacons that are not in sight now come
    /// from the sim's knowledge store (its hashed sighting table, which the one
    /// sensor interface fills on every decision tick; S2's plan, E10) at the
    /// place each was last seen, with that sighting's age: only what the seat
    /// itself saw, nothing inferred, less the ones the seat now knows are
    /// gone or may be (its place in sight, its column since seen holding
    /// something else, its seat out of the match:
    /// [`Surface::remembered_stakes`]). A spectator and the lobby remember
    /// nothing, because memory is a seat's.
    ///
    /// Another seat's beacons are named in table order the first time they
    /// are shown together, so the handles a listing mints count up in the
    /// order a seat's own listing reads; a beacon seen later takes the next
    /// handle and sorts last. A page's cursor holds a key just past the last
    /// row it showed ([`listing_key`]), so a row that joins or leaves between
    /// two pages moves no other.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when no match is hosted, a table row
    /// lacks a column, or a sighting cannot be read as a beacon's.
    fn known_beacons<V: Vision>(
        &mut self,
        viewer: Viewer,
        vision: &V,
    ) -> Result<Vec<KnownBeacon>, Error> {
        let mut found: Vec<(bool, usize, u32, Voxel, SeatId, Seen)> = Vec::new();
        {
            let world = self.host()?.world();
            let beacons = world.beacons();
            for row in 0..beacons.ids().len() {
                if let Some((id, at, owner, seen)) = self.live_beacon(viewer, vision, row)? {
                    found.push((!seen.is_own(), row, id, at, owner, seen));
                }
            }
            for (id, at, owner, seen) in self.own_fallen(viewer)? {
                found.push((false, row_key(id)?, id, at, owner, seen));
            }
            if let Viewer::Seat(seat) = viewer {
                for (id, at, owner, told) in self.remembered_stakes(seat, vision)? {
                    if found.iter().any(|(_, _, held, ..)| *held == id) {
                        continue;
                    }
                    found.push((true, row_key(id)?, id, at, owner, Seen::Remembered { told }));
                }
            }
        }
        // Named in table order, which is the order a first listing mints the
        // `e_NN` handles in; the id breaks a tie between a remembered beacon
        // and a live one that took its row.
        found.sort_unstable_by_key(|(foreign, key, id, ..)| (*foreign, *key, *id));
        let mut named: Vec<(bool, u32, KnownBeacon)> = Vec::with_capacity(found.len());
        for (foreign, _, id, at, owner, seen) in found {
            let name = match seen {
                Seen::Own { row } => {
                    let world = hosted(self.host.as_ref())?.world();
                    self.views.beacon_name(viewer, world, row)?
                }
                Seen::OwnReported { ordinal, .. } => {
                    pharmakos_sim::tables::own_beacon_name(ordinal)
                }
                Seen::Live { .. } | Seen::Remembered { .. } => match viewer {
                    // A seat's handles are minted only where a Lull opens
                    // ([`Surface::name_sightings`]): a beacon it first sees
                    // in a Push is listed once the next Lull names it.
                    Viewer::Seat(_) => match self.views.foreign_beacon_handle(viewer, id) {
                        Some(name) => name,
                        None => continue,
                    },
                    // A spectator's names reach no report, so it is shown a
                    // beacon under the handle minted the first time it sees it.
                    Viewer::Spectator { .. } | Viewer::Admin => {
                        self.views.foreign_beacon_name(viewer, id)?
                    }
                },
            };
            let Some(
                pharmakos_sim::tables::BeaconName::Own(number)
                | pharmakos_sim::tables::BeaconName::Foreign(number),
            ) = pharmakos_sim::tables::parse_beacon_name(&name)
            else {
                return Err(Error::internal(said!(
                    "the view feed minted `{}`, which is no beacon name",
                    pharmakos_proto::json::grammar::quoted(&name)
                )));
            };
            named.push((
                foreign,
                number,
                KnownBeacon {
                    name,
                    id,
                    at,
                    owner,
                    seen,
                },
            ));
        }
        // Own beacons first, then by the number in the name: every sort key
        // ends in a unique value (item 62's convention, which this crate keeps
        // because its outputs are byte-compared across three operating
        // systems), and within a side a name's number is unique.
        named.sort_unstable_by_key(|(foreign, number, known)| (*foreign, *number, known.id));
        Ok(named.into_iter().map(|(_, _, known)| known).collect())
    }

    /// The one beacon with id `id`, if `viewer` may see it now or remembers
    /// it, with the name this viewer already holds for it. Mints nothing:
    /// [`Surface::get_beacon`] reaches it only through a name the viewer was
    /// given.
    ///
    /// # Errors
    ///
    /// As [`Surface::known_beacons`].
    fn known_beacon<V: Vision>(
        &mut self,
        viewer: Viewer,
        vision: &V,
        id: u32,
    ) -> Result<Option<KnownBeacon>, Error> {
        let live = match self
            .host()?
            .world()
            .beacons()
            .row_of(pharmakos_sim::tables::BeaconId::new(id))
        {
            Ok(row) => self.live_beacon(viewer, vision, row.index())?,
            // An id whose row has been freed or reused names no beacon that
            // stands: the seat can only remember it.
            Err(_) => None,
        };
        // Or it is one of the seat's own, whose fall it was not told.
        let live = match live {
            Some(live) => Some(live),
            None => self
                .own_fallen(viewer)?
                .into_iter()
                .find(|(held, ..)| *held == id),
        };
        let world = hosted(self.host.as_ref())?.world();
        if let Some((id, at, owner, seen)) = live {
            let name = match seen {
                Seen::Own { row } => self.views.beacon_name(viewer, world, row)?,
                Seen::OwnReported { ordinal, .. } => {
                    pharmakos_sim::tables::own_beacon_name(ordinal)
                }
                Seen::Live { .. } | Seen::Remembered { .. } => {
                    match self.views.foreign_beacon_handle(viewer, id) {
                        Some(name) => name,
                        None => return Ok(None),
                    }
                }
            };
            return Ok(Some(KnownBeacon {
                name,
                id,
                at,
                owner,
                seen,
            }));
        }
        let Viewer::Seat(seat) = viewer else {
            return Ok(None);
        };
        let Some((id, at, owner, told)) = self
            .remembered_stakes(seat, vision)?
            .into_iter()
            .find(|(held, ..)| *held == id)
        else {
            return Ok(None);
        };
        let Some(name) = self.views.foreign_beacon_handle(viewer, id) else {
            return Ok(None);
        };
        Ok(Some(KnownBeacon {
            name,
            id,
            at,
            owner,
            seen: Seen::Remembered { told },
        }))
    }

    /// The row of `seat`'s own beacon `wanted` names, read as `get_beacon`
    /// reads a name (the view feed's [`crate::viewfeed`] `beacon_row`, then
    /// the standing beacon of that row, [`Surface::live_beacon`]), or `None`
    /// for every name that is not one of the seat's own **standing** beacons:
    /// another seat's, a foreign handle, a dead beacon whose row the table
    /// still holds (a core, or kill credit owed), a name that names nothing.
    /// One answer for all of them, as `get_beacon`'s `NOT_FOUND` is one (S3's
    /// `fixq`, review fix pass 1, item 5).
    ///
    /// # Errors
    ///
    /// As [`Surface::live_beacon`].
    pub(super) fn own_standing_beacon<V: Vision>(
        &self,
        seat: SeatId,
        vision: &V,
        wanted: &str,
    ) -> Result<Option<usize>, Error> {
        let viewer = Viewer::Seat(seat);
        let world = self.host()?.world();
        let Some(row) = self.views.beacon_row(viewer, world, wanted) else {
            return Ok(None);
        };
        Ok(match self.live_beacon(viewer, vision, row)? {
            Some((_, _, _, seen)) if seen.own_row() == Some(row) => Some(row),
            Some(_) | None => None,
        })
    }

    /// The id of the beacon in `row` of the beacon table when it is another
    /// seat's and in `seat`'s live vision.
    ///
    /// # Errors
    ///
    /// As [`Surface::live_beacon`].
    pub(super) fn enemy_beacon_in_sight(
        &self,
        seat: SeatId,
        vision: &crate::host::LiveVision,
        row: usize,
    ) -> Result<Option<u32>, Error> {
        Ok(match self.live_beacon(Viewer::Seat(seat), vision, row)? {
            Some((id, _, _, Seen::Live { .. })) => Some(id),
            Some(_) | None => None,
        })
    }

    /// The viewer's own Stakes that fell out of touch and whose fall it was not
    /// told, each as [`Surface::live_beacon`] answers a standing one out of
    /// touch, in ascending id. None for a viewer that is told its own things as
    /// they stand.
    ///
    /// # Errors
    ///
    /// As [`Surface::host`] and [`age_ms`].
    fn own_fallen(&self, viewer: Viewer) -> Result<Vec<(u32, Voxel, SeatId, Seen)>, Error> {
        let host = self.host()?;
        let Viewer::Seat(seat) = viewer else {
            return Ok(Vec::new());
        };
        if !crate::own::told_by_report(viewer, host.runner().phase(), &self.fog) {
            return Ok(Vec::new());
        }
        let world = host.world();
        self.last_told
            .fallen_stakes_of(world, seat)
            .map(|(held, reported)| {
                let seen = Seen::OwnReported {
                    row: None,
                    ordinal: held.ordinal,
                    age_ms: age_ms(world.tick().raw(), reported)?,
                };
                Ok((held.id, view::voxel_of(held.at), seat, seen))
            })
            .collect()
    }

    /// The beacon in `row`, if it stands and `viewer` may see it now: its id,
    /// its place, its owner and how it is seen.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when no match is hosted or the row
    /// lacks a column.
    fn live_beacon<V: Vision>(
        &self,
        viewer: Viewer,
        vision: &V,
        row: usize,
    ) -> Result<Option<(u32, Voxel, SeatId, Seen)>, Error> {
        let world = self.host()?.world();
        let beacons = world.beacons();
        // A freed row is no beacon at all (S2's plan, E1): listed, it would
        // be a phantom beacon of the no-seat value's.
        let missing = |name: &str| {
            Error::internal(said!(
                "the beacon table has no {} in row {}",
                pharmakos_proto::json::grammar::quoted(name),
                row
            ))
        };
        if beacons
            .frees()
            .get(row)
            .copied()
            .ok_or_else(|| missing("free flag"))?
        {
            return Ok(None);
        }
        let hp = beacons
            .hit_points()
            .get(row)
            .copied()
            .ok_or_else(|| missing("hit points"))?;
        if !hp.is_alive() {
            return Ok(None);
        }
        let owner = SeatId::new(
            beacons
                .seats()
                .get(row)
                .copied()
                .ok_or_else(|| missing("seat"))?,
        );
        let at = view::voxel_of(
            beacons
                .positions()
                .get(row)
                .copied()
                .ok_or_else(|| missing("position"))?,
        );
        let id = beacons
            .ids()
            .get(row)
            .copied()
            .ok_or_else(|| missing("id"))?;
        let filter = FogFilter::new(&self.fog, vision);
        // A Stake of the viewer's own that is out of touch, outside a Lull, is
        // seen as anybody's thing is, and told at its last report where no
        // sensor that tells the seat sees it (M7's `sense2-push`).
        let phase = self.host()?.runner().phase();
        let out = if viewer == Viewer::Seat(owner)
            && crate::own::told_by_report(viewer, phase, &self.fog)
        {
            crate::own::stake_out(world, row)
        } else {
            None
        };
        let audience = Audience::World {
            owner: if out.is_some() { None } else { Some(owner) },
            at,
            top: world.rules().beacon_row().heights.top,
        };
        if !filter.visible(viewer, &audience) {
            let Some(reported) = out else {
                return Ok(None);
            };
            let age_ms = age_ms(world.tick().raw(), reported)?;
            let ordinal = beacons.ordinals().get(row).copied();
            let seen = Seen::OwnReported {
                row: Some(row),
                ordinal: ordinal.ok_or_else(|| missing("ordinal"))?,
                age_ms,
            };
            return Ok(Some((id, at, owner, seen)));
        }
        let seen = match viewer {
            Viewer::Seat(seat) if seat == owner => Seen::Own { row },
            Viewer::Seat(seat) => {
                let asset = AssetId::of_beacon(pharmakos_sim::tables::BeaconId::new(id))
                    .map_err(|_| missing("asset id"))?;
                Seen::Live {
                    row,
                    told: HeldLook::live(self, seat, asset)?,
                }
            }
            // Memory and its word are a seat's; what these are shown is what
            // stands.
            Viewer::Spectator { .. } | Viewer::Admin => Seen::Live {
                row,
                told: HeldLook::NOW,
            },
        };
        Ok(Some((id, at, owner, seen)))
    }
}

/// `prose` of another seat's beacon, and that the look it is told by is
/// unconfirmed, where it is.
fn with_word(prose: String, told: HeldLook) -> String {
    if told.unconfirmed {
        format!("{prose} {}", strings::UNCONFIRMED_LOOK)
    } else {
        prose
    }
}

/// How a viewer knows one beacon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Seen {
    /// One of the viewer's own, standing in `row`.
    Own {
        /// Its row of the beacon table.
        row: usize,
    },
    /// One of the viewer's own that is out of touch and that no sensor telling
    /// the seat sees: known by its last report alone (M7's `sense2-push`). It
    /// stands, or it fell so and the viewer was not told, which nothing it is
    /// shown says.
    OwnReported {
        /// Its row of the beacon table, while it stands.
        row: Option<usize>,
        /// Its place in its seat's own names, `b_NN`.
        ordinal: u32,
        /// Game milliseconds since that report.
        age_ms: u32,
    },
    /// Another seat's, standing in `row`, in the viewer's live vision now.
    Live {
        /// Its row of the beacon table.
        row: usize,
        /// The word the seat's picture holds of it.
        told: HeldLook,
    },
    /// Another seat's, from the viewer's memory.
    Remembered {
        /// How long ago it was seen and told, on match game time, and whether
        /// that look is unconfirmed.
        told: HeldLook,
    },
}

impl Seen {
    /// The row of one of the viewer's own that stands, however it is known, and
    /// `None` for another seat's.
    const fn own_row(self) -> Option<usize> {
        match self {
            Seen::Own { row } => Some(row),
            Seen::OwnReported { row, .. } => row,
            Seen::Live { .. } | Seen::Remembered { .. } => None,
        }
    }

    /// Whether it is one of the viewer's own.
    const fn is_own(self) -> bool {
        matches!(self, Seen::Own { .. } | Seen::OwnReported { .. })
    }
}

/// One beacon as a viewer knows it, named as that viewer names it.
#[derive(Clone, PartialEq, Eq, Debug)]
struct KnownBeacon {
    /// This viewer's name for it: `b_NN` or `e_NN`.
    name: String,
    /// The beacon's id, generation and all.
    id: u32,
    /// Where it stands, or where it was last seen.
    at: Voxel,
    /// The seat that owns it, or owned it when it was seen.
    owner: SeatId,
    /// How the viewer knows it.
    seen: Seen,
}

/// The key `list_beacons` pages by: the number in this viewer's name for the
/// beacon, an own one's below every other seat's, which is the listing's own
/// order ([`Surface::known_beacons`]). A cursor holds a key every row at or
/// above which is still to come, so a row that leaves or rejoins the listing
/// between two pages moves no other, and one that rejoins ahead of the last row
/// shown is on the next page.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a name that is no beacon name, or a
/// number of `2^31` or more, which no listing mints.
fn listing_key(known: &KnownBeacon) -> Result<u32, Error> {
    const OTHER_SEATS: u32 = 1 << 31;
    let (number, side) = match pharmakos_sim::tables::parse_beacon_name(&known.name) {
        Some(pharmakos_sim::tables::BeaconName::Own(number)) => (number, 0),
        Some(pharmakos_sim::tables::BeaconName::Foreign(number)) => (number, OTHER_SEATS),
        None => {
            return Err(Error::internal(said!(
                "the listing holds `{}`, which is no beacon name",
                pharmakos_proto::json::grammar::quoted(&known.name)
            )));
        }
    };
    if number >= OTHER_SEATS {
        return Err(Error::internal(said!(
            "beacon name `{}` is past a listing key",
            pharmakos_proto::json::grammar::quoted(&known.name)
        )));
    }
    Ok(side | number)
}

/// A beacon id's row, the key a listing mints handles in: table order.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for an id outside the sim's id layout,
/// which no sighting the sim records holds.
fn row_key(id: u32) -> Result<usize, Error> {
    pharmakos_sim::tables::BeaconId::new(id)
        .row()
        .map(pharmakos_sim::ids::Row::index)
        .map_err(|error| {
            Error::internal(said!(
                "a sighted beacon's id {} has no row: {}",
                id,
                crate::error::engine(&error)
            ))
        })
}

/// The hosted match, borrowed through the field alone, so the view feed can be
/// written while the world is read.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when no match is hosted.
fn hosted(host: Option<&crate::host::Host>) -> Result<&crate::host::Host, Error> {
    host.ok_or_else(|| Error::internal("this gateway is not hosting a match"))
}

/// `seat`'s own sightings of other seats' beacons, from the sim's knowledge
/// store: each beacon's id, the place it was last seen, the seat that owned it
/// and the sighting's age, in the table's own order.
///
/// # Errors
///
/// As [`sightings_of`].
pub(crate) fn remembered_beacons(
    world: &pharmakos_sim::world::World,
    seat: SeatId,
) -> Result<Vec<(u32, Voxel, SeatId, u32)>, Error> {
    sightings_of(world, seat)?
        .into_iter()
        .filter(|sighting| sighting.kind == pharmakos_sim::knowledge::AssetKind::Beacon)
        .map(|sighting| {
            Ok((
                beacon_of(&sighting)?,
                sighting.at,
                sighting.owner,
                sighting.age_ms,
            ))
        })
        .collect()
}

/// The beacon id a sighting of a beacon names.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a sighting recorded as a beacon's
/// whose asset id is tagged as another kind's: the sim writes the two
/// together, so they disagreeing is the sim and the gateway disagreeing.
pub(crate) fn beacon_of(sighting: &Remembered) -> Result<u32, Error> {
    if sighting.asset.tag() != pharmakos_sim::knowledge::AssetId::TAG_BEACON {
        return Err(Error::internal(said!(
            "a sighting of a beacon names asset {}, which is tagged as another kind's",
            sighting.asset.raw()
        )));
    }
    Ok(sighting.asset.index())
}

/// One of a seat's own sightings, read off the sim's hashed sighting table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Remembered {
    /// What was seen.
    pub asset: pharmakos_sim::knowledge::AssetId,
    /// Of what kind.
    pub kind: pharmakos_sim::knowledge::AssetKind,
    /// What a structure was when it was seen; `None` for anything else.
    pub blueprint: Option<pharmakos_sim::tables::StructureKind>,
    /// What a unit was, a commander apart, whose [`Remembered::kind`] says it;
    /// `None` for anything else.
    pub unit: Option<pharmakos_sim::tables::UnitKind>,
    /// The seat that owned it.
    pub owner: SeatId,
    /// Where it was last seen, as a whole voxel.
    pub at: Voxel,
    /// Game milliseconds since it was last seen, on match game time across
    /// Pushes: the table keeps the tick it was taken at, and the age is
    /// derived against the world's tick, so the Lull and the recap add
    /// nothing to it (spec section 6).
    pub age_ms: u32,
    /// The tick the seat was told it (M7's `sense1b`;
    /// [`pharmakos_sim::tables::SightingTable::told`]): the tick it was seen,
    /// for a sensor that tells the seat as it sees, and the tick of the report
    /// or the join that brought it otherwise, so never sooner than the look.
    pub told: pharmakos_sim::math::quantity::Tick,
    /// Game milliseconds since the seat was told it, as [`Remembered::age_ms`]
    /// counts since it was seen.
    pub told_age_ms: u32,
    /// Whether the look is unconfirmed (M7's `sense1b2`): a Stake below
    /// Vouched, or one in doubt, had it, or it came by radio.
    pub unconfirmed: bool,
}

impl Remembered {
    /// How the seat holds it.
    pub(crate) const fn held(&self) -> HeldLook {
        HeldLook {
            seen_ms: self.age_ms,
            told_ms: self.told_age_ms,
            unconfirmed: self.unconfirmed,
        }
    }
}

/// A look the verifier reads ([`Surface::verifier_sightings`]).
pub(crate) struct VerifierLook {
    /// What was seen, where, and how long ago.
    pub sighting: pharmakos_verifier::Sighting,
    /// The seat that owns what was seen.
    pub owner: SeatId,
    /// Game milliseconds since the seat was told of it: never more than the
    /// look's own age.
    pub told_age_ms: u32,
    /// Whether it is only rumour (M8's `rumour0`): unconfirmed, with no
    /// confirmed look of the same thing kept beside it. Never why.
    pub only_unconfirmed: bool,
}

/// Whether `seat`'s picture holds a confirmed look of `asset`: the look itself,
/// or an older one kept beside a newer unconfirmed one
/// (`docs/design/sensing.md`, section 3.3).
fn holds_confirmed(world: &World, seat: SeatId, asset: AssetId) -> bool {
    let table = world.sightings();
    table
        .slot_of(seat, asset.raw())
        .is_some_and(|slot| table.trusted(slot).is_some())
}

/// Every sighting `seat` holds, in the table's own `(seat, asset)` order: only
/// what the seat has been told (S2's plan, decision 5, from memory;
/// `docs/design/sensing.md`, section 7).
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the table's columns disagree in
/// length, a row holds a kind this build does not name, a sighting was taken
/// after the world's own tick, or its age does not fit a `u32` of
/// milliseconds.
pub(crate) fn sightings_of(
    world: &pharmakos_sim::world::World,
    seat: SeatId,
) -> Result<Vec<Remembered>, Error> {
    let table = world.sightings();
    let now = world.tick().raw();
    let rows = table.seats().len();
    let short = |name: &str| {
        Error::internal(said!(
            "the sighting table holds {} seats and fewer {}",
            rows,
            pharmakos_proto::json::grammar::quoted(name)
        ))
    };
    let mut out: Vec<Remembered> = Vec::new();
    for row in 0..rows {
        if table.seats().get(row).copied() != Some(seat.raw()) {
            continue;
        }
        let asset = table
            .assets()
            .get(row)
            .copied()
            .ok_or_else(|| short("assets"))?;
        let raw_kind = table
            .kinds()
            .get(row)
            .copied()
            .ok_or_else(|| short("kinds"))?;
        let kind = pharmakos_sim::knowledge::AssetKind::from_id(raw_kind).ok_or_else(|| {
            Error::internal(said!(
                "a sighting holds kind {}, which this build does not name",
                raw_kind
            ))
        })?;
        let owner = table
            .owners()
            .get(row)
            .copied()
            .ok_or_else(|| short("owners"))?;
        let place = table
            .places()
            .get(row)
            .copied()
            .ok_or_else(|| short("places"))?;
        let seen_at = table
            .seen_at()
            .get(row)
            .copied()
            .ok_or_else(|| short("ticks"))?;
        let told = table
            .told()
            .get(row)
            .copied()
            .ok_or_else(|| short("told ticks"))?;
        let confidence = table.words().get(row).ok_or_else(|| short("words"))?;
        let raw_blueprint = table
            .blueprints()
            .get(row)
            .copied()
            .ok_or_else(|| short("blueprints"))?;
        let unnamed = || {
            Error::internal(said!(
                "a sighting holds blueprint {}, which this build does not name",
                raw_blueprint
            ))
        };
        let (blueprint, unit) = match kind {
            _ if raw_blueprint == pharmakos_sim::tables::NO_BLUEPRINT => (None, None),
            pharmakos_sim::knowledge::AssetKind::Unit => {
                let unit = pharmakos_sim::tables::UnitKind::from_id(raw_blueprint);
                (None, Some(unit.ok_or_else(unnamed)?))
            }
            _ => {
                let structure = pharmakos_sim::tables::StructureKind::from_id(raw_blueprint);
                (Some(structure.ok_or_else(unnamed)?), None)
            }
        };
        out.push(Remembered {
            asset: pharmakos_sim::knowledge::AssetId::new(asset),
            kind,
            blueprint,
            unit,
            owner: SeatId::new(owner),
            at: view::voxel_of(place),
            age_ms: age_ms(now, seen_at)?,
            told: pharmakos_sim::math::quantity::Tick::new(told),
            told_age_ms: age_ms(now, told)?,
            unconfirmed: matches!(confidence, pharmakos_sim::picture::Word::Unconfirmed { .. }),
        });
    }
    Ok(out)
}

/// The age of a sighting taken at tick `seen_at`, at tick `now`, in game
/// milliseconds.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a sighting taken after `now`, which
/// the sim cannot record, and for an age past a `u32` of milliseconds, which
/// no match of this project's lengths reaches; neither is clamped.
pub(crate) fn age_ms(now: u32, seen_at: u32) -> Result<u32, Error> {
    let ticks = now.checked_sub(seen_at).ok_or_else(|| {
        Error::internal(said!(
            "a sighting was taken at tick {}, after the world's tick {}",
            seen_at,
            now
        ))
    })?;
    let per_tick = u32::try_from(pharmakos_sim::math::quantity::MS_PER_TICK)
        .map_err(|_| Error::internal("the sim's tick is no whole number of milliseconds"))?;
    ticks.checked_mul(per_tick).ok_or_else(|| {
        Error::internal(said!(
            "a sighting {} ticks old does not fit a u32 of milliseconds",
            ticks
        ))
    })
}

/// A page's `limit`: as asked, never past `budget`, and the budget when it is
/// not asked.
///
/// # Errors
///
/// [`crate::error::Code::InvalidArgument`] for a negative limit, which counts
/// no page a client can mean; it is refused rather than read as the budget.
pub(crate) fn limit_param(request: &Request, budget: usize) -> Result<usize, Error> {
    match request.integer_param("limit")? {
        None => Ok(budget),
        Some(asked) => usize::try_from(asked)
            .map(|asked| asked.min(budget))
            .map_err(|_| Error::invalid(said!("`limit` is a count, and {} is not one", asked))),
    }
}
/// The recap's settlement for `seat`, the seat's own, and its sentence pushed
/// onto `prose` ([`Surface::get_recap`] says what it carries). `None` when the
/// Ledger credited the seat nothing at this segment end.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the credit does not fit the wire's
/// `int32`, or the band read finds the sim and this crate disagreeing
/// ([`BandError::Gateway`]). A feed loss ([`BandError::FeedLost`]) is no
/// error: the settlement is told without its band.
fn settlement_of(
    facts: &crate::surface::RecapFacts,
    rules: &pharmakos_sim::rules::RulesTable,
    seat: SeatId,
    prose: &mut String,
) -> Result<Option<Json>, Error> {
    let credited = facts.settled.iter().find(|(held, _)| *held == seat);
    let band = match facts.band(rules, seat) {
        Ok(band) => band.map(Some),
        // The rest of the recap is still told; only the band is not.
        Err(BandError::FeedLost { .. }) => Some(None),
        Err(BandError::Gateway(error)) => return Err(error),
    };
    if let (Some((_, credited)), Some(band)) = (credited, band) {
        let bmi = i32::try_from(*credited).map_err(|_| {
            Error::internal("the Ledger credited more than the wire's int32 carries")
        })?;
        prose.push(' ');
        let mut settlement = vec![(String::from("bmi_dollars"), Json::Number(bmi.to_string()))];
        match band {
            Some(band) => {
                prose.push_str(&strings::settlement(bmi, band.rank, band.percent));
                settlement.push((
                    String::from("band_rank"),
                    Json::Number(band.rank.to_string()),
                ));
                settlement.push((
                    String::from("band_percent"),
                    Json::Number(band.percent.to_string()),
                ));
            }
            None => prose.push_str(&strings::settlement_unbanded(bmi)),
        }
        settlement.push((
            String::from("award_dollars"),
            Json::Number(String::from("0")),
        ));
        return Ok(Some(Json::Object(settlement)));
    }
    Ok(None)
}

/// How a seat's dark beacons are told ([`dark_lines`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DarkTold {
    /// Short of power, the dark beacons shedding draw: the shortfall line.
    Shed,
    /// Short of power by this many kW with every beacon lit, though the dark
    /// beacons shed nothing: lighting them would not close it.
    Unrelieved(i32),
    /// Short of nothing: supply would cover draw with every beacon lit, and
    /// the revive margin holds them dark, or no settle has run since their
    /// load left (decisions-log item 338 (4)).
    Held,
}

/// How `dark` is told: by its shed against its seat's headroom where the
/// record kept one (draw would outrun supply with every beacon lit exactly
/// when the shed passes the headroom), and by the shed's sign where it kept
/// none (a save of format version 13 or older), as the build that wrote it
/// told it (decisions-log item 333).
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the difference does not fit, which
/// neither the sim's own figures nor a record the restore accepted reach
/// (`last_push`'s `check_dark`): refused, not saturated.
fn dark_told(dark: &crate::surface::DarkAtEnd) -> Result<DarkTold, Error> {
    let shed = dark.shed.raw();
    let Some(headroom) = dark.headroom else {
        return Ok(if shed > 0 {
            DarkTold::Shed
        } else {
            DarkTold::Held
        });
    };
    let short_by = shed.checked_sub(headroom.raw()).ok_or_else(|| {
        Error::internal(said!(
            "seat {}'s shed of {} kW less its headroom of {} kW does not fit",
            dark.seat.raw(),
            shed,
            headroom.raw()
        ))
    })?;
    Ok(if short_by <= 0 {
        DarkTold::Held
    } else if shed > 0 {
        DarkTold::Shed
    } else {
        DarkTold::Unrelieved(short_by)
    })
}

/// The calling seat's beacons dark at the segment's end, for
/// [`Surface::get_recap`]: a sentence pushed onto `prose`, and the
/// `shortfall` entry when its grid is short of power, which is when draw
/// would outrun supply with every beacon lit ([`dark_told`]). The entry's
/// `kw` is the shed, as `gp.api.v1.Shortfall` says. A seat whose supply
/// would cover draw with them lit is short of nothing: no shortfall is told,
/// and the sentence names the rule that relights them, with the revive margin
/// `margin_kw` ([`strings::held_dark`]; decisions-log item 333). `None` for a seat with
/// no dark beacon.
///
/// # Errors
///
/// As [`dark_told`].
fn dark_lines(
    dark: Option<&crate::surface::DarkAtEnd>,
    margin_kw: i32,
    prose: &mut String,
) -> Result<Option<Json>, Error> {
    let Some(dark) = dark else {
        return Ok(None);
    };
    let names: Vec<String> = dark
        .ordinals
        .iter()
        .copied()
        .map(pharmakos_sim::tables::own_beacon_name)
        .collect();
    let kw = dark.shed.raw();
    prose.push(' ');
    match dark_told(dark)? {
        DarkTold::Held => {
            prose.push_str(&strings::held_dark(&names, margin_kw));
            return Ok(None);
        }
        DarkTold::Shed => prose.push_str(&strings::shortfall(&names, kw)),
        DarkTold::Unrelieved(short_by) => {
            prose.push_str(&strings::short_unrelieved(&names, short_by));
        }
    }
    Ok(Some(Json::Object(vec![
        (String::from("kw"), Json::Number(kw.to_string())),
        (
            String::from("beacon_ids"),
            Json::Array(names.into_iter().map(Json::String).collect()),
        ),
    ])))
}

/// Why `seat`'s steps found nothing in the segment, pushed onto `prose`: each
/// distinct `step_failed` value once, with how often it happened, in the order
/// it first happened ([`strings::recap_step_failed`]).
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a count past `usize`, which no segment
/// reaches: refused rather than saturated.
fn failure_lines(
    facts: &crate::surface::RecapFacts,
    seat: SeatId,
    prose: &mut String,
) -> Result<(), Error> {
    // Why the seat's steps found nothing, each distinct failure once
    // with how often it happened, in the order it first happened.
    let mut failures: Vec<(i64, NonZeroUsize)> = Vec::new();
    for (_, value) in facts.failures.iter().filter(|(held, _)| *held == seat) {
        match failures.iter_mut().find(|(seen, _)| seen == value) {
            Some((_, times)) => {
                *times = times.checked_add(1).ok_or_else(|| {
                    Error::internal("a step failed more times than a count holds")
                })?;
            }
            None => failures.push((*value, NonZeroUsize::MIN)),
        }
    }
    let mut failures = failures.into_iter();
    for (value, times) in failures.by_ref().take(RECAP_LINES_OF_A_KIND) {
        prose.push(' ');
        prose.push_str(&strings::recap_step_failed(value, times));
    }
    if let Some(more) = NonZeroUsize::new(failures.count()) {
        prose.push(' ');
        prose.push_str(&strings::recap_step_failures_unlisted(
            RECAP_LINES_OF_A_KIND,
            more,
        ));
    }
    Ok(())
}

/// The most lines of one kind a recap's prose lists: the failed steps'
/// sentences, and the Sentries'. A played round tells a handful of each; the
/// bound is for a record read from a save, whose lists are held only to the
/// segment's line count ([`crate::surface::last_push`]), so that one answer
/// stays a page and not the whole record. What is left out is counted and
/// said ([`strings::recap_step_failures_unlisted`],
/// [`strings::recap_sentry_fire_unlisted`]).
const RECAP_LINES_OF_A_KIND: usize = 32;

/// What the calling seat's own Sentries fired on in the segment, for
/// [`Surface::get_recap`]: one sentence a Sentry and card, in the record's
/// order, pushed onto `prose`; or, for a record that holds no count (one read
/// from a save of format version 4), [`strings::Unkept::SentryFire`] pushed
/// onto `unkept`. At most [`RECAP_LINES_OF_A_KIND`] sentences, and then how
/// many more there are.
fn sentry_lines(
    facts: &RecapFacts,
    seat: SeatId,
    prose: &mut String,
    unkept: &mut Vec<strings::Unkept>,
) {
    let Some(rows) = &facts.sentry_fire else {
        unkept.push(strings::Unkept::SentryFire);
        return;
    };
    let mut own = rows.iter().filter(|fire| fire.seat == seat);
    for fire in own.by_ref().take(RECAP_LINES_OF_A_KIND) {
        prose.push(' ');
        prose.push_str(&strings::recap_sentry_fire(
            fire.machine,
            fire.at,
            fire.card,
            fire.reading,
            fire.own,
            fire.other,
        ));
    }
    if let Some(more) = NonZeroUsize::new(own.count()) {
        prose.push(' ');
        prose.push_str(&strings::recap_sentry_fire_unlisted(
            RECAP_LINES_OF_A_KIND,
            more,
        ));
    }
}

/// The calling seat's wards that lost their cover in the segment (M4's
/// surety; decisions-log item 321), for [`Surface::get_recap`]: one sentence
/// for each run of its rows that one guarantor dropped at one moment, in the
/// record's order, at most [`RECAP_LINES_OF_A_KIND`] and a sentence for the
/// rest; or, for a record that holds no list (one read from a save of format
/// version 11 or earlier), [`strings::Unkept::WardDrops`] pushed onto
/// `unkept`.
fn ward_lines(
    facts: &RecapFacts,
    seat: SeatId,
    prose: &mut String,
    unkept: &mut Vec<strings::Unkept>,
) {
    let Some(rows) = &facts.ward_drops else {
        unkept.push(strings::Unkept::WardDrops);
        return;
    };
    let mut moments: Vec<(&crate::surface::WardDrop, Vec<String>)> = Vec::new();
    for row in rows.iter().filter(|row| row.seat == seat) {
        let ward = pharmakos_sim::tables::own_beacon_name(row.ward);
        match moments.last_mut() {
            Some((first, wards))
                if (first.after, first.guarantor, first.fell)
                    == (row.after, row.guarantor, row.fell) =>
            {
                wards.push(ward);
            }
            _ => moments.push((row, vec![ward])),
        }
    }
    let total = moments.len();
    for (first, wards) in moments.iter().take(RECAP_LINES_OF_A_KIND) {
        prose.push(' ');
        prose.push_str(&strings::recap_ward_drop(
            &pharmakos_sim::tables::own_beacon_name(first.guarantor),
            first.fell,
            Ms::from_ticks(first.after),
            wards,
        ));
    }
    if let Some(more) = NonZeroUsize::new(total.saturating_sub(RECAP_LINES_OF_A_KIND)) {
        prose.push(' ');
        prose.push_str(&strings::recap_ward_drops_unlisted(
            RECAP_LINES_OF_A_KIND,
            more,
        ));
    }
}

/// The first page of a kind of the recap's study lines, and how many more
/// there are ([`study_recap_lines`]).
pub(super) fn study_page<T>(mut all: Vec<T>) -> (Vec<T>, usize) {
    let more = all.len().saturating_sub(RECAP_LINES_OF_A_KIND);
    all.truncate(RECAP_LINES_OF_A_KIND);
    (all, more)
}

/// The calling seat's own study in the segment and at its settlement (M5's
/// `study4`; `study.md` section 4), for [`Surface::get_recap`], grouped as
/// the recap tells it: what the Ledger entered on each line, then the clean
/// books, the challenges passed, the countersigns and the benches that
/// closed, each one sentence naming at most [`RECAP_LINES_OF_A_KIND`] Stakes
/// or benches and counting the rest, so that one answer stays a page however
/// large a record a save holds; or, for a record that holds no list (one
/// read from a save of format version 12 or earlier),
/// [`strings::Unkept::Study`] pushed onto `unkept`. A seat's entries are one
/// a line ([`crate::surface::last_push`]'s check), so they need no bound.
fn study_recap_lines(
    facts: &RecapFacts,
    seat: SeatId,
    prose: &mut String,
    unkept: &mut Vec<strings::Unkept>,
) {
    use crate::surface::StudyNote;
    use pharmakos_sim::study::Line;
    let Some(rows) = &facts.study else {
        unkept.push(strings::Unkept::Study);
        return;
    };
    let own: Vec<&StudyNote> = rows.iter().filter(|row| row.seat() == seat).collect();
    let name = |stake: Option<u32>| stake.map(pharmakos_sim::tables::own_beacon_name);
    let mut said: Vec<String> = Vec::new();
    for row in &own {
        if let StudyNote::Entered {
            line, proof, steps, ..
        } = **row
        {
            said.push(strings::recap_study_entered(line, proof, steps));
        }
    }
    let (books, more) = study_page(
        own.iter()
            .filter_map(|row| match **row {
                StudyNote::CleanBook { stake, proof, .. } => Some((name(stake), proof)),
                _ => None,
            })
            .collect::<Vec<(Option<String>, u64)>>(),
    );
    if !books.is_empty() {
        let books: Vec<(Option<&str>, u64)> = books
            .iter()
            .map(|(stake, proof)| (stake.as_deref(), *proof))
            .collect();
        said.push(strings::recap_clean_books(&books, more));
    }
    let (challenges, more) = study_page(
        own.iter()
            .filter_map(|row| match **row {
                StudyNote::Challenges {
                    stake,
                    passed,
                    kept,
                    ..
                } => Some((name(stake), passed, kept)),
                _ => None,
            })
            .collect::<Vec<(Option<String>, u32, u32)>>(),
    );
    if !challenges.is_empty() {
        let challenges: Vec<(Option<&str>, u32, u32)> = challenges
            .iter()
            .map(|(stake, passed, kept)| (stake.as_deref(), *passed, *kept))
            .collect();
        said.push(strings::recap_challenges(&challenges, more));
    }
    let (countersigns, more) = study_page(
        own.iter()
            .filter_map(|row| match **row {
                StudyNote::Countersigned { stake, proof, .. } => Some((name(stake), proof)),
                _ => None,
            })
            .collect::<Vec<(Option<String>, u64)>>(),
    );
    if !countersigns.is_empty() {
        let countersigns: Vec<(Option<&str>, u64)> = countersigns
            .iter()
            .map(|(stake, proof)| (stake.as_deref(), *proof))
            .collect();
        said.push(strings::recap_countersigned(&countersigns, more));
    }
    let (closed, more) = study_page(
        own.iter()
            .filter_map(|row| match **row {
                StudyNote::BenchLost {
                    stake,
                    line,
                    times,
                    loose,
                    ..
                } => Some((name(stake), line, times, loose)),
                _ => None,
            })
            .collect::<Vec<(Option<String>, Line, u32, u64)>>(),
    );
    if !closed.is_empty() {
        let closed: Vec<(Option<&str>, Line, u32, u64)> = closed
            .iter()
            .map(|(stake, line, times, loose)| (stake.as_deref(), *line, *times, *loose))
            .collect();
        said.push(strings::recap_benches_closed(&closed, more));
    }
    for sentence in said {
        prose.push(' ');
        prose.push_str(&sentence);
    }
}

/// The calling seat's own side of tampering in the segment (M6's `tamp4a`;
/// `study.md` section 4), for [`Surface::get_recap`], in the order it was
/// told: its commander's work at an enemy's, done or broken; each mark against
/// its own Stakes and each scan of one; at most [`RECAP_LINES_OF_A_KIND`]
/// sentences and then how many more there are; and its Stakes still in doubt
/// as the segment ended. Or, for a record that holds none (one read from a
/// save of format version 14 or earlier), [`strings::Unkept::Tampering`]
/// pushed onto `unkept`. Another seat's rows are never counted.
fn tamper_recap_lines(
    facts: &RecapFacts,
    seat: SeatId,
    prose: &mut String,
    unkept: &mut Vec<strings::Unkept>,
) {
    use crate::surface::TamperTold;
    let Some(tampering) = &facts.tampering else {
        unkept.push(strings::Unkept::Tampering);
        return;
    };
    let mut own = tampering.notes.iter().filter(|note| note.seat == seat);
    for note in own.by_ref().take(RECAP_LINES_OF_A_KIND) {
        let stake = note.stake.map(if note.told.is_own_stake() {
            pharmakos_sim::tables::own_beacon_name
        } else {
            pharmakos_sim::tables::foreign_beacon_name
        });
        let (stake, when) = (stake.as_deref(), Ms::from_ticks(note.after));
        prose.push(' ');
        prose.push_str(&match note.told {
            TamperTold::Done(stripped) => {
                strings::recap_tamper_done(stripped, stake, note.at, when)
            }
            TamperTold::Broken(broken) => strings::recap_tamper_broken(broken, stake, when),
            TamperTold::Marked(mark) => strings::recap_marked(mark, stake, note.at, when),
            TamperTold::Scanned(found) => strings::recap_scanned(found, stake, when),
        });
    }
    if let Some(more) = NonZeroUsize::new(own.count()) {
        prose.push(' ');
        prose.push_str(&strings::recap_tampering_unlisted(
            RECAP_LINES_OF_A_KIND,
            more,
        ));
    }
    let (doubt, more) = study_page(
        tampering
            .doubt
            .iter()
            .filter(|(held, _)| *held == seat)
            .map(|(_, stake)| pharmakos_sim::tables::own_beacon_name(*stake))
            .collect::<Vec<String>>(),
    );
    if !doubt.is_empty() {
        prose.push(' ');
        prose.push_str(&strings::recap_in_doubt(doubt, more));
    }
}

/// What the calling seat was told in the segment later than it was seen (M7's
/// `sense2`; `docs/design/sensing.md`, section 7), for [`Surface::get_recap`]: a
/// sentence a report in the order it was told, at most
/// [`RECAP_LINES_OF_A_KIND`] and then how many more; or, for a record that
/// holds no list (one read from a save of format version 15 or earlier),
/// [`strings::Unkept::Reports`] pushed onto `unkept`.
fn late_report_lines(
    facts: &RecapFacts,
    seat: SeatId,
    prose: &mut String,
    unkept: &mut Vec<strings::Unkept>,
) {
    use crate::surface::Reported;
    let Some(reports) = &facts.reports else {
        unkept.push(strings::Unkept::Reports);
        return;
    };
    let mut own = reports.iter().filter(|report| report.seat == seat);
    for report in own.by_ref().take(RECAP_LINES_OF_A_KIND) {
        let times = |several| strings::ReportTimes {
            told: report.told_ms,
            seen: report.seen_ms,
            several,
        };
        prose.push(' ');
        prose.push_str(&match report.what {
            Reported::Found(at) => strings::recap_found_late(times(false), at),
            Reported::Refreshed(looks) => {
                strings::recap_refreshed_late(times(looks.get() > 1), looks.get())
            }
        });
    }
    if let Some(more) = NonZeroUsize::new(own.count()) {
        prose.push(' ');
        prose.push_str(&strings::recap_reports_unlisted(
            RECAP_LINES_OF_A_KIND,
            more,
        ));
    }
}

/// A row of units still out: its Stake's ordinal, their kind, how many, and how long ago the first left.
type UnitOut = (u32, UnitKind, u32, u32);

/// The calling seat's own units that are out in a Lull (M7's `sense2`;
/// `docs/design/sensing.md`, sections 3.2 and 7): a row a home Stake and kind,
/// by the Stake's ordinal and then the kind, with how many and how long ago
/// the first of them left, in game milliseconds.
///
/// A unit is out when it was not in touch on the match's last tick: the sim
/// keeps the tick each last was ([`pharmakos_sim::reports::LastReport::left`]),
/// whatever list it was given since. A commander has no row there. **A unit
/// that has fallen is not counted**, and nothing here says that one has: in a
/// Lull a seat knows its own units and in what state they are (decisions-log
/// item 351 (4)), so its other reads already show it the ones that stand, and
/// a fallen one counted as out would be told apart by not being among them.
/// Asked in a Lull only, so a loss its seat has not been told in a Push is
/// told by no answer of this.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a living unit with no row, kind or
/// standing home, which no tick leaves a seat still in the match.
fn units_out(world: &World, seat: SeatId) -> Result<Vec<UnitOut>, Error> {
    let now = world.tick().raw();
    let units = world.units();
    let mut out: BTreeMap<(u32, u8), (UnitKind, u32, u32)> = BTreeMap::new();
    for report in world.last_reports().rows() {
        if report.seat != seat.raw() || report.lost || report.left >= now {
            continue;
        }
        let missing = || {
            Error::internal(said!(
                "unit {} is out and has no row, kind or home that stands",
                report.unit
            ))
        };
        let row = units
            .row_of(UnitId::new(report.unit))
            .map_err(|_| missing())?;
        let kind = UnitKind::from_id(report.kind).ok_or_else(missing)?;
        let home = units
            .home(row)
            .and_then(|home| AssetId::of_beacon(home).ok())
            .and_then(|home| crate::surface::standing_ordinal(world, home.raw()))
            .ok_or_else(missing)?;
        let (_, count, earliest) = out
            .entry((home, report.kind))
            .or_insert((kind, 0, report.left));
        *count = count
            .checked_add(1)
            .ok_or_else(|| Error::internal("more units are out than a count holds"))?;
        *earliest = report.left.min(*earliest);
    }
    out.into_iter()
        .map(|((home, _), (kind, count, earliest))| Ok((home, kind, count, age_ms(now, earliest)?)))
        .collect()
}

/// [`units_out`]'s rows as the briefing's prose says them, a page of them.
fn units_out_sentence(rows: &[(u32, UnitKind, u32, u32)]) -> Option<String> {
    let named = rows
        .iter()
        .map(|(home, kind, count, longest)| {
            let home = pharmakos_sim::tables::own_beacon_name(*home);
            (home, *kind, *count, *longest)
        })
        .collect::<Vec<(String, UnitKind, u32, u32)>>();
    let (listed, more) = study_page(named);
    strings::units_out(&listed, more)
}

/// [`units_out`]'s rows as the wire tells them (`GetBriefingResponse.units_out`).
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a time past the wire's `int32`.
fn told_units_out(rows: &[(u32, UnitKind, u32, u32)]) -> Result<Vec<Json>, Error> {
    rows.iter()
        .map(|(home, kind, count, longest)| {
            Ok(Json::Object(vec![
                (
                    String::from("beacon_id"),
                    Json::String(pharmakos_sim::tables::own_beacon_name(*home)),
                ),
                (
                    String::from("subtype"),
                    Json::String(view::unit_subtype(*kind).to_owned()),
                ),
                (String::from("count"), Json::Number(count.to_string())),
                (String::from("longest_out_ms"), wire_age(*longest)?),
            ]))
        })
        .collect()
}

/// An age in game milliseconds as the wire's `int32` holds one.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for one past it, never clamped.
pub(crate) fn wire_age(age_ms: u32) -> Result<Json, Error> {
    let age = i32::try_from(age_ms).map_err(|_| {
        Error::internal(said!(
            "a sighting {} ms old does not fit the wire's int32 age",
            age_ms
        ))
    })?;
    Ok(Json::Number(age.to_string()))
}

/// The age at which a look stops being fresh, in game milliseconds: its step
/// is then a minute ([`age_step`]).
///
/// A constant and not a rules row, as the two after it are: a step changes only
/// a drawing, and a row would move the rules hash.
///
/// PLACEHOLDER: a look is a minute old from 60 000 ms — owner, at S4's stage demo.
const A_MINUTE_MS: u32 = 60_000;

/// The age at which a look's step turns from a minute to three.
///
/// PLACEHOLDER: a look is three minutes old from 180 000 ms — owner, at S4's stage demo.
const THREE_MINUTES_MS: u32 = 180_000;

/// The age at which a look's step turns from three minutes to older, the last.
///
/// PLACEHOLDER: a look is older from 300 000 ms — owner, at S4's stage demo.
const OLDER_MS: u32 = 300_000;

const _: () = assert!(
    A_MINUTE_MS < THREE_MINUTES_MS && THREE_MINUTES_MS < OLDER_MS,
    "the steps turn in order"
);

/// How old a look `age_ms` old is, as a client draws it (M7's `sense2-seen`):
/// each step from its own boundary on, and not before.
pub(super) const fn age_step(age_ms: u32) -> AgeStep {
    if age_ms < A_MINUTE_MS {
        AgeStep::Fresh
    } else if age_ms < THREE_MINUTES_MS {
        AgeStep::AMinute
    } else if age_ms < OLDER_MS {
        AgeStep::ThreeMinutes
    } else {
        AgeStep::Older
    }
}

/// `age_step`, written beside every age a client draws a thing by.
pub(crate) fn push_step(age_ms: u32, entries: &mut Vec<(String, Json)>) {
    entries.push(step_field(age_step(age_ms)));
}

/// `age_step` as the wire writes it.
pub(super) fn step_field(step: AgeStep) -> (String, Json) {
    (
        String::from("age_step"),
        Json::String(pharmakos_proto::scope::wire_name(
            AGE_STEP_ENUM,
            step.as_str_name(),
        )),
    )
}

/// How a seat holds one look of another seat's thing: how long ago it was
/// seen, how long ago the seat was told it, and whether it is unconfirmed
/// (`docs/design/sensing.md`, sections 3.3 and 7). Where an unconfirmed look
/// has a trusted, older one kept beside it, this is the unconfirmed one, which
/// is the newer; what stands still has one place, so the two agree on where.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct HeldLook {
    /// Game milliseconds since it was last seen; 0 in live vision.
    pub(crate) seen_ms: u32,
    /// Game milliseconds since the seat was told that look, never more than
    /// `seen_ms`; the same in live vision.
    pub(crate) told_ms: u32,
    /// Whether the look is unconfirmed.
    pub(crate) unconfirmed: bool,
}

impl HeldLook {
    /// A look taken now, and trusted.
    pub(crate) const NOW: HeldLook = HeldLook {
        seen_ms: 0,
        told_ms: 0,
        unconfirmed: false,
    };

    /// How `seat` holds the thing `asset` in its live vision now: at no age,
    /// and with the word its picture holds of it, the last a sensor that tells
    /// the seat had. Two sights are the seat's own and need no word of a
    /// Stake's: its commander's, which is drawn as it happens and joins the
    /// picture later (decisions-log item 360 (4)), and a seat's whose fog is
    /// lifted.
    pub(crate) fn live(surface: &Surface, seat: SeatId, asset: AssetId) -> Result<HeldLook, Error> {
        let world = surface.host()?.world();
        let table = world.sightings();
        let by_a_stake = table
            .slot_of(seat, asset.raw())
            .and_then(|slot| table.look(slot))
            .is_some_and(|look| look.is_unconfirmed());
        let by_the_commander = || {
            world
                .commander_of(seat)
                .and_then(|commander| AssetId::of_unit(commander).ok())
                .and_then(|commander| world.sensor_of(commander))
                .zip(world.asset_target(asset.raw()))
                .is_some_and(|(eyes, target)| world.sensor_sees(&eyes, target))
        };
        Ok(HeldLook {
            unconfirmed: by_a_stake && !surface.fog.unfogged(seat) && !by_the_commander(),
            ..HeldLook::NOW
        })
    }

    /// How long ago the seat was told, where that is later than it was seen.
    pub(crate) fn told_later(self) -> Option<u32> {
        (self.told_ms != self.seen_ms).then_some(self.told_ms)
    }

    /// `sighting_age_ms`, written wherever another seat's thing is told.
    ///
    /// # Errors
    ///
    /// As [`wire_age`].
    pub(crate) fn push_seen(self, entries: &mut Vec<(String, Json)>) -> Result<(), Error> {
        entries.push((String::from("sighting_age_ms"), wire_age(self.seen_ms)?));
        Ok(())
    }

    /// `told_age_ms`, written only where it differs from the seen age, and
    /// `unconfirmed`, written only where true.
    ///
    /// # Errors
    ///
    /// As [`wire_age`].
    pub(crate) fn push_told(self, entries: &mut Vec<(String, Json)>) -> Result<(), Error> {
        if let Some(told) = self.told_later() {
            entries.push((String::from("told_age_ms"), wire_age(told)?));
        }
        if self.unconfirmed {
            entries.push((String::from("unconfirmed"), Json::Bool(true)));
        }
        Ok(())
    }
}

/// `get_briefing`'s `own_fire` (M5's `study3`): what the seat's own fire hit
/// of its own in the last Push, from the record the recap reads. `fire_opened` is
/// every time one of its guns opened fire on a unit of its own (its rows of
/// the record's gun fire, [`crate::surface::SentryFire::own`]), and `blast_hits` every asset
/// of its own a blast of its shells held ([`crate::surface::BlastOwn::hits`]). `None`, left
/// out, before the first Push has ended (no record), for a record that holds
/// no count of either (one read from a save of format version 9 or
/// earlier), and where the bus dropped events in that Push, since a count
/// would then be short: never a 0 that was not counted.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a sum past a `uint32`, which no Push
/// reaches: the counts are of events a bounded bus carried.
fn own_fire(facts: Option<&RecapFacts>, seat: SeatId) -> Result<Option<Json>, Error> {
    let Some(facts) = facts else {
        return Ok(None);
    };
    let (Some(fire), Some(blasts)) = (&facts.sentry_fire, &facts.blast_own) else {
        return Ok(None);
    };
    if facts.dropped > 0 {
        return Ok(None);
    }
    let past = || Error::internal("the seat's own fire counts past a uint32");
    let fire_opened = fire
        .iter()
        .filter(|row| row.seat == seat)
        .try_fold(0_u32, |sum, row| sum.checked_add(row.own))
        .ok_or_else(past)?;
    let blast_hits = blasts
        .iter()
        .filter(|row| row.seat == seat)
        .try_fold(0_u32, |sum, row| sum.checked_add(row.hits))
        .ok_or_else(past)?;
    Ok(Some(Json::Object(vec![
        (
            String::from("fire_opened"),
            Json::Number(fire_opened.to_string()),
        ),
        (
            String::from("blast_hits"),
            Json::Number(blast_hits.to_string()),
        ),
    ])))
}

/// What the calling seat's own shells' blasts hit of its own in the segment
/// (M3; decisions-log item 301 (4)), for [`Surface::get_recap`]: one
/// sentence an armament, in the record's order; or, for a record that holds
/// no count (one read from a save of format version 9 or earlier),
/// [`strings::Unkept::BlastOwn`] pushed onto `unkept`. A seat has at most one
/// row an armament, so the lines are bounded by the armaments this build
/// names.
fn blast_lines(
    facts: &RecapFacts,
    seat: SeatId,
    prose: &mut String,
    unkept: &mut Vec<strings::Unkept>,
) {
    let Some(rows) = &facts.blast_own else {
        unkept.push(strings::Unkept::BlastOwn);
        return;
    };
    for blast in rows.iter().filter(|blast| blast.seat == seat) {
        prose.push(' ');
        prose.push_str(&strings::recap_blast_own(
            blast.armament,
            blast.shells,
            blast.hits,
        ));
    }
}

/// What [`Surface::map_features`] tells a seat of its travel to each
/// feature: the walks priced over the frozen planning world in a Lull, or
/// nothing at all in any other phase.
enum Travel {
    /// Outside a Lull: neither `travel_ms` nor `reachable` is written.
    Withheld,
    /// In a Lull: every feature the commander's walk reaches, with its walk;
    /// a feature not listed is unreachable.
    Priced(Vec<(usize, pharmakos_sim::pathing::estimate::ServedWalk)>),
}

/// The calling seat's own tally for [`Surface::get_recap`], from the counters
/// the recap's facts hold for it, less the `untold` losses it was not told of
/// ([`Surface::untold_in_the_recap`]) and the `credit` it was not told of
/// ([`Surface::untold_credit`]), with its sentence pushed onto `prose`.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a seat the facts hold no tally for,
/// and as [`tally_json`].
fn own_tally(
    facts: &RecapFacts,
    seat: SeatId,
    (ended, untold): (bool, u32),
    credit: crate::held::Credits,
    prose: &mut String,
) -> Result<Json, Error> {
    let mut tally = facts
        .tallies
        .iter()
        .find(|(held, _)| *held == seat)
        .map(|(_, tally)| *tally)
        .ok_or_else(|| {
            Error::internal(said!("the recap holds no tally for seat {}", seat.raw()))
        })?;
    tally.losses = tally.losses.checked_sub(untold).ok_or_else(|| {
        Error::internal(said!(
            "seat {} has {} losses it was not told of and {} in all",
            seat.raw(),
            untold,
            tally.losses
        ))
    })?;
    let past = || {
        Error::internal(said!(
            "seat {} has more credit it was not told of than it was credited with",
            seat.raw()
        ))
    };
    tally.kills = tally.kills.checked_sub(credit.kills).ok_or_else(past)?;
    tally.shared_kills = tally
        .shared_kills
        .checked_sub(credit.shared)
        .ok_or_else(past)?;
    let destroyed = tally
        .destroyed
        .raw()
        .checked_sub(credit.value)
        .ok_or_else(past)?;
    tally.destroyed = pharmakos_sim::math::quantity::Money::new(destroyed);
    let (json, destroyed) = tally_json(tally)?;
    prose.push(' ');
    prose.push_str(&strings::recap_tally(
        tally.kills,
        tally.shared_kills,
        destroyed,
        tally.losses,
        ended,
    ));
    Ok(json)
}

/// The per-beacon detail `get_beacon` tells about one of the seat's own
/// beacons (`GetBeaconResponse` fields 3 to 6 and 16; the register's X-17), read off
/// the hosted world's own columns for the beacon in `row`, whose writ is
/// `mandate`.
///
/// * **`mandate`**, lower case (decisions-log item 80), left out on a beacon
///   with none.
/// * **`settings`**, one `gp.api.v1.BeaconSettingRow` per setting the writ
///   holds a value for, in the schema's field order: the common two first
///   (`roe`, `retreat_hp_pct`), then the writ's own. Each row's pointer is the
///   setting's inside `gp.v1.MandateSettings`, its title and shape are the
///   vocabulary's for that field ([`pharmakos_plan_core::vocabulary`]), so a
///   setting is drawn and edited as a picker's parameter is, and its value is
///   JSON text in the playbook's canonical spelling. Each row shows the
///   setting's **effective** value, the one the sim reads (S3's `gwr` review,
///   item 7): an unset `roe` as its writ's (`Roe::of_setting`), an unset
///   engagement radius, pursue, retarget, after-action or wave count as the
///   sim's own reading of it (`engagement_reading`, `pursue_reading`,
///   `retarget_reading`, `after_reading`, `waves_reading`), as the seam
///   choice and the terraform already were. An Attack's launch and retreat
///   triggers, which are off rather than defaulted when unwritten, have a row
///   only when written. A list (each is a row of `lists` below) and an Attack's
///   target and staging point, which no one shape describes or which the sim
///   holds resolved, have no row.
/// * **`build_targets`**, a Build beacon's targets in the Quartermaster's
///   order, each a `gp.v1.BuildTarget`: its blueprint, its anchor as it was
///   written (a voxel, `on` a named feature, or `on` the nearest vent, its
///   rank in the wire's lower case), its rotation, its order and, for a wall,
///   its `wall_box`.
/// * **`lists`** (field 16; S3's `edlists`), the one list the writ holds,
///   whatever it holds, empty included, as a `gp.api.v1.BeaconListRow`
///   ([`list_facts`], [`list_row`]); none for Mine or no writ.
///
/// With `last_told`, the seat is told its own things by their last reports:
/// the rows that went with a Stake whose fall it was not told are answered
/// where they stood.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when a column lacks the row, or holds a
/// value the schema does not name.
fn beacon_detail(
    world: &pharmakos_sim::world::World,
    row: usize,
    mandate: pharmakos_sim::seams::MandateKind,
    last_told: Option<&crate::own::LastTold>,
) -> Result<Vec<(String, Json)>, Error> {
    use pharmakos_sim::seams::MandateKind;
    let beacons = world.beacons();
    let missing = |name: &str| {
        Error::internal(said!(
            "the beacon table has no {} in row {}",
            pharmakos_proto::json::grammar::quoted(name),
            row
        ))
    };
    let id = pharmakos_sim::tables::BeaconId::new(
        beacons
            .ids()
            .get(row)
            .copied()
            .ok_or_else(|| missing("id"))?,
    );
    let mut settings = Settings::new()?;
    let common = beacons
        .commons()
        .get(row)
        .copied()
        .ok_or_else(|| missing("common settings"))?;
    let roe = pharmakos_sim::world::Roe::of_setting(common.roe, mandate).ok_or_else(|| {
        Error::internal(said!(
            "the beacon table holds rules of engagement {}, which the sim does not name",
            common.roe
        ))
    })?;
    let roe = match roe {
        pharmakos_sim::world::Roe::Hold => "HOLD_FIRE",
        pharmakos_sim::world::Roe::Return => "RETURN_FIRE",
        pharmakos_sim::world::Roe::Free => "FREE_FIRE",
    };
    settings.word("", "/roe", "gp.v1.MandateSettings.Roe", roe)?;
    settings.number("", "/retreat_hp_pct", common.retreat_hp_pct)?;
    match mandate {
        MandateKind::None => {}
        MandateKind::Build => build_rows(beacons, row, &mut settings)?,
        MandateKind::Defend => defend_rows(world, id, &mut settings)?,
        MandateKind::Attack => attack_rows(world, id, &mut settings)?,
        MandateKind::Survey => {
            let scouts = beacons
                .scout_counts()
                .get(row)
                .copied()
                .ok_or_else(|| missing("scout count"))?;
            settings.number("survey", "/scout_count", scouts)?;
        }
        MandateKind::Mine => mine_rows(beacons, row, &mut settings)?,
    }
    let mut out = Vec::new();
    let wire = view::mandate_of(mandate);
    if wire != pharmakos_proto::gp::v1::beacon_filter::MandateKind::Unspecified {
        out.push((
            String::from("mandate"),
            Json::String(pharmakos_proto::scope::wire_name(
                "gp.v1.BeaconFilter.MandateKind",
                wire.as_str_name(),
            )),
        ));
    }
    if !settings.rows.is_empty() {
        out.push((String::from("settings"), Json::Array(settings.rows)));
    }
    if mandate == MandateKind::Build {
        let targets = build_targets(world, id, last_told)?;
        if !targets.is_empty() {
            // One sentence per target, in its order, from plan-core's words
            // for a Build target (S3's `fixq`, item 6), read off the target
            // as the wire carries it, so the sentence and the JSON beside it
            // cannot say two things.
            // A target that waits says why, in a second sentence from the
            // gateway's words (decisions-log item 246).
            let lines = targets
                .iter()
                .map(|(target, wait)| {
                    let canonical = canonical_enums("gp.v1.BuildTarget", target)?;
                    pharmakos_proto::json::decode_json::<pharmakos_proto::gp::v1::BuildTarget>(
                        &canonical,
                    )
                    .map(|target| {
                        let line = pharmakos_plan_core::render::target_line(&target);
                        Json::String(match wait {
                            Some(reason) => crate::strings::target_waits_line(&line, *reason),
                            None => line,
                        })
                    })
                    .map_err(|error| {
                        Error::internal(said!(
                            "a Build target this gateway wrote does not decode: {}",
                            pharmakos_proto::json::grammar::Said::engine_error(&error)
                        ))
                    })
                })
                .collect::<Result<Vec<Json>, Error>>()?;
            let targets = targets.into_iter().map(|(target, _)| target).collect();
            out.push((String::from("build_targets"), Json::Array(targets)));
            out.push((String::from("build_target_lines"), Json::Array(lines)));
        }
    }
    if let Some(list) = list_facts(world, id, mandate, last_told)? {
        out.push((String::from("lists"), Json::Array(vec![list_row(list)])));
    }
    Ok(out)
}

/// One list of a beacon's mandate, its facts composed once by [`list_facts`]
/// and written to the wire by [`list_row`] alone (S3's `edlists`): the wire's
/// shape is the one thin last step, so a change of it touches that function
/// and the client's reader, and nothing that reads the world.
#[derive(Debug)]
struct ListFacts {
    /// Which list, which names its pointer, its clear's and its words.
    list: pharmakos_plan_core::render::BeaconList,
    /// One sentence per entry, in the order the sim reads the list.
    entry_lines: Vec<String>,
}

/// The list beacon `id`, of writ `mandate`, holds, as the sim holds it now,
/// or `None` for a writ that holds none (Mine, or no writ):
///
/// * a Build beacon's protected areas and a Survey beacon's probe areas, its
///   rows of the target table of that kind, in the table's order (the order
///   they were written in), each by its columns;
/// * a Defend beacon's protect list: the seat's commander first when the list
///   holds it (the escort, which the guards serve first), then each protected
///   beacon in list order by its name, as the seat names its own beacons; a
///   beacon that died has left the list (`DefendTable::forget`), but for one
///   whose fall `last_told` says the seat was not told, which keeps its place;
/// * an Attack beacon's avoid areas, in list order, each by its columns.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when a table lacks a row the list names:
/// a Defend beacon with no Defend row, or a protected beacon the beacon table
/// does not hold.
fn list_facts(
    world: &pharmakos_sim::world::World,
    id: pharmakos_sim::tables::BeaconId,
    mandate: pharmakos_sim::seams::MandateKind,
    last_told: Option<&crate::own::LastTold>,
) -> Result<Option<ListFacts>, Error> {
    use pharmakos_plan_core::render::{self, BeaconList};
    use pharmakos_sim::tables::TargetKind;
    let Some(list) = BeaconList::of(mandate) else {
        return Ok(None);
    };
    let areas = |kind: TargetKind| -> Vec<String> {
        let targets = world.targets();
        targets
            .beacons()
            .iter()
            .zip(targets.kinds())
            .zip(targets.areas())
            .filter(|((owner, held), _)| **owner == id && **held == kind.id())
            .map(|(_, area)| render::area_line(area.min_column(), area.max_column()))
            .collect()
    };
    let entry_lines = match list {
        BeaconList::ProtectedAreas => areas(TargetKind::Protected),
        BeaconList::ProbeAreas => areas(TargetKind::Probe),
        BeaconList::AvoidAreas => world
            .attack()
            .avoid_of(id)
            .map(|area| render::area_line(area.min_column(), area.max_column()))
            .collect(),
        BeaconList::Protect => {
            let defend = world.defend();
            let row = defend.row_of(id).ok_or_else(|| {
                Error::internal(said!(
                    "the Defend table has no row for Defend beacon {}",
                    id.raw()
                ))
            })?;
            let beacons = world.beacons();
            let mut names = Vec::new();
            for protected in defend.protected_by(id) {
                let ordinal = beacons
                    .row_of(protected)
                    .ok()
                    .and_then(|at| beacons.ordinals().get(at.index()).copied())
                    .ok_or_else(|| {
                        Error::internal(said!(
                            "the protect list names beacon {}, which the beacon table does not hold",
                            protected.raw()
                        ))
                    })?;
                names.push(pharmakos_sim::tables::own_beacon_name(ordinal));
            }
            if let Some(last_told) = last_told {
                for (place, protected) in last_told.fallen_protected_by(id) {
                    let name = told_stake_name(last_told, protected)?;
                    names.insert(place.min(names.len()), name);
                }
            }
            let mut lines = Vec::new();
            if row.settings.escort {
                lines.push(render::protected_commander_line());
            }
            lines.extend(names.iter().map(|name| render::protected_beacon_line(name)));
            lines
        }
    };
    Ok(Some(ListFacts { list, entry_lines }))
}

/// `facts` as a `gp.api.v1.BeaconListRow` on the wire: the one place the
/// list's wire shape is written.
fn list_row(facts: ListFacts) -> Json {
    let ListFacts { list, entry_lines } = facts;
    let text = |value: &str| Json::String(value.to_owned());
    let mut row = vec![
        (String::from("pointer"), text(list.pointer())),
        (String::from("title"), text(list.title())),
    ];
    // What a client may offer is decided here (fix pass 1, W1): the clear's
    // words only beside entries, the empty list's word only with none, so the
    // client draws what was sent and tests nothing about the list.
    let has_entries = !entry_lines.is_empty();
    if has_entries {
        row.push((
            String::from("entry_lines"),
            Json::Array(entry_lines.into_iter().map(Json::String).collect()),
        ));
    }
    row.push((String::from("clear_pointer"), text(list.clear_pointer())));
    if has_entries {
        row.push((String::from("clear_title"), text(list.clear_title())));
    } else {
        row.push((
            String::from("empty_title"),
            text(pharmakos_plan_core::strings::LIST_EMPTY),
        ));
    }
    Json::Object(row)
}

/// `value`, read as the message `full_name`, with every enum value this
/// gateway spelt lower case on the wire (decisions-log item 80) spelt back as
/// the schema spells it, so a message this gateway wrote decodes (S3's
/// `fixq`: `get_beacon`'s target lines read the targets as written).
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for an enum value the schema does not
/// name: this gateway writing a spelling it cannot read back.
pub(crate) fn canonical_enums(full_name: &str, value: &Json) -> Result<Json, Error> {
    use pharmakos_proto::descriptor::{self, ScalarKind};
    let (Some(message), Json::Object(entries)) = (descriptor::schema().message(full_name), value)
    else {
        return Ok(value.clone());
    };
    let one = |kind: ScalarKind, type_name: &str, item: &Json| match (kind, item) {
        (ScalarKind::Enum, Json::String(wire)) => {
            pharmakos_proto::scope::from_wire_name(type_name, wire)
                .map(Json::String)
                .ok_or_else(|| {
                    Error::internal(said!(
                        "this gateway wrote {} for {}, which the schema does not name",
                        pharmakos_proto::json::grammar::quoted(wire),
                        pharmakos_proto::json::grammar::quoted(type_name)
                    ))
                })
        }
        (ScalarKind::Message, Json::Object(_)) => canonical_enums(type_name, item),
        _ => Ok(item.clone()),
    };
    let mut out = Vec::with_capacity(entries.len());
    for (key, entry) in entries {
        let converted = match message.field_by_name(key) {
            Some(field) => match entry {
                Json::Array(items) if field.repeated => Json::Array(
                    items
                        .iter()
                        .map(|item| one(field.kind, &field.type_name, item))
                        .collect::<Result<Vec<Json>, Error>>()?,
                ),
                other => one(field.kind, &field.type_name, other)?,
            },
            None => entry.clone(),
        };
        out.push((key.clone(), converted));
    }
    Ok(Json::Object(out))
}

/// A Build beacon's settings rows.
///
/// # Errors
///
/// As [`beacon_detail`].
fn build_rows(
    beacons: &pharmakos_sim::tables::BeaconTable,
    row: usize,
    settings: &mut Settings,
) -> Result<(), Error> {
    let missing = |what: &str| {
        Error::internal(said!(
            "the beacon detail has no {} for its beacon",
            pharmakos_proto::json::grammar::quoted(what)
        ))
    };
    let site = beacons
        .sites()
        .get(row)
        .copied()
        .ok_or_else(|| missing("site"))?
        .settings;
    settings.number("build", "/repair_threshold_pct", site.repair_threshold_pct)?;
    settings.boolean("build", "/rebuild_destroyed", site.rebuild_destroyed)?;
    let terraform = match site.terraform {
        pharmakos_sim::site::Terraform::None => "NONE",
        pharmakos_sim::site::Terraform::Fill => "FILL",
        pharmakos_sim::site::Terraform::Dig => "DIG",
        pharmakos_sim::site::Terraform::Both => "BOTH",
    };
    settings.word(
        "build",
        "/terraform",
        "gp.v1.BuildSettings.Terraform",
        terraform,
    )?;
    Ok(())
}

/// A Defend beacon's settings rows.
///
/// # Errors
///
/// As [`beacon_detail`].
fn defend_rows(
    world: &pharmakos_sim::world::World,
    id: pharmakos_sim::tables::BeaconId,
    settings: &mut Settings,
) -> Result<(), Error> {
    let missing = |what: &str| {
        Error::internal(said!(
            "the beacon detail has no {} for its beacon",
            pharmakos_proto::json::grammar::quoted(what)
        ))
    };
    let defend = world
        .defend()
        .row_of(id)
        .ok_or_else(|| missing("Defend row"))?
        .settings;
    settings.number(
        "defend",
        "/engagement_radius_pct",
        defend.engagement_reading(),
    )?;
    settings.name(
        "defend",
        "/pursue",
        "gp.v1.DefendSettings.Pursue",
        i32::from(defend.pursue_reading().id()),
    )?;
    settings.number("defend", "/picket_scouts", defend.pickets)?;
    settings.boolean("defend", "/look_at_gunfire", defend.looks)?;
    Ok(())
}

/// An Attack beacon's settings rows.
///
/// # Errors
///
/// As [`beacon_detail`].
fn attack_rows(
    world: &pharmakos_sim::world::World,
    id: pharmakos_sim::tables::BeaconId,
    settings: &mut Settings,
) -> Result<(), Error> {
    let missing = |what: &str| {
        Error::internal(said!(
            "the beacon detail has no {} for its beacon",
            pharmakos_proto::json::grammar::quoted(what)
        ))
    };
    let attack = world
        .attack()
        .row_of(id)
        .ok_or_else(|| missing("Attack row"))?
        .settings;
    let retarget = match attack.retarget_reading() {
        pharmakos_sim::attack::Retarget::None => "NONE",
        pharmakos_sim::attack::Retarget::NearestKnown => "NEAREST_KNOWN",
        pharmakos_sim::attack::Retarget::Unset => {
            return Err(Error::internal(
                "the sim's retarget reading is unset, which it never answers",
            ));
        }
    };
    settings.word(
        "attack",
        "/retarget",
        "gp.v1.AttackSettings.Retarget",
        retarget,
    )?;
    if let Some(force) = attack.force_size {
        settings.number("attack", "/launch/force_size", force)?;
    }
    if let Some(ms) = attack.launch_ms {
        settings.number("attack", "/launch/segment_ms", ms)?;
    }
    if let Some(pct) = attack.retreat_pct {
        settings.number("attack", "/retreat/force_below_pct", pct)?;
    }
    if let Some(ms) = attack.retreat_ms {
        settings.number("attack", "/retreat/after_launch_ms", ms)?;
    }
    let after = match attack.after_reading() {
        pharmakos_sim::attack::AfterAction::Regroup => "REGROUP_AT_STAGING",
        pharmakos_sim::attack::AfterAction::ReturnHome => "RETURN_HOME",
        pharmakos_sim::attack::AfterAction::Unset => {
            return Err(Error::internal(
                "the sim's after-action reading is unset, which it never answers",
            ));
        }
    };
    settings.word(
        "attack",
        "/after_action",
        "gp.v1.AttackSettings.AfterAction",
        after,
    )?;
    settings.boolean("attack", "/breach_allowed", attack.breach)?;
    settings.number("attack", "/waves", attack.waves_reading())?;
    Ok(())
}

/// A Mine beacon's settings rows.
///
/// # Errors
///
/// As [`beacon_detail`].
fn mine_rows(
    beacons: &pharmakos_sim::tables::BeaconTable,
    row: usize,
    settings: &mut Settings,
) -> Result<(), Error> {
    let missing = |what: &str| {
        Error::internal(said!(
            "the beacon detail has no {} for its beacon",
            pharmakos_proto::json::grammar::quoted(what)
        ))
    };
    let mine = beacons
        .mine_settings(row)
        .ok_or_else(|| missing("Mine settings"))?;
    settings.number("mine", "/dig_max_depth", mine.dig_max_depth)?;
    settings.boolean("mine", "/flee_on_threat", mine.flee_on_threat)?;
    let seam = match mine.seam_choice {
        pharmakos_sim::mining::SeamChoice::Richest => "RICHEST",
        pharmakos_sim::mining::SeamChoice::Nearest => "NEAREST",
        pharmakos_sim::mining::SeamChoice::Safest => "SAFEST",
    };
    settings.word(
        "mine",
        "/seam_choice",
        "gp.v1.MineSettings.SeamChoice",
        seam,
    )?;
    settings.number("mine", "/pillar_spacing", mine.pillar_spacing)?;
    Ok(())
}

/// The rows of [`beacon_detail`]'s `settings`, each one's title and shape
/// the vocabulary's for its field.
struct Settings {
    vocabulary: pharmakos_plan_core::vocabulary::Vocabulary,
    rows: Vec<Json>,
}

impl Settings {
    fn new() -> Result<Settings, Error> {
        Ok(Settings {
            vocabulary: pharmakos_plan_core::vocabulary::vocabulary(&[]).map_err(|error| {
                Error::internal(said!(
                    "the vocabulary: {}",
                    pharmakos_proto::json::grammar::Said::engine_error(&error)
                ))
            })?,
            rows: Vec::new(),
        })
    }

    /// One row: `arm` is the writ's field (`build`), empty for a common
    /// setting, and `field` the setting's pointer inside it.
    fn push(&mut self, arm: &str, field: &str, value_json: String) -> Result<(), Error> {
        let parameter = if arm.is_empty() {
            pharmakos_plan_core::vocabulary::common_parameters()
                .map_err(|error| {
                    Error::internal(said!(
                        "the vocabulary: {}",
                        pharmakos_proto::json::grammar::Said::engine_error(&error)
                    ))
                })?
                .into_iter()
                .find(|parameter| parameter.pointer == field)
        } else {
            self.vocabulary
                .mandates
                .iter()
                .find(|entry| entry.name == arm)
                .and_then(|entry| {
                    entry
                        .parameters
                        .iter()
                        .find(|parameter| parameter.pointer == field)
                        .cloned()
                })
        }
        .ok_or_else(|| {
            Error::internal(said!(
                "the vocabulary has no setting `{}` for the {} writ",
                pharmakos_proto::json::grammar::quoted(field),
                pharmakos_proto::json::grammar::quoted(arm)
            ))
        })?;
        let pointer = if arm.is_empty() {
            String::from(field)
        } else {
            format!("/{arm}{field}")
        };
        // An integer's value as it is shown and typed, in its display unit,
        // as a chip's `value_text` is (S3's `fixq`), and its words when it has
        // words of its own, as a chip's `value_title` is (S3's `zerotitle`);
        // both empty for any other.
        let (value_text, value_title) = match &parameter.shape {
            pharmakos_plan_core::shape::Shape::Integer { unit, .. } => {
                let value: i64 = value_json.parse().map_err(|_| {
                    Error::internal(said!(
                        "the setting `{}` holds a number this gateway cannot read",
                        pharmakos_proto::json::grammar::quoted(&pointer)
                    ))
                })?;
                (
                    pharmakos_plan_core::shape::shown_text(unit, value),
                    parameter.shape.value_title(value),
                )
            }
            pharmakos_plan_core::shape::Shape::Choice { .. }
            | pharmakos_plan_core::shape::Shape::Reference { .. }
            | pharmakos_plan_core::shape::Shape::Text => (String::new(), None),
        };
        let mut row = vec![
            (String::from("pointer"), Json::String(pointer)),
            (
                String::from("title"),
                Json::String(parameter.title.to_owned()),
            ),
            (String::from("value_json"), Json::String(value_json)),
            (String::from("shape"), view::value_shape(&parameter.shape)),
            (String::from("value_text"), Json::String(value_text)),
        ];
        // Written only where the value has words of its own; proto3's empty
        // string is the absence (S3's `zerotitle`).
        if let Some(title) = value_title {
            row.push((String::from("value_title"), Json::String(title.to_owned())));
        }
        self.rows.push(Json::Object(row));
        Ok(())
    }

    fn number(&mut self, arm: &str, field: &str, value: impl ToString + Copy) -> Result<(), Error> {
        self.push(arm, field, value.to_string())
    }

    fn boolean(&mut self, arm: &str, field: &str, value: bool) -> Result<(), Error> {
        self.push(arm, field, value.to_string())
    }

    /// An enum setting by its schema value name, checked against the schema.
    fn word(&mut self, arm: &str, field: &str, full_name: &str, name: &str) -> Result<(), Error> {
        pharmakos_proto::descriptor::schema()
            .enumeration(full_name)
            .and_then(|declared| declared.value_by_name(name))
            .ok_or_else(|| {
                Error::internal(said!(
                    "the schema's `{}` names no `{}`",
                    pharmakos_proto::json::grammar::quoted(full_name),
                    pharmakos_proto::json::grammar::quoted(name)
                ))
            })?;
        self.push(arm, field, format!("\"{name}\""))
    }

    /// An enum setting by its wire number, which the schema must name.
    fn name(&mut self, arm: &str, field: &str, full_name: &str, number: i32) -> Result<(), Error> {
        let name = pharmakos_proto::descriptor::schema()
            .enumeration(full_name)
            .and_then(|declared| declared.value_by_number(number))
            .filter(|declared| declared.number != 0)
            .map(|declared| declared.name.clone())
            .ok_or_else(|| {
                Error::internal(said!(
                    "the schema's `{}` names no value {}",
                    pharmakos_proto::json::grammar::quoted(full_name),
                    number
                ))
            })?;
        self.push(arm, field, format!("\"{name}\""))
    }
}

/// A Build beacon's targets, in the Quartermaster's order (ascending `order`,
/// then the table's), each a `gp.v1.BuildTarget` with its anchor as it was
/// written, and why it waits. A cable ordered to a Stake whose fall
/// `last_told` says the seat was not told is among them still.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when a column lacks the row, a blueprint
/// the sim does not define, or a description the sim does not write.
fn build_targets(
    world: &pharmakos_sim::world::World,
    beacon: pharmakos_sim::tables::BeaconId,
    last_told: Option<&crate::own::LastTold>,
) -> Result<Vec<(Json, Option<pharmakos_sim::mandate::TargetBlocked>)>, Error> {
    type Found = (
        u32,
        usize,
        Json,
        Option<pharmakos_sim::mandate::TargetBlocked>,
    );
    let table = world.targets();
    let missing = |name: &str, row: usize| {
        Error::internal(said!(
            "the target table has no {} in row {}",
            pharmakos_proto::json::grammar::quoted(name),
            row
        ))
    };
    let features = crate::targeting::feature_reads(world, None)?;
    let mut found: Vec<Found> = Vec::new();
    for row in 0..table.row_count() {
        let owner = table
            .beacons()
            .get(row)
            .copied()
            .ok_or_else(|| missing("beacon", row))?;
        let kind = table
            .kinds()
            .get(row)
            .copied()
            .ok_or_else(|| missing("kind", row))?;
        if owner != beacon || kind != pharmakos_sim::tables::TargetKind::Build.id() {
            continue;
        }
        let blueprint_id = table
            .blueprints()
            .get(row)
            .copied()
            .ok_or_else(|| missing("blueprint", row))?;
        let blueprint = pharmakos_sim::tables::StructureKind::ALL
            .into_iter()
            .find(|kind| kind.id() == blueprint_id)
            .ok_or_else(|| {
                Error::internal(said!(
                    "the target table names blueprint {}, which the sim does not define",
                    blueprint_id
                ))
            })?;
        let order = table
            .orders()
            .get(row)
            .copied()
            .ok_or_else(|| missing("order", row))?;
        let rotation = table
            .rotations()
            .get(row)
            .copied()
            .ok_or_else(|| missing("rotation", row))?;
        let description = table
            .descriptions()
            .get(row)
            .copied()
            .ok_or_else(|| missing("description", row))?;
        let wait = target_wait_of(table, row)?;
        // A cable is written between two of the seat's Stakes, so it is
        // named as it was written, by its two ends' `b_NN`s, and a removal
        // composed from this answer names it the same way (S4's slice 3).
        let cable = cable_names(world, table, row, blueprint)?;
        let anchor = match &cable {
            Some([near, _]) => beacon_ref(near),
            None => target_anchor(table, row, description, &features)?,
        };
        let mut entries = target_entries(blueprint, anchor, rotation, order);
        if blueprint == pharmakos_sim::tables::StructureKind::Wall {
            entries.push((String::from("wall_box"), wall_box(table, row)?));
        }
        if let Some([_, far]) = &cable {
            entries.push((String::from("cable_to"), beacon_ref_body(far)));
        }
        found.push((order, row, Json::Object(entries), wait));
    }
    found.sort_by_key(|(order, row, _, _)| (*order, *row));
    let mut listed: Vec<_> = found
        .into_iter()
        .map(|(order, _, target, wait)| (order, target, wait))
        .collect();
    if let Some(last_told) = last_told {
        for (place, lay) in last_told.fallen_lays_of(beacon) {
            let [near, far] = [
                told_stake_name(last_told, lay.ends[0])?,
                told_stake_name(last_told, lay.ends[1])?,
            ];
            let cable = pharmakos_sim::tables::StructureKind::Cable;
            let mut entries = target_entries(cable, beacon_ref(&near), lay.rotation, lay.order);
            entries.push((String::from("cable_to"), beacon_ref_body(&far)));
            let told = (lay.order, Json::Object(entries), wait_of(lay.wait)?);
            listed.insert(place.min(listed.len()), told);
        }
        // A list its seat has written since still reads in its order.
        listed.sort_by_key(|(order, _, _)| *order);
    }
    Ok(listed
        .into_iter()
        .map(|(_, target, wait)| (target, wait))
        .collect())
}

/// What every Build target says of itself first: its blueprint, its anchor,
/// and its rotation and its order where they are not zero.
fn target_entries(
    blueprint: pharmakos_sim::tables::StructureKind,
    anchor: Json,
    rotation: u8,
    order: u32,
) -> Vec<(String, Json)> {
    let mut entries = vec![
        (
            String::from("blueprint_id"),
            Json::String(view::structure_subtype(blueprint).to_owned()),
        ),
        (String::from("anchor"), anchor),
    ];
    if rotation != 0 {
        entries.push((
            String::from("rotation_quarter_turns"),
            Json::Number(rotation.to_string()),
        ));
    }
    if order != 0 {
        entries.push((String::from("order"), Json::Number(order.to_string())));
    }
    entries
}

/// A cable target's two Stakes by `b_NN`, near end first as it was written,
/// or `None` for any other blueprint.
///
/// # Errors
///
/// As [`own_stake_name`], and [`crate::error::Code::Internal`] when the
/// table's cable column lacks the row.
fn cable_names(
    world: &pharmakos_sim::world::World,
    table: &pharmakos_sim::tables::TargetTable,
    row: usize,
    blueprint: pharmakos_sim::tables::StructureKind,
) -> Result<Option<[String; 2]>, Error> {
    if blueprint != pharmakos_sim::tables::StructureKind::Cable {
        return Ok(None);
    }
    let ends = table.cable_ends().get(row).copied().ok_or_else(|| {
        Error::internal(said!(
            "the target table has no {} in row {}",
            pharmakos_proto::json::grammar::quoted("cable ends"),
            row
        ))
    })?;
    Ok(Some([
        own_stake_name(world, ends[0])?,
        own_stake_name(world, ends[1])?,
    ]))
}

/// The briefing's `study` (M5's `study2`; `gp.api.v1.StudyLine`): each line
/// of the seat's that holds a step, carries or banks proof, or has a bench,
/// judgement then kin, with its benches ascending by beacon id and, in a
/// Lull (`lull`), the coming Push's estimate. In a Push the coming Push is
/// the one being played, so the estimate is left out, as `get_map_summary`
/// leaves out a walk's time (decisions-log item 170). The seat's OWN rows
/// only; the arithmetic is the rules table's
/// ([`pharmakos_sim::study::StudyRows::if_online`] and
/// [`pharmakos_sim::study::StudyRows::grant`], the settlement's own grant),
/// and it steps nothing (AGENTS.md section 3 rule 2).
///
/// Where the seat is told its own things by their last reports (`by_report`;
/// M7's `sense2-push`), a bench at a Stake that is told at its last report is
/// left out, its proof and its doubt with it: how a Stake's study runs is how
/// it is now, as `ViewEntity.study` is.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a sum past a `u64`, a bench at a
/// beacon with no live row, or a count past a `u32`, none of which a match
/// the sim validated reaches.
fn study_lines(
    held_lines: &crate::held::HeldLines,
    world: &pharmakos_sim::world::World,
    seat: SeatId,
    segment_ms: Ms,
    lull: bool,
    by_report: bool,
) -> Result<Vec<Json>, Error> {
    use pharmakos_sim::study::Line;
    let rows = world.rules().study();
    let study = world.study();
    let ticks = u64::from(segment_ms.to_ticks_ceil());
    let mut held: Vec<pharmakos_sim::study::BenchRow> = study
        .benches()
        .iter()
        .filter(|bench| {
            bench.seat == seat.raw()
                && !(by_report
                    && crate::own::beacon_untold(
                        world,
                        seat,
                        pharmakos_sim::tables::BeaconId::new(bench.beacon),
                    ))
        })
        .copied()
        .collect();
    held.sort_by_key(|bench| bench.beacon);
    let mut lines = Vec::new();
    for line in Line::ALL {
        let row = study.line(seat.raw(), line).copied();
        // A seat with no row for a line has held, entered and banked nothing
        // on it: the sim writes the row with the line's first proof and reads
        // a missing one as nothing (`enter_line`).
        let (step, entered, banked) = row.map_or((0, 0, 0), |r| (r.step, r.entered, r.banked));
        let complete = usize::from(step) >= line.steps().len();
        let on_line: Vec<pharmakos_sim::study::BenchRow> = held
            .iter()
            .filter(|bench| bench.line == line.id())
            .copied()
            .collect();
        let benches = study_benches(world, held_lines, &on_line, !complete && lull, ticks)?;
        if row.is_none() && benches.json.is_empty() {
            continue;
        }
        let carried = entered
            .checked_add(banked)
            .and_then(|sum| sum.checked_add(benches.carried))
            .ok_or_else(|| study_past("proof"))?;
        let steps = u32::try_from(line.steps().len()).map_err(|_| study_past("line"))?;
        let mut words = strings::StudyLineWords {
            line,
            steps_held: u32::from(step),
            steps,
            next: None,
            carried: 0,
            threshold: 0,
            stakes: &benches.names,
            in_doubt: &benches.in_doubt,
            estimate: None,
        };
        if !complete {
            words.carried = carried;
            words.threshold = rows
                .thresholds(line)
                .get(usize::from(step))
                .copied()
                .ok_or_else(|| study_past("step"))?;
            words.next = Some(
                line.steps()
                    .get(usize::from(step))
                    .and_then(|licence| {
                        pharmakos_plan_core::vocabulary::studied_licence_title(*licence)
                    })
                    .ok_or_else(|| study_past("step"))?,
            );
            if lull {
                words.estimate = Some(study_estimate(rows, line, step, carried, &benches)?);
            }
        }
        let entered = if complete { 0 } else { entered };
        lines.push(study_line_json(&words, entered, banked, benches.json));
    }
    Ok(lines)
}

/// What a whole Push online brings `line` from `step`, with `carried` proof
/// held now and the benches' own Push figures.
///
/// # Errors
///
/// As [`study_lines`].
fn study_estimate(
    rows: &pharmakos_sim::study::StudyRows,
    line: pharmakos_sim::study::Line,
    step: u8,
    carried: u64,
    benches: &StudyBenches,
) -> Result<strings::StudyEstimate, Error> {
    let if_online = carried
        .checked_add(benches.alone)
        .ok_or_else(|| study_past("Push"))?;
    let if_witnessed = carried
        .checked_add(benches.witnessed)
        .ok_or_else(|| study_past("Push"))?;
    // The steps a figure grants beyond those held: the settlement's own
    // grant, less the step the line stands at.
    let gained = |proof: u64| -> Result<u32, Error> {
        let granted = rows.grant(line, step, proof).step;
        Ok(u32::from(
            granted
                .checked_sub(step)
                .ok_or_else(|| study_past("step"))?,
        ))
    };
    Ok(strings::StudyEstimate {
        if_online,
        if_witnessed,
        steps_if_online: gained(if_online)?,
        steps_if_witnessed: gained(if_witnessed)?,
    })
}

/// One `gp.api.v1.StudyLine`: `words`, which the prose says too, with the
/// proof entered and banked and the benches' own values. The estimate's four
/// fields are left out when `words` holds none.
fn study_line_json(
    words: &strings::StudyLineWords<'_>,
    entered: u64,
    banked: u64,
    benches: Vec<Json>,
) -> Json {
    let wide = |value: u64| Json::String(value.to_string());
    let mut fields = vec![
        (
            String::from("line"),
            Json::String(pharmakos_proto::scope::wire_name(
                "gp.v1.BuildTarget.Line",
                line_proto_name(words.line),
            )),
        ),
        (
            String::from("title"),
            Json::String(strings::line_name(i64::from(words.line.id()))),
        ),
        (
            String::from("steps_held"),
            Json::Number(words.steps_held.to_string()),
        ),
        (String::from("steps"), Json::Number(words.steps.to_string())),
    ];
    // The next step's word, left out once the line is complete, as proto3
    // leaves an empty string.
    if let Some(next) = words.next {
        fields.push((String::from("next"), Json::String(next.to_owned())));
    }
    fields.extend([
        (String::from("entered"), wide(entered)),
        (String::from("threshold"), wide(words.threshold)),
        (String::from("banked"), wide(banked)),
        (String::from("benches"), Json::Array(benches)),
    ]);
    if let Some(estimate) = words.estimate {
        fields.extend([
            (String::from("if_online"), wide(estimate.if_online)),
            (String::from("if_witnessed"), wide(estimate.if_witnessed)),
            (
                String::from("steps_if_online"),
                Json::Number(estimate.steps_if_online.to_string()),
            ),
            (
                String::from("steps_if_witnessed"),
                Json::Number(estimate.steps_if_witnessed.to_string()),
            ),
        ]);
    }
    fields.push((
        String::from("prose"),
        Json::String(strings::study_line(words)),
    ));
    Json::Object(fields)
}

/// The study estimate's refusal for a figure past its type.
fn study_past(what: &'static str) -> Error {
    Error::internal(said!("the study estimate's {} is past its type", what))
}

/// A line's benches as the briefing tells them ([`study_benches`]).
struct StudyBenches {
    /// The proof the benches hold, kept and loose, which a settlement enters.
    carried: u64,
    /// What a whole Push online adds across them, alone and witnessed.
    alone: u64,
    witnessed: u64,
    /// Each bench's Stake name, in order.
    names: Vec<String>,
    /// Those of them in doubt (M6's `tamp1`).
    in_doubt: Vec<String>,
    /// Each bench's `gp.api.v1.StudyBench`.
    json: Vec<Json>,
}

/// `benches`, a seat's on one line and ascending by beacon id, each with, where
/// `estimate`, what a whole Push of `ticks` online adds there.
///
/// # Errors
///
/// As [`study_lines`].
fn study_benches(
    world: &pharmakos_sim::world::World,
    held: &crate::held::HeldLines,
    benches: &[pharmakos_sim::study::BenchRow],
    estimate: bool,
    ticks: u64,
) -> Result<StudyBenches, Error> {
    let rows = world.rules().study();
    let wide = |value: u64| Json::String(value.to_string());
    let mut out = StudyBenches {
        carried: 0,
        alone: 0,
        witnessed: 0,
        names: Vec::with_capacity(benches.len()),
        in_doubt: Vec::new(),
        json: Vec::with_capacity(benches.len()),
    };
    for bench in benches {
        let name = own_stake_name(world, pharmakos_sim::tables::BeaconId::new(bench.beacon))?;
        out.carried = out
            .carried
            .checked_add(bench.kept)
            .and_then(|sum| sum.checked_add(bench.loose))
            .ok_or_else(|| study_past("proof"))?;
        // Left out where the Stake has not been online since its run last
        // started: the sim would count it from 0.
        let run = world.run_told(pharmakos_sim::tables::BeaconId::new(bench.beacon));
        let doubted = held.tells_doubt(world, pharmakos_sim::tables::BeaconId::new(bench.beacon));
        let mut fields = vec![(String::from("beacon_id"), Json::String(name.clone()))];
        if let Some(run) = run {
            let run_ms = run
                .checked_mul(u64::from(
                    pharmakos_sim::math::quantity::MS_PER_TICK.unsigned_abs(),
                ))
                .and_then(|ms| i32::try_from(ms).ok())
                .ok_or_else(|| study_past("run"))?;
            fields.push((String::from("run_ms"), Json::Number(run_ms.to_string())));
        }
        fields.extend([
            (String::from("kept"), wide(bench.kept)),
            (String::from("loose"), wide(bench.loose)),
        ]);
        if estimate {
            let push = if doubted {
                rows.if_scanned(ticks)
            } else {
                rows.if_online(run.unwrap_or(0), ticks)
            }
            .ok_or_else(|| study_past("Push"))?;
            out.alone = out
                .alone
                .checked_add(push.alone)
                .ok_or_else(|| study_past("Push"))?;
            out.witnessed = out
                .witnessed
                .checked_add(push.witnessed)
                .ok_or_else(|| study_past("Push"))?;
            fields.extend([
                (String::from("if_online"), wide(push.alone)),
                (String::from("if_witnessed"), wide(push.witnessed)),
            ]);
        }
        out.json.push(Json::Object(fields));
        if doubted {
            out.in_doubt.push(name.clone());
        }
        out.names.push(name);
    }
    Ok(out)
}

/// A line's value name in `gp.v1.BuildTarget.Line`.
pub(crate) const fn line_proto_name(line: pharmakos_sim::study::Line) -> &'static str {
    match line {
        pharmakos_sim::study::Line::Judgement => "JUDGEMENT",
        pharmakos_sim::study::Line::Kin => "KIN",
    }
}

/// An own beacon's work (M5's `study3`): the writ it is on, left out when
/// it is on none as proto3 leaves out a default, the lines its Build list
/// raises a Proving House on, left out when there are none, and whether it is
/// in doubt (M6's `tamp3`).
fn own_works(
    world: &pharmakos_sim::world::World,
    held: &crate::held::HeldLines,
    mandate: u8,
    id: u32,
    entries: &mut Vec<(String, Json)>,
) -> Result<(), Error> {
    let wire = view::mandate_of(view::mandate_from_id(mandate)?);
    if wire != pharmakos_proto::gp::v1::beacon_filter::MandateKind::Unspecified {
        entries.push((
            String::from("mandate"),
            Json::String(pharmakos_proto::scope::wire_name(
                "gp.v1.BeaconFilter.MandateKind",
                wire.as_str_name(),
            )),
        ));
    }
    let lines = house_lines(world, pharmakos_sim::tables::BeaconId::new(id))?;
    if !lines.is_empty() {
        entries.push((String::from("house_lines"), Json::Array(lines)));
    }
    // Its doubt (M6's `tamp3`) once its seat is told of it, left out while it
    // is in none, as proto3 leaves out a default.
    if held.tells_doubt(world, pharmakos_sim::tables::BeaconId::new(id)) {
        entries.push((String::from("in_doubt"), Json::Bool(true)));
    }
    Ok(())
}

/// `BeaconSummary.house_lines` (M5's `study3`): each line a Proving House
/// Build target on `beacon`'s Build list studies, ascending and each once,
/// in the wire's lower case.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a target row short of a column, or a
/// House target whose line the sim does not define.
fn house_lines(
    world: &pharmakos_sim::world::World,
    beacon: pharmakos_sim::tables::BeaconId,
) -> Result<Vec<Json>, Error> {
    let table = world.targets();
    let missing = |name: &str, row: usize| {
        Error::internal(said!(
            "the target table has no {} in row {}",
            pharmakos_proto::json::grammar::quoted(name),
            row
        ))
    };
    let mut held: Vec<pharmakos_sim::study::Line> = Vec::new();
    for row in 0..table.row_count() {
        let column =
            |values: &[u8], name: &str| values.get(row).copied().ok_or_else(|| missing(name, row));
        let owner = table
            .beacons()
            .get(row)
            .copied()
            .ok_or_else(|| missing("beacon", row))?;
        if owner != beacon
            || column(table.kinds(), "kind")? != pharmakos_sim::tables::TargetKind::Build.id()
            || column(table.blueprints(), "blueprint")?
                != pharmakos_sim::tables::StructureKind::ProvingHouse.id()
        {
            continue;
        }
        let id = column(table.lines(), "line")?;
        let line = pharmakos_sim::study::Line::from_id(id).ok_or_else(|| {
            Error::internal(said!(
                "a Proving House target in row {} studies line {}, which the sim does not define",
                row,
                id
            ))
        })?;
        if !held.contains(&line) {
            held.push(line);
        }
    }
    held.sort_by_key(|line| line.id());
    Ok(held
        .into_iter()
        .map(|line| {
            Json::String(pharmakos_proto::scope::wire_name(
                "gp.v1.BuildTarget.Line",
                line_proto_name(line),
            ))
        })
        .collect())
}

/// A live own Stake's `b_NN`, from its ordinal.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a beacon with no live row, which a
/// cable target or a bench never names: the sim forgets a cable's targets
/// with its end, and a bench with its Stake.
fn own_stake_name(
    world: &pharmakos_sim::world::World,
    beacon: pharmakos_sim::tables::BeaconId,
) -> Result<String, Error> {
    let beacons = world.beacons();
    let ordinal = beacons
        .row_of(beacon)
        .ok()
        .and_then(|row| beacons.ordinals().get(row.index()).copied())
        .ok_or_else(|| {
            Error::internal(said!(
                "a cable target or a bench names beacon {}, which has no live row",
                beacon.raw()
            ))
        })?;
    Ok(pharmakos_sim::tables::own_beacon_name(ordinal))
}

/// An own Stake's `b_NN` as its seat was last told of it, standing or fallen
/// untold.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a Stake the seat knows is gone, which
/// no row [`crate::own::LastTold`] keeps names.
fn told_stake_name(
    last_told: &crate::own::LastTold,
    beacon: pharmakos_sim::tables::BeaconId,
) -> Result<String, Error> {
    let held = last_told.known_stake(beacon).ok_or_else(|| {
        Error::internal(said!(
            "a kept list row names beacon {}, whose fall was told",
            beacon.raw()
        ))
    })?;
    Ok(pharmakos_sim::tables::own_beacon_name(held.ordinal))
}

/// `{"beacon_id": "<name>"}`, a `gp.v1.BeaconRef` by name.
fn beacon_ref_body(name: &str) -> Json {
    Json::Object(vec![(
        String::from("beacon_id"),
        Json::String(name.to_owned()),
    )])
}

/// A `gp.v1.Location` anchored on the beacon `name`.
fn beacon_ref(name: &str) -> Json {
    Json::Object(vec![(String::from("beacon_anchor"), beacon_ref_body(name))])
}

/// Why the Build target at `row` waits, from the target table's wait column
/// (decisions-log item 246), or `None` when it does not.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the column lacks the row, and as
/// [`wait_of`].
fn target_wait_of(
    table: &pharmakos_sim::tables::TargetTable,
    row: usize,
) -> Result<Option<pharmakos_sim::mandate::TargetBlocked>, Error> {
    let waited = table.blocked().get(row).copied().ok_or_else(|| {
        Error::internal(said!(
            "the target table has no {} in row {}",
            pharmakos_proto::json::grammar::quoted("wait"),
            row
        ))
    })?;
    wait_of(waited)
}

/// The reason a target's wait column names, or `None` for 0, which is none.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for an id no reason the sim defines has.
fn wait_of(waited: u8) -> Result<Option<pharmakos_sim::mandate::TargetBlocked>, Error> {
    match waited {
        0 => Ok(None),
        id => pharmakos_sim::mandate::TargetBlocked::from_id(id)
            .map(Some)
            .ok_or_else(|| {
                Error::internal(said!(
                    "a Build target holds wait {}, which the sim does not define",
                    id
                ))
            }),
    }
}

/// The lowest voxel of the map: every column's ground stands at or above it.
const MAP_FLOOR_Z: i32 = 0;

/// A wall target's `wall_box` (`gp.v1.Area`), from the target table's
/// columns: the box of columns ([`pharmakos_sim::tables::TargetTable::areas`])
/// and its top ([`pharmakos_sim::tables::TargetTable::wall_tops`]), `max.z`.
///
/// `min.z` "says only that the box reaches the ground: it lies at or below
/// the ground's top in every column" (`playbook.proto`'s `BuildTarget`): the
/// sim checks it when the row commits and keeps nothing of it, since a wall
/// fills from each column's ground up to its top whatever `min.z` was. So
/// the box's floor is answered as the map's floor, [`MAP_FLOOR_Z`], the one
/// value at or below every column's ground: the box the world holds, which
/// commits the same wall, not a value the seat wrote.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the row holds no box or no top, or
/// holds the no-wall top on a wall's row.
fn wall_box(table: &pharmakos_sim::tables::TargetTable, row: usize) -> Result<Json, Error> {
    let missing = |name: &str| {
        Error::internal(said!(
            "the target table has no wall {} in row {}",
            pharmakos_proto::json::grammar::quoted(name),
            row
        ))
    };
    let columns = table
        .areas()
        .get(row)
        .copied()
        .ok_or_else(|| missing("box"))?;
    let top = table
        .wall_tops()
        .get(row)
        .copied()
        .ok_or_else(|| missing("top"))?;
    if top == pharmakos_sim::tables::NO_WALL {
        return Err(missing("top (it holds none)"));
    }
    let corner = |[x, y]: [i16; 2], z: i32| {
        Json::Object(vec![
            (String::from("x"), Json::Number(x.to_string())),
            (String::from("y"), Json::Number(y.to_string())),
            (String::from("z"), Json::Number(z.to_string())),
        ])
    };
    Ok(Json::Object(vec![
        (
            String::from("min"),
            corner(columns.min_column(), MAP_FLOOR_Z),
        ),
        (
            String::from("max"),
            corner(columns.max_column(), i32::from(top)),
        ),
    ]))
}

/// A Build target's anchor as it was written: a voxel, `on` a named
/// feature, or `on` the nearest vent, by the target table's description column.
///
/// # Errors
///
/// As [`build_targets`].
fn target_anchor(
    table: &pharmakos_sim::tables::TargetTable,
    row: usize,
    description: u8,
    features: &[crate::targeting::FeatureRead],
) -> Result<Json, Error> {
    let missing = |name: &str, row: usize| {
        Error::internal(said!(
            "the target table has no {} in row {}",
            pharmakos_proto::json::grammar::quoted(name),
            row
        ))
    };
    Ok(match description {
        pharmakos_sim::targeting::DESCRIPTION_VOXEL => {
            let at = view::voxel_of(
                table
                    .anchors()
                    .get(row)
                    .copied()
                    .ok_or_else(|| missing("anchor", row))?,
            );
            Json::Object(vec![(
                String::from("voxel"),
                Json::Object(vec![
                    (String::from("x"), Json::Number(at.x.to_string())),
                    (String::from("y"), Json::Number(at.y.to_string())),
                    (String::from("z"), Json::Number(at.z.to_string())),
                ]),
            )])
        }
        pharmakos_sim::targeting::DESCRIPTION_NAME => {
            let index = table
                .features()
                .get(row)
                .copied()
                .ok_or_else(|| missing("feature", row))?;
            let name = usize::try_from(index)
                .ok()
                .and_then(|index| features.iter().find(|read| read.index == index))
                .map(|read| read.name.clone())
                .ok_or_else(|| {
                    Error::internal(said!(
                        "a target written by name is bound to feature {}, which the map \
                         does not hold",
                        index
                    ))
                })?;
            Json::Object(vec![(
                String::from("on"),
                Json::Object(vec![(String::from("feature_id"), Json::String(name))]),
            )])
        }
        pharmakos_sim::targeting::DESCRIPTION_NEAREST_VENT => Json::Object(vec![(
            String::from("on"),
            Json::Object(vec![(
                String::from("vent"),
                Json::Object(vec![(
                    String::from("rank"),
                    // Lower case, as every enum this surface answers with is
                    // (decisions-log item 80).
                    Json::String(pharmakos_proto::scope::wire_name(
                        "gp.v1.FeatureRef.Rank",
                        pharmakos_proto::gp::v1::feature_ref::Rank::Nearest.as_str_name(),
                    )),
                )]),
            )]),
        )]),
        other => {
            return Err(Error::internal(said!(
                "the target table holds description {}, which the sim does not write",
                other
            )));
        }
    })
}

/// One `gp.api.v1.Leg` of [`Surface::estimate_route`]'s answer.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a travel time the rendering refuses.
fn leg_json(leg: &pharmakos_plan_core::travel::Leg) -> Result<Json, Error> {
    let refused = |error: pharmakos_plan_core::travel::TravelError| {
        Error::internal(said!(
            "the route's travel has no rendering: {}",
            pharmakos_proto::json::grammar::Said::engine_error(&error)
        ))
    };
    let mut entries = vec![
        // `gp.api.v1.Leg.to` is a `gp.v1.Location`, so the voxel
        // goes under its oneof arm, `{"voxel": {x, y, z}}`, and
        // not bare (decisions-log item 112 (3); pinned by
        // `a_legs_end_is_written_as_the_location_the_schema_declares`,
        // because the walkthrough golden records summaries).
        (
            String::from("to"),
            Json::Object(vec![(
                String::from("voxel"),
                Json::Object(vec![
                    (String::from("x"), Json::Number(leg.to.x.to_string())),
                    (String::from("y"), Json::Number(leg.to.y.to_string())),
                    (String::from("z"), Json::Number(leg.to.z.to_string())),
                ]),
            )]),
        ),
    ];
    // A leg with no estimate writes no `ms` and no `travel_text`,
    // and the route says it is unreachable: a 0 would read as a
    // leg that costs nothing.
    let reached = match leg.estimate {
        Some(found) => Some((found.ms().map_err(refused)?, leg.render().map_err(refused)?)),
        None => None,
    };
    if let Some((ms, _)) = &reached {
        entries.push((String::from("ms"), Json::Number(ms.raw().to_string())));
    }
    entries.push((String::from("fogged"), Json::Bool(leg.fogged)));
    if let Some((_, text)) = reached {
        entries.push((String::from("travel_text"), Json::String(text)));
    }
    Ok(Json::Object(entries))
}

/// One row of the sim's licence table, read as the wire carries it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct LicenceHeld {
    /// The seat holding it.
    pub(super) seat: SeatId,
    /// Which licence.
    pub(super) licence: pharmakos_proto::gp::v1::Licence,
    /// The round whose settlement awarded it, from 1.
    round: u32,
}

/// Every row of the sim's licence table, in its order: ascending by seat, then
/// licence.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a row naming a licence this build does
/// not define, which the sim's table refuses to hold.
fn licence_rows(world: &pharmakos_sim::world::World) -> Result<Vec<LicenceHeld>, Error> {
    world
        .licences()
        .rows()
        .iter()
        .map(|row| {
            let licence = pharmakos_sim::licence::licence_of(row.licence).ok_or_else(|| {
                Error::internal(said!(
                    "the licence table holds licence {} for seat {}, which this build does not \
                     define",
                    row.licence,
                    row.seat
                ))
            })?;
            Ok(LicenceHeld {
                seat: SeatId::new(row.seat),
                licence,
                round: row.round,
            })
        })
        .collect()
}

/// A licence as the JSON-RPC wire spells `gp.v1.Licence`: `"resonance_spire"`
/// (decisions-log item 80).
fn licence_wire(licence: pharmakos_proto::gp::v1::Licence) -> String {
    pharmakos_proto::scope::wire_name("gp.v1.Licence", licence.as_str_name())
}

/// The recap's licence line for `seat` ([`Surface::get_recap`]), under the
/// tally's fog rule (the owner's ruling, decisions-log item 145 (7); S3's plan,
/// item 156): at a recap between rounds, what `seat` was awarded at this
/// settlement and no other seat's; once the match has ended (`ended`), every
/// seat's award of the whole match that still stands, an eliminated seat's
/// voided ones gone with it. Each row names its seat, as `seat.0`. `None` when
/// there is nothing to announce. The prose names `seat`'s own awards at this
/// settlement, "Licence awarded: Resonance Spire.", whichever rows the wire
/// carries, and, once the match has ended, every award that stands with its
/// seat and round ([`strings::licences_standing`]; S3's `probw`), so a client
/// draws no licence rows of its own. `rows` are those `seat` was told of
/// ([`Surface::licences_told`]).
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a licence the string table has no name
/// for.
fn licence_line(
    rows: &[LicenceHeld],
    facts: &RecapFacts,
    seat: SeatId,
    ended: bool,
    prose: &mut String,
) -> Result<Option<Json>, Error> {
    let this_settlement = |row: &LicenceHeld| row.seat == seat && row.round == facts.round;
    let title_of = |row: &LicenceHeld| {
        strings::licence_title(row.licence).ok_or_else(|| {
            Error::internal(said!(
                "the string table names no licence {}",
                row.licence.as_str_name()
            ))
        })
    };
    let titles = rows
        .iter()
        .filter(|row| this_settlement(row))
        .map(title_of)
        .collect::<Result<Vec<&str>, Error>>()?;
    if let Some(line) = strings::licences_awarded(&titles) {
        prose.push(' ');
        prose.push_str(&line);
    }
    // Once the match has ended, every award that still stands, in words too,
    // after the seat's own line (S3's `probw`, item 6): the rows the wire
    // carries then, each with its seat and round.
    if ended {
        let standing = rows
            .iter()
            .map(|row| Ok((row.seat.raw(), title_of(row)?, row.round)))
            .collect::<Result<Vec<(u8, &str, u32)>, Error>>()?;
        if let Some(line) = strings::licences_standing(&standing) {
            prose.push(' ');
            prose.push_str(&line);
        }
    }
    let told: Vec<Json> = rows
        .iter()
        .filter(|row| ended || this_settlement(row))
        .map(|row| {
            Json::Object(vec![
                (
                    String::from("seat"),
                    Json::String(crate::token::Subject::Seat(row.seat).render()),
                ),
                (
                    String::from("licence"),
                    Json::String(licence_wire(row.licence)),
                ),
                (
                    String::from("round_awarded"),
                    Json::Number(row.round.to_string()),
                ),
            ])
        })
        .collect();
    Ok((!told.is_empty()).then_some(Json::Array(told)))
}

/// Every seat's tally, ascending by seat, for [`Surface::get_recap`]: `None`
/// until the match is decided (the owner's ruling, decisions-log item 145
/// (7)), and from the final recap on, since the outcome is decided on the
/// final tick and the fog lifts there.
///
/// # Errors
///
/// As [`tally_json`].
fn seat_tallies(host: &crate::host::Host, facts: &RecapFacts) -> Result<Option<Json>, Error> {
    if host.runner().outcome().is_none() {
        return Ok(None);
    }
    let all = facts
        .tallies
        .iter()
        .map(|(seat, tally)| {
            Ok(Json::Object(vec![
                (
                    String::from("seat"),
                    Json::String(crate::token::Subject::Seat(*seat).render()),
                ),
                (String::from("tally"), tally_json(*tally)?.0),
            ]))
        })
        .collect::<Result<Vec<Json>, Error>>()?;
    Ok(Some(Json::Array(all)))
}

/// One `gp.api.v1.Tally`, every field written, the zeros included, and the
/// value destroyed as the wire's whole dollars.
///
/// # Errors
///
/// As [`view::dollars_wire`], for a value destroyed past `int32`.
fn tally_json(tally: pharmakos_sim::tables::Tally) -> Result<(Json, i32), Error> {
    let destroyed = view::dollars_wire(tally.destroyed, "the enemy value a seat destroyed")?;
    let json = Json::Object(vec![
        (String::from("kills"), Json::Number(tally.kills.to_string())),
        (
            String::from("shared_kills"),
            Json::Number(tally.shared_kills.to_string()),
        ),
        (
            String::from("losses"),
            Json::Number(tally.losses.to_string()),
        ),
        (
            String::from("value_destroyed_dollars"),
            Json::Number(destroyed.to_string()),
        ),
    ]);
    Ok((json, destroyed))
}

/// Why a seal does not price ([`Surface::seal_commitment_of`]).
pub(super) enum Unpriced {
    /// The playbook orders more than the projection or the wire can carry:
    /// something a seat sent, which the door refuses as `INVALID_ARGUMENT`.
    Playbook(Said),
    /// The gateway disagreeing with itself or with the sim: the error as it
    /// is, `INTERNAL` or `NOT_FOUND`.
    Gateway(Error),
}

/// The BMI at the band `seat` holds now: the sim's
/// [`pharmakos_sim::economy::bmi_for`] at the sim's
/// [`pharmakos_sim::economy::ladder_place`] over `held`, each living seat's held
/// value by seat index: as the world stands, the ladder the Ledger reads when it
/// settles, or as the seat was last told it. A prediction: the ladder can move before the next
/// settlement ([`Surface::get_economy_forecast`] says how). `None` for a seat
/// out of the match, which is off the ladder and is paid nothing.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the seat table does not hold the
/// seat, or the sim's ladder read refuses a seat in the match.
fn bmi_next(
    world: &pharmakos_sim::world::World,
    held: Vec<(SeatId, Option<Money>)>,
    seat: SeatId,
) -> Result<Option<Money>, Error> {
    let index = held
        .iter()
        .position(|(held, _)| *held == seat)
        .ok_or_else(|| Error::internal(said!("the seat table has no seat {}", seat.raw())))?;
    if held.get(index).is_none_or(|(_, value)| value.is_none()) {
        return Ok(None);
    }
    let ladder: Vec<Option<Money>> = held.into_iter().map(|(_, value)| value).collect();
    let place = crate::surface::ladder_place(&ladder, index)?;
    pharmakos_sim::economy::bmi_for(world.rules(), place.rank, place.living)
        .map(Some)
        .map_err(|refused| {
            Error::internal(said!(
                "the sim's BMI read refused seat {}: {}",
                seat.raw(),
                crate::error::engine(&refused)
            ))
        })
}

/// A whole-`$` or whole-kW figure as the wire's `int32`.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a figure past `int32`, which no match
/// reaches: refused rather than saturated ([`Surface::get_economy_forecast`]).
fn wire_number(value: i64, what: &str) -> Result<Json, Error> {
    i32::try_from(value)
        .map(|value| Json::Number(value.to_string()))
        .map_err(|_| {
            Error::internal(said!(
                "this seat's {} does not fit the wire's int32",
                pharmakos_proto::json::grammar::quoted(what)
            ))
        })
}

/// How many units `seat` fields, as the briefing's prose says it.
///
/// With `last_told`, the seat is told its own things by their last reports
/// (M7's `sense2-push`; decisions-log item 361 (5)): its living units count,
/// and every one that fell out of touch whose fall it has not been told, so
/// the count drops when the seat learns of a loss and not when it happens. It
/// is then the number of the seat's units the view lists. Without, every unit
/// the seat has.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for more units than a `u32` counts.
fn units_fielded(
    world: &pharmakos_sim::world::World,
    seat: SeatId,
    last_told: Option<&crate::own::LastTold>,
) -> Result<u32, Error> {
    let Some(last_told) = last_told else {
        return Ok(rows_of(world.units().seats(), seat));
    };
    let units = world.units();
    let living = (0..units.ids().len())
        .filter(|row| {
            units.seats().get(*row) == Some(&seat.raw())
                && units.frees().get(*row) == Some(&false)
                && units.hit_points().get(*row).is_some_and(|hp| hp.is_alive())
        })
        .count();
    let unheard = last_told.units_untold(world, seat);
    living
        .checked_add(unheard)
        .and_then(|units| u32::try_from(units).ok())
        .ok_or_else(|| Error::internal("a seat fields more units than a count holds"))
}

/// How many beacons `seat` holds, as the briefing's prose says it, on
/// [`units_fielded`]'s rule: with `last_told`, its standing ones and every one
/// that fell out of touch whose fall it has not been told, which is the number
/// of its beacons the view lists; without, every one the seat has.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for more beacons than a `u32` counts.
fn beacons_held(
    world: &pharmakos_sim::world::World,
    seat: SeatId,
    last_told: Option<&crate::own::LastTold>,
) -> Result<u32, Error> {
    let beacons = world.beacons();
    let Some(last_told) = last_told else {
        return Ok(rows_of(beacons.seats(), seat));
    };
    let standing = (0..beacons.ids().len())
        .filter(|row| beacons.seats().get(*row) == Some(&seat.raw()) && beacons.stands(*row))
        .count();
    let unheard = last_told.fallen_stakes_of(world, seat).count();
    standing
        .checked_add(unheard)
        .and_then(|held| u32::try_from(held).ok())
        .ok_or_else(|| Error::internal("a seat holds more beacons than a count holds"))
}

/// How many rows of a seat column belong to one seat.
///
/// A fold rather than `filter().count()`: the columns are `[u8]`, so clippy
/// reads the obvious spelling as a byte count and asks for a `bytecount` crate
/// that is not on the approved list (AGENTS.md section 3 rule 5). This counts
/// seats, saturates rather than wrapping, and comes back in the `u32` the wire
/// wants.
fn rows_of(column: &[u8], seat: SeatId) -> u32 {
    column.iter().fold(0_u32, |sum, held| {
        if *held == seat.raw() {
            sum.saturating_add(1)
        } else {
            sum
        }
    })
}

/// A seat's place on the displayed standing (spec section 3): "live standings
/// show a seat its own score and displayed rank only -- the full audit score,
/// held value plus enemy value destroyed".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Place {
    /// 1-based, the leader first, among the seats the final audit decides
    /// between; `None` for a seat that is out of the match and so on no
    /// standing. Seats tied on every term share a rank.
    pub(crate) rank: Option<NonZeroU32>,
    /// How many seats the standing ranks.
    pub(crate) of: u32,
    /// The seat's audit score, whole `$`.
    pub(crate) score: i32,
}

/// `seat`'s place on the displayed standing in a Lull, read off the world as it stands
/// by the sim's one audit function ([`pharmakos_sim::audit::final_audit`],
/// `fixs`'s X-08 audit, the register's X-03).
///
/// The score is the seat's own audit line. The rank is the audit's own
/// ([`pharmakos_sim::audit::FinalAudit::rank_of`]): the audited seats that
/// stand **strictly ahead** of it in spec section 3's tie-break order -- the
/// score, then enemy value destroyed, then fewer beacons lost -- plus one, so
/// seats tied on every term share a rank, which is what the final audit calls
/// a shared win. The sim's read retired this crate's copy of the tie-break
/// (decisions-log item 135 (2) (e)).
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the score does not fit the wire's
/// `int32`, a treasury past two billion `$` that no match reaches: refused
/// rather than saturated, because a saturated score would be a wrong answer
/// told as a right one; and for a rank past what a `u32` numbers.
pub(crate) fn displayed_place(
    world: &pharmakos_sim::world::World,
    seat: SeatId,
) -> Result<Place, Error> {
    let line = pharmakos_sim::audit::line_of(world, seat);
    place_of_line(&line, &pharmakos_sim::audit::final_audit(world))
}

/// The place `line` holds in `audit`.
///
/// # Errors
///
/// As [`displayed_place`].
fn place_of_line(
    line: &pharmakos_sim::audit::AuditLine,
    audit: &pharmakos_sim::audit::FinalAudit,
) -> Result<Place, Error> {
    let score = i32::try_from(line.score.raw())
        .map_err(|_| Error::internal("a seat's audit score does not fit the wire's int32"))?;
    let of = u32::try_from(audit.lines.len())
        .map_err(|_| Error::internal("more audited seats than a seat id can number"))?;
    let rank = audit.rank_of(line.seat).map_err(|refused| {
        Error::internal(said!(
            "the audit's rank refused: {}",
            crate::error::engine(&refused)
        ))
    })?;
    Ok(Place { rank, of, score })
}

/// `gp.api.v1.Standing`'s fields for one seat, its `rank` left out when the
/// seat holds no place.
fn standing_entries(place: Place, living: u32) -> Vec<(String, Json)> {
    let mut entries = Vec::with_capacity(3);
    if let Some(rank) = place.rank {
        entries.push((String::from("rank"), Json::Number(rank.get().to_string())));
    }
    entries.push((String::from("score"), Json::Number(place.score.to_string())));
    entries.push((
        String::from("living_seats"),
        Json::Number(living.to_string()),
    ));
    entries
}

/// A seat's core: **its `b_00`**, the beacon the map generator pre-places
/// for it.
///
/// Since S1's targeting a beacon's name is its per-seat ordinal, minted in the
/// order the seat's beacons appear, and the generator places the core before
/// any seat can place anything, so the core is ordinal 0 on every map and a
/// template can name it as `b_00` anywhere (decisions-log item 127 (13);
/// `docs/design/targeting.md`, "Names"). The register's S1-13 asked for that
/// rule, or a column, the day a beacon could be told apart from the core; the
/// per-seat ordinal is the rule. [`Surface::verifier_scope`] marks `is_core`
/// by this same function, so the wire and the verifier cannot disagree about
/// which beacon is the core. A core that has fallen keeps its ordinal and
/// stays the core: nothing renumbers a seat's beacons.
pub(crate) fn core_beacon_of(world: &pharmakos_sim::world::World, seat: SeatId) -> Option<u32> {
    let beacons = world.beacons();
    (0..beacons.ids().len())
        .find(|row| {
            beacons.seats().get(*row).copied() == Some(seat.raw())
                && beacons.ordinals().get(*row).copied() == Some(0)
        })
        .and_then(|row| beacons.ids().get(row).copied())
}

/// A feature kind as the JSON-RPC wire spells `gp.api.v1.MapFeature.Kind`:
/// the value name, lower case (decisions-log item 80).
fn feature_kind_wire(kind: pharmakos_sim::features::FeatureKind) -> String {
    use pharmakos_proto::gp::api::v1::map_feature::Kind;
    let named = match kind {
        pharmakos_sim::features::FeatureKind::Vent => Kind::Vent,
        pharmakos_sim::features::FeatureKind::Seam => Kind::Seam,
    };
    pharmakos_proto::scope::wire_name("gp.api.v1.MapFeature.Kind", named.as_str_name())
}

/// A grade as the JSON-RPC wire spells `gp.v1.ByRichness.Richness`: `"rich"`.
fn grade_wire(grade: pharmakos_sim::voxels::Richness) -> String {
    pharmakos_proto::scope::wire_name(
        "gp.v1.ByRichness.Richness",
        grade_proto(grade).as_str_name(),
    )
}

/// The sim's grade as the schema's enum, which the wire and the verifier's
/// scope both carry.
pub(crate) const fn grade_proto(
    grade: pharmakos_sim::voxels::Richness,
) -> pharmakos_proto::gp::v1::by_richness::Richness {
    use pharmakos_proto::gp::v1::by_richness::Richness;
    match grade {
        pharmakos_sim::voxels::Richness::Lean => Richness::Lean,
        pharmakos_sim::voxels::Richness::Standard => Richness::Standard,
        pharmakos_sim::voxels::Richness::Rich => Richness::Rich,
    }
}

/// A Quartermaster priority column value as the JSON-RPC wire spells it:
/// `gp.v1.InterfaceRow.QuartermasterPriority`'s value name, lower case, as
/// every enum this surface answers with is (decisions-log item 80).
///
/// The column holds the enum's wire values (`SeatTable`'s doc), so a value
/// the enum does not name is the sim and the schema disagreeing, and it is
/// refused as a typed internal error rather than spelt `unspecified`, which a
/// client would read as an answer.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a value the schema does not name.
fn priority_wire_name(value: u8) -> Result<String, Error> {
    use pharmakos_proto::gp::v1::interface_row::QuartermasterPriority;
    let named = QuartermasterPriority::try_from(i32::from(value)).map_err(|_| {
        Error::internal(said!(
            "a beacon's Quartermaster priority column holds {}, which the schema does not \
             name",
            value
        ))
    })?;
    Ok(pharmakos_proto::scope::wire_name(
        "gp.v1.InterfaceRow.QuartermasterPriority",
        named.as_str_name(),
    ))
}

/// A whole voxel as the fixed-point point at its corner, which is the voxel
/// a selector's ranking floors it back to.
fn fx_point(voxel: Voxel, at: &str) -> Result<[pharmakos_sim::math::fixed::Fx; 3], Error> {
    let axis = |value: i32| {
        i16::try_from(value)
            .map(pharmakos_sim::math::fixed::Fx::from_voxels)
            .map_err(|_| {
                Error::invalid(said!(
                    "{}: the waypoint before it is off the map",
                    pharmakos_proto::json::grammar::quoted_pointer(at)
                ))
            })
    };
    Ok([axis(voxel.x)?, axis(voxel.y)?, axis(voxel.z)?])
}

/// One `gp.v1.Voxel` out of a request.
fn read_voxel(value: &Json, at: &str) -> Result<Voxel, Error> {
    let axis = |name: &str| -> Result<i32, Error> {
        match value.get(name) {
            None => Ok(0),
            Some(Json::Number(lexeme)) => lexeme.parse::<i32>().map_err(|_| {
                Error::invalid(said!(
                    "{}: `{}` is a whole number of voxels",
                    pharmakos_proto::json::grammar::quoted_pointer(at),
                    pharmakos_proto::json::grammar::quoted(name)
                ))
            }),
            Some(other) => Err(Error::invalid(said!(
                "{}: `{}` is a whole number of voxels, and this is {}",
                pharmakos_proto::json::grammar::quoted_pointer(at),
                pharmakos_proto::json::grammar::quoted(name),
                other.kind()
            ))),
        }
    };
    Ok(Voxel {
        x: axis("x")?,
        y: axis("y")?,
        z: axis("z")?,
    })
}

#[cfg(test)]
mod tests {
    use super::displayed_place;

    /// Decisions-log item 333: a seat's dark beacons are a shortfall exactly
    /// when draw would outrun supply with every beacon lit (the shed past
    /// the headroom); held dark by the margin alone otherwise, whatever the
    /// shed's sign; and a record that kept no headroom is told by the
    /// shed's sign, as the build that wrote it told it.
    #[test]
    fn a_shortfall_is_told_where_draw_would_outrun_supply_with_every_beacon_lit() {
        use super::{DarkTold, dark_lines, dark_told};
        use crate::surface::DarkAtEnd;
        use pharmakos_sim::math::quantity::Kw;
        use pharmakos_sim::tables::SeatId;
        let dark = |shed: i32, headroom: Option<i32>| DarkAtEnd {
            seat: SeatId::new(0),
            ordinals: vec![5],
            shed: Kw::new(shed),
            headroom: headroom.map(Kw::new),
        };
        for (shed, headroom, told) in [
            (3, Some(0), DarkTold::Shed),
            (3, Some(2), DarkTold::Shed),
            (3, Some(3), DarkTold::Held),
            (3, Some(6), DarkTold::Held),
            (0, Some(0), DarkTold::Held),
            (-1, Some(0), DarkTold::Held),
            (-1, Some(-3), DarkTold::Unrelieved(2)),
            (0, Some(-1), DarkTold::Unrelieved(1)),
            (3, None, DarkTold::Shed),
            (0, None, DarkTold::Held),
            (-2, None, DarkTold::Held),
        ] {
            assert_eq!(
                dark_told(&dark(shed, headroom)).expect("it fits"),
                told,
                "shed {shed}, headroom {headroom:?}"
            );
        }
        assert!(
            dark_told(&dark(i32::MIN, Some(1))).is_err(),
            "refused, not saturated"
        );

        let mut prose = String::new();
        let entry = dark_lines(Some(&dark(3, Some(6))), 2, &mut prose).expect("told");
        assert!(entry.is_none(), "held dark is no shortfall");
        assert_eq!(
            prose,
            " When the segment ended, b_05 was dark, though supply would cover draw with it \
             lit: during a Push a dark beacon relights at once if lighting it, with its guns \
             armed, costs the grid nothing, and otherwise waits until the grid, with it lit and \
             its guns armed, has at least 2 kW spare. Raising its priority can relight it sooner, \
             where beacons that then rank below it can go dark instead."
        );
        let mut prose = String::new();
        let entry = dark_lines(Some(&dark(-1, Some(-3))), 2, &mut prose).expect("told");
        assert_eq!(
            entry.as_ref().and_then(|entry| entry.get("kw")),
            Some(&pharmakos_proto::json::Json::Number(String::from("-1"))),
            "short of power: the shortfall is told, its kW the shed"
        );
        assert_eq!(
            prose,
            " When the segment ended, b_05 was dark, and with every beacon lit, draw would \
             outrun supply by 2 kW."
        );
        let mut prose = String::new();
        assert_eq!(dark_lines(None, 2, &mut prose).expect("told"), None);
        assert!(prose.is_empty());
    }

    /// `get_briefing`'s `own_fire` (M5's `study3`): the seat's own rows of
    /// the record summed, its gun fire's `own` and its blasts' `hits`, and
    /// another seat's left out; nothing told before the first Push has
    /// ended, for a record that kept no count of either, and for a Push
    /// whose bus dropped events, since a count would then be short.
    #[test]
    fn own_fire_sums_the_seats_own_rows_or_tells_nothing() {
        use pharmakos_proto::json::Json;
        use pharmakos_sim::tables::SeatId;
        let fire = |seat: u8, own: u32| crate::surface::SentryFire {
            seat: SeatId::new(seat),
            at: [0, 0, 0],
            machine: 1,
            card: 1,
            reading: 1,
            own,
            other: 7,
        };
        let blast = |seat: u8, hits: u32| crate::surface::BlastOwn {
            seat: SeatId::new(seat),
            armament: 1,
            shells: 9,
            hits,
        };
        let facts = |sentry_fire, blast_own, dropped| super::RecapFacts {
            round: 1,
            ticks: 20,
            settled: Vec::new(),
            dark: Vec::new(),
            held: Vec::new(),
            failures: Vec::new(),
            dropped,
            tallies: Vec::new(),
            sentry_fire,
            blast_own,
            ward_drops: Some(Vec::new()),
            study: Some(Vec::new()),
            tampering: Some(crate::surface::Tampering::default()),
            reports: Some(Vec::new()),
        };
        let counted = facts(
            Some(vec![fire(0, 2), fire(1, 5), fire(0, 1)]),
            Some(vec![blast(0, 4), blast(1, 6)]),
            0,
        );
        let told = |fire_opened: u32, blast_hits: u32| {
            Some(Json::Object(vec![
                (
                    String::from("fire_opened"),
                    Json::Number(fire_opened.to_string()),
                ),
                (
                    String::from("blast_hits"),
                    Json::Number(blast_hits.to_string()),
                ),
            ]))
        };
        assert_eq!(
            super::own_fire(Some(&counted), SeatId::new(0)),
            Ok(told(3, 4))
        );
        assert_eq!(
            super::own_fire(Some(&counted), SeatId::new(1)),
            Ok(told(5, 6))
        );
        assert_eq!(
            super::own_fire(Some(&counted), SeatId::new(2)),
            Ok(told(0, 0))
        );
        assert_eq!(super::own_fire(None, SeatId::new(0)), Ok(None));
        for unkept in [
            facts(None, Some(Vec::new()), 0),
            facts(Some(Vec::new()), None, 0),
            facts(Some(vec![fire(0, 2)]), Some(Vec::new()), 1),
        ] {
            assert_eq!(super::own_fire(Some(&unkept), SeatId::new(0)), Ok(None));
        }
    }

    /// The recap's own-blast lines (M3; decisions-log item 301 (4)): one
    /// sentence an armament of the calling seat's rows, nothing for another
    /// seat's, and the one sentence that says so for a record that kept no
    /// count (a save of format version 9 or earlier).
    #[test]
    fn the_recap_tells_a_seat_its_own_blasts_or_that_none_were_counted() {
        use pharmakos_sim::tables::{Armament, SeatId, StructureKind};
        let mortar = Armament::Structure(StructureKind::Mortar).id();
        let facts = |blast_own| super::RecapFacts {
            round: 1,
            ticks: 20,
            settled: Vec::new(),
            dark: Vec::new(),
            held: Vec::new(),
            failures: Vec::new(),
            dropped: 0,
            tallies: Vec::new(),
            sentry_fire: Some(Vec::new()),
            blast_own,
            ward_drops: Some(Vec::new()),
            study: Some(Vec::new()),
            tampering: Some(crate::surface::Tampering::default()),
            reports: Some(Vec::new()),
        };
        let lines = |facts: &super::RecapFacts, seat: u8| {
            let (mut prose, mut unkept) = (String::new(), Vec::new());
            super::blast_lines(facts, SeatId::new(seat), &mut prose, &mut unkept);
            (prose, unkept)
        };
        let counted = facts(Some(vec![crate::surface::BlastOwn {
            seat: SeatId::new(1),
            armament: mortar,
            shells: 2,
            hits: 3,
        }]));
        assert_eq!(
            lines(&counted, 1),
            (
                String::from(" Your Mortar shells hit your own assets three times, in two blasts."),
                Vec::new()
            )
        );
        assert_eq!(
            lines(&counted, 0),
            (String::new(), Vec::new()),
            "seat 1's blasts are not seat 0's"
        );
        assert_eq!(
            lines(&facts(None), 0),
            (String::new(), vec![crate::strings::Unkept::BlastOwn])
        );
    }

    /// The recap's study lines (M5's `study4`; `study.md` section 4): the
    /// calling seat's own, grouped a sentence a kind, every Stake named and a
    /// fallen one said so; nothing of another seat's; and the one sentence
    /// that says so for a record that kept none.
    #[test]
    fn the_recap_groups_the_seats_own_study() {
        use crate::surface::StudyNote;
        use pharmakos_sim::study::Line;
        use pharmakos_sim::tables::SeatId;
        let seat = SeatId::new(0);
        let facts = |study| super::RecapFacts {
            round: 1,
            ticks: 6_000,
            settled: Vec::new(),
            dark: Vec::new(),
            held: Vec::new(),
            failures: Vec::new(),
            dropped: 0,
            tallies: Vec::new(),
            sentry_fire: Some(Vec::new()),
            blast_own: Some(Vec::new()),
            ward_drops: Some(Vec::new()),
            study,
            tampering: Some(crate::surface::Tampering::default()),
            reports: Some(Vec::new()),
        };
        let lines = |facts: &super::RecapFacts, seat: u8| {
            let (mut prose, mut unkept) = (String::new(), Vec::new());
            super::study_recap_lines(facts, SeatId::new(seat), &mut prose, &mut unkept);
            (prose, unkept)
        };
        let told = facts(Some(vec![
            StudyNote::Challenges {
                seat,
                stake: Some(2),
                passed: 3,
                kept: 3,
            },
            StudyNote::BenchLost {
                seat,
                stake: None,
                line: Line::Kin,
                times: 1,
                loose: 45,
            },
            StudyNote::BenchLost {
                seat,
                stake: Some(3),
                line: Line::Judgement,
                times: 2,
                loose: 0,
            },
            StudyNote::Entered {
                seat,
                line: Line::Judgement,
                proof: 1_200,
                steps: 1,
            },
            StudyNote::CleanBook {
                seat,
                stake: Some(0),
                proof: 300,
            },
            StudyNote::Challenges {
                seat,
                stake: None,
                passed: 1,
                kept: 0,
            },
            StudyNote::CleanBook {
                seat,
                stake: Some(1),
                proof: 20,
            },
            StudyNote::Countersigned {
                seat,
                stake: Some(0),
                proof: 120,
            },
            StudyNote::Entered {
                seat: SeatId::new(1),
                line: Line::Kin,
                proof: 9,
                steps: 0,
            },
        ]));
        let (prose, unkept) = lines(&told, 0);
        assert!(unkept.is_empty());
        let judgement = crate::strings::line_name(i64::from(Line::Judgement.id()));
        let kin = crate::strings::line_name(i64::from(Line::Kin.id()));
        assert_eq!(
            prose,
            format!(
                " The Ledger entered 1200 proof on {judgement} and granted one step. The Ledger \
                 found a clean book at b_00 (300 proof on each bench, kept) and b_01 (20 proof on \
                 each bench, kept). Challenges passed: 3 at b_02 (all kept) and 1 at a fallen \
                 Stake (loose). Your commander countersigned b_00 (120 proof kept). Benches \
                 closed at a fallen Stake on {kin} (45 loose proof lost) and at b_03 on \
                 {judgement}, twice (no loose proof lost)."
            )
        );
        assert_eq!(
            lines(&told, 1).0,
            format!(" The Ledger entered 9 proof on {kin}, not enough for a step yet."),
            "seat 1's own, and none of seat 0's"
        );
    }

    /// M7's `sense2`: the recap lists a seat's own late reports alone, in the
    /// order they were told, each with both its times, at most a page and then
    /// how many more; a record that holds no list says so, and one that holds
    /// none of the seat's says nothing, not that something is missing.
    #[test]
    fn the_recap_lists_a_seats_late_reports_in_the_order_told() {
        use crate::surface::{LateReport, Reported};
        use pharmakos_sim::math::quantity::Ms;
        let report = |seat: u8, told: i32, seen: i32, what: Reported| LateReport {
            seat: SeatId::new(seat),
            told_ms: Ms::new(told),
            seen_ms: Ms::new(seen),
            what,
        };
        let facts = |reports: Option<Vec<LateReport>>| crate::surface::RecapFacts {
            round: 2,
            ticks: 100,
            settled: Vec::new(),
            dark: Vec::new(),
            held: Vec::new(),
            failures: Vec::new(),
            dropped: 0,
            tallies: Vec::new(),
            sentry_fire: None,
            blast_own: None,
            ward_drops: None,
            study: None,
            tampering: None,
            reports,
        };
        let told = |facts: &crate::surface::RecapFacts, seat: u8| {
            let (mut prose, mut unkept) = (String::new(), Vec::new());
            super::late_report_lines(facts, SeatId::new(seat), &mut prose, &mut unkept);
            (prose, unkept)
        };
        let two = core::num::NonZeroU32::new(2).expect("two");
        let one = core::num::NonZeroU32::MIN;
        let held = facts(Some(vec![
            report(0, 60_000, -90_000, Reported::Refreshed(two)),
            report(1, 61_000, 30_000, Reported::Found(None)),
            report(0, 310_000, 220_000, Reported::Found(Some([4, 5, 6]))),
            report(0, 311_000, 300_000, Reported::Refreshed(one)),
        ]));
        assert_eq!(
            told(&held, 0),
            (
                String::from(
                    " Reported at 1:00, the first seen 1:30 before the Push began: 2 sightings \
                     refreshed. Reported at 5:10, seen at 3:40: an enemy beacon at (4, 5, 6). \
                     Reported at 5:11, seen at 5:00: 1 sighting refreshed."
                ),
                Vec::new()
            )
        );
        assert_eq!(
            told(&held, 1).0,
            " Reported at 1:01, seen at 30 s: an enemy beacon."
        );
        assert_eq!(told(&held, 2), (String::new(), Vec::new()));
        assert_eq!(
            told(&facts(None), 0),
            (String::new(), vec![crate::strings::Unkept::Reports])
        );
        let many =
            vec![report(0, 100, 50, Reported::Found(None)); super::RECAP_LINES_OF_A_KIND + 3];
        let (prose, _) = told(&facts(Some(many)), 0);
        assert_eq!(
            prose.matches("an enemy beacon.").count(),
            super::RECAP_LINES_OF_A_KIND
        );
        assert!(
            prose.ends_with("late reports; 3 more are not listed here."),
            "{prose}"
        );
    }

    /// The recap's study lines name a page of each kind and count the rest,
    /// so one answer stays a page however large a record a save holds; and a
    /// bench closed once is told as one (M5's `study4`).
    #[test]
    fn the_recap_names_a_page_of_each_kind_of_study() {
        use crate::surface::StudyNote;
        use pharmakos_sim::study::Line;
        use pharmakos_sim::tables::SeatId;
        let seat = SeatId::new(0);
        let facts = |study| super::RecapFacts {
            round: 1,
            ticks: 6_000,
            settled: Vec::new(),
            dark: Vec::new(),
            held: Vec::new(),
            failures: Vec::new(),
            dropped: 0,
            tallies: Vec::new(),
            sentry_fire: Some(Vec::new()),
            blast_own: Some(Vec::new()),
            ward_drops: Some(Vec::new()),
            study,
            tampering: Some(crate::surface::Tampering::default()),
            reports: Some(Vec::new()),
        };
        let lines = |facts: &super::RecapFacts, seat: SeatId| {
            let (mut prose, mut unkept) = (String::new(), Vec::new());
            super::study_recap_lines(facts, seat, &mut prose, &mut unkept);
            (prose, unkept)
        };
        let kin = crate::strings::line_name(i64::from(Line::Kin.id()));
        assert_eq!(
            lines(&facts(Some(Vec::new())), seat),
            (String::new(), Vec::new())
        );
        assert_eq!(
            lines(&facts(None), seat),
            (String::new(), vec![crate::strings::Unkept::Study]),
            "a record a save of version 12 or earlier read keeps none"
        );
        // A page of each kind, and the rest counted: a record a damaged save
        // holds can be large, and one answer stays a page.
        let many = |count: u32| {
            (0..count)
                .map(|stake| StudyNote::CleanBook {
                    seat,
                    stake: Some(stake),
                    proof: 1,
                })
                .collect::<Vec<StudyNote>>()
        };
        let (paged, _) = lines(
            &facts(Some(many(
                u32::try_from(super::RECAP_LINES_OF_A_KIND).expect("a page") + 2,
            ))),
            seat,
        );
        assert!(
            paged.ends_with("b_31 (1 proof on each bench, kept) and 2 more Stakes."),
            "{paged}"
        );
        assert!(!paged.contains("b_32"), "{paged}");
        let (one_more, _) = lines(
            &facts(Some(many(
                u32::try_from(super::RECAP_LINES_OF_A_KIND).expect("a page") + 1,
            ))),
            seat,
        );
        assert!(one_more.ends_with("and 1 more Stake."), "{one_more}");
        // One bench closed once.
        let (one, _) = lines(
            &facts(Some(vec![StudyNote::BenchLost {
                seat,
                stake: Some(0),
                line: Line::Kin,
                times: 1,
                loose: 7,
            }])),
            seat,
        );
        assert_eq!(
            one,
            format!(" A bench closed at b_00 on {kin} (7 loose proof lost).")
        );
    }

    /// A tampering row at (120, 88, 1), `after` ticks into its segment.
    fn tampered(
        seat: pharmakos_sim::tables::SeatId,
        after: u32,
        stake: Option<u32>,
        told: crate::surface::TamperTold,
    ) -> crate::surface::TamperNote {
        crate::surface::TamperNote {
            seat,
            after,
            stake,
            at: [120, 88, 1],
            told,
        }
    }

    /// The recap's tampering lines as `seat` is told them, of a record that
    /// holds `tampering`, and the records it says were not kept.
    fn tampering_lines(
        tampering: Option<crate::surface::Tampering>,
        seat: pharmakos_sim::tables::SeatId,
    ) -> (String, Vec<crate::strings::Unkept>) {
        let facts = super::RecapFacts {
            round: 1,
            ticks: 6_000,
            settled: Vec::new(),
            dark: Vec::new(),
            held: Vec::new(),
            failures: Vec::new(),
            dropped: 0,
            tallies: Vec::new(),
            sentry_fire: Some(Vec::new()),
            blast_own: Some(Vec::new()),
            ward_drops: Some(Vec::new()),
            study: Some(Vec::new()),
            tampering,
            reports: Some(Vec::new()),
        };
        let (mut prose, mut unkept) = (String::new(), Vec::new());
        super::tamper_recap_lines(&facts, seat, &mut prose, &mut unkept);
        (prose, unkept)
    }

    /// The recap's tampering lines (M6's `tamp4a`; `study.md` section 4), the
    /// toucher's: its own work, done or broken and why, and never the marks it
    /// left or the doubt they made.
    #[test]
    fn the_recap_tells_the_toucher_its_own_work_alone() {
        use crate::surface::{TamperTold, Tampering};
        use pharmakos_sim::tables::{SeatId, StructureKind};
        use pharmakos_sim::tamper::{Broken, BrokenBy, Mark, Stripped};
        let [ours, theirs] = [0, 1].map(SeatId::new);
        let sentry = StructureKind::Sentry;
        // 2:10 is 2 600 ticks at 20 a second.
        let done = |stripped| TamperTold::Done(stripped);
        let broken = |left, by| TamperTold::Broken(Broken { left, by });
        let seen = Mark::HandSeen {
            by: ours,
            machine: Some(sentry),
        };
        let told = Tampering {
            notes: vec![
                tampered(ours, 2_600, Some(1), done(Stripped::Machine(sentry))),
                tampered(theirs, 2_600, Some(2), TamperTold::Marked(seen)),
                tampered(ours, 2_700, Some(1), broken(84, Some(BrokenBy::Hit))),
                tampered(ours, 2_800, None, broken(19, None)),
                tampered(ours, 2_900, Some(1), done(Stripped::Stake)),
            ],
            doubt: vec![(theirs, 2)],
        };
        assert_eq!(
            tampering_lines(Some(told.clone()), ours),
            (
                String::from(
                    " At 2:10 your commander stripped the Sentry at (120, 88, 1), of their Stake \
                     e_01. Your commander's work at their Stake e_01 was broken at 2:15, with 4 s \
                     of it left: it was hit. Your commander's work at a Stake of theirs was broken \
                     at 2:20, with less than a second of it left. At 2:25 your commander stripped \
                     their Stake e_01, every machine there."
                ),
                Vec::new()
            )
        );
        assert_eq!(
            tampering_lines(Some(told), SeatId::new(2)),
            (String::new(), Vec::new()),
            "a seat with no part in it reads nothing"
        );
    }

    /// The defender's: each mark against its own Stakes, each scan of one, and
    /// its Stakes still in doubt.
    #[test]
    fn the_recap_tells_the_defender_its_marks_its_scans_and_its_doubt() {
        use crate::surface::{TamperTold, Tampering};
        use pharmakos_sim::tables::{SeatId, StructureKind};
        use pharmakos_sim::tamper::{Mark, ScanFound};
        let [ours, theirs] = [0, 1].map(SeatId::new);
        let sentry = Some(StructureKind::Sentry);
        let mark = |after, stake, mark| tampered(theirs, after, stake, TamperTold::Marked(mark));
        let scan = |after, found| tampered(theirs, after, Some(2), TamperTold::Scanned(found));
        let seen = |machine| Mark::HandSeen { by: ours, machine };
        let logged = |machine| Mark::LogAnomaly { machine };
        let quiet = ScanFound::default();
        let doubted = ScanFound {
            doubt: true,
            ..quiet
        };
        let mended = ScanFound {
            sentries: 1,
            core: true,
            ..doubted
        };
        let told = Tampering {
            notes: vec![
                mark(2_600, Some(2), seen(sentry)),
                mark(3_000, Some(0), seen(None)),
                mark(3_000, None, logged(sentry)),
                mark(3_000, Some(0), logged(None)),
                scan(4_000, mended),
                scan(4_100, doubted),
                scan(4_200, quiet),
            ],
            doubt: vec![(theirs, 0), (theirs, 3)],
        };
        assert_eq!(
            tampering_lines(Some(told.clone()), theirs).0,
            " A mark against b_02 at 2:10: the commander of seat 0 was seen at work at your Sentry \
             at (120, 88, 1). A mark against b_00 at 2:30: the commander of seat 0 was seen at \
             work at its key-core. A mark against a fallen Stake at 2:30: its Proving House logged \
             your Sentry at (120, 88, 1) running other than the rote installed for it. A mark \
             against b_00 at 2:30: its Proving House logged the core's own gun running other than \
             the rote installed for it. Scan at b_02 at 3:20: it found stripped, and mended, 1 \
             Sentry and the core's own gun; its doubt ended. Scan at b_02 at 3:25: no machine was \
             stripped, and its doubt ended. Scan at b_02 at 3:30: it found nothing. Still in \
             doubt: b_00 and b_03. Until your own commander scans it, a Stake in doubt studies \
             nothing, and a contact only Stakes in doubt have marked is unconfirmed."
        );
        assert_eq!(tampering_lines(Some(told), ours).0, "");
    }

    /// A page of lines and of Stakes, and the rest of each counted, the other
    /// seat's rows never among them; and the sentence for a record that kept
    /// none.
    #[test]
    fn the_recap_pages_its_tampering_and_says_when_none_was_kept() {
        use crate::surface::{TamperTold, Tampering};
        use pharmakos_sim::tables::SeatId;
        use pharmakos_sim::tamper::Broken;
        let seats = [0, 1].map(SeatId::new);
        let [ours, _] = seats;
        let page = u32::try_from(super::RECAP_LINES_OF_A_KIND).expect("a page");
        let broken = TamperTold::Broken(Broken { left: 0, by: None });
        let many = Tampering {
            notes: (0..page + 2)
                .flat_map(|after| seats.map(|seat| tampered(seat, after, None, broken)))
                .collect(),
            doubt: (0..=page).map(|stake| (ours, stake)).collect(),
        };
        let (paged, _) = tampering_lines(Some(many), ours);
        assert_eq!(paged.matches("was broken").count(), 32);
        let rest = "Those are the first 32 lines of tampering; 2 more are not listed here.";
        assert!(paged.contains(rest), "{paged}");
        assert!(paged.contains("b_31 and 1 more Stake."), "{paged}");
        assert_eq!(
            tampering_lines(None, ours),
            (String::new(), vec![crate::strings::Unkept::Tampering]),
            "a record a save of version 14 or earlier read keeps none"
        );
    }

    /// The recap's ward lines (M4's surety; decisions-log item 321): the
    /// calling seat's dropped wards, one sentence for each guarantor at each
    /// moment, in the record's order; nothing of another seat's; past
    /// [`super::RECAP_LINES_OF_A_KIND`] moments, a sentence for the rest; and
    /// the one sentence that says so for a record that kept none.
    #[test]
    fn the_recap_names_each_fallen_guarantor_and_the_wards_it_dropped() {
        use crate::surface::WardDrop;
        use pharmakos_sim::tables::SeatId;
        let drop = |seat: u8, after: u32, ward: u32, guarantor: u32, fell: bool| WardDrop {
            seat: SeatId::new(seat),
            after,
            ward,
            guarantor,
            fell,
        };
        let facts = |ward_drops| super::RecapFacts {
            round: 1,
            ticks: 6_000,
            settled: Vec::new(),
            dark: Vec::new(),
            held: Vec::new(),
            failures: Vec::new(),
            dropped: 0,
            tallies: Vec::new(),
            sentry_fire: Some(Vec::new()),
            blast_own: Some(Vec::new()),
            ward_drops,
            study: Some(Vec::new()),
            tampering: Some(crate::surface::Tampering::default()),
            reports: Some(Vec::new()),
        };
        let lines = |facts: &super::RecapFacts, seat: u8| {
            let (mut prose, mut unkept) = (String::new(), Vec::new());
            super::ward_lines(facts, SeatId::new(seat), &mut prose, &mut unkept);
            assert!(
                unkept.is_empty() == facts.ward_drops.is_some(),
                "the list is unkept exactly when the record holds none"
            );
            prose
        };
        // 4:12 is 5 040 ticks at 20 a second.
        let at = |ms: i32| {
            ms.checked_div(pharmakos_sim::math::quantity::MS_PER_TICK)
                .and_then(|ticks| u32::try_from(ticks).ok())
                .expect("a whole number of ticks")
        };
        let told = facts(Some(vec![
            drop(0, at(252_000), 3, 1, true),
            drop(1, at(252_000), 2, 1, true),
            drop(0, at(252_000), 4, 1, true),
            drop(0, at(300_000), 6, 0, false),
        ]));
        assert_eq!(
            lines(&told, 0),
            " Guarantor b_01 fell at 4:12: b_03 and b_04 dropped to Unkeyed. At 5:00 guarantor \
             b_00's holding stopped covering b_06: it dropped to Unkeyed."
        );
        assert_eq!(
            lines(&told, 1),
            " Guarantor b_01 fell at 4:12: b_02 dropped to Unkeyed.",
            "seat 1's own, and none of seat 0's"
        );
        assert_eq!(lines(&told, 2), "");
        let many: Vec<WardDrop> = (0..=super::RECAP_LINES_OF_A_KIND)
            .map(|moment| drop(0, u32::try_from(moment).expect("a moment"), 5, 1, true))
            .collect();
        assert!(lines(&facts(Some(many)), 0).ends_with(
            " Those are the first 32 of your wards' lines; 1 more are not listed here."
        ));
        assert_eq!(lines(&facts(None), 0), String::new());
    }
    use core::num::NonZeroU32;
    use pharmakos_sim::audit::final_audit;
    use pharmakos_sim::math::quantity::Money;
    use pharmakos_sim::rules::RulesTable;
    use pharmakos_sim::runner::MatchSettings;
    use pharmakos_sim::tables::SeatId;
    use pharmakos_sim::world::{World, WorldConfig};
    use std::path::Path;

    /// The displayed standing over a world whose lines differ: three seats,
    /// each with a different treasury, ranked in the order the score says by
    /// the audit's own `rank_of`, and the seat ranked first is the audit's
    /// only winner. The tie-break term by term is the sim's test
    /// (`crates/sim/tests/audit.rs`).
    #[test]
    fn a_three_seat_world_ranks_as_its_final_audit_does() {
        let rules = RulesTable::load(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("rules")
                .join("rules.v1.json"),
        )
        .expect("the shipped rules table");
        let mut world = World::new(&WorldConfig {
            match_seed: 0x0000_0000_ca5c_aded,
            seats: 3,
            rules,
            match_settings: MatchSettings {
                segment_lengths_ms: vec![60_000],
                round_limit: 3,
                first_round: None,
            },
        })
        .expect("a world");
        world.set_treasury(SeatId::new(0), Money::new(1_000));
        world.set_treasury(SeatId::new(1), Money::new(3_000));
        world.set_treasury(SeatId::new(2), Money::new(2_000));
        let audit = final_audit(&world);
        let place = |raw: u8| displayed_place(&world, SeatId::new(raw)).expect("a place");
        let shown: Vec<Option<u32>> = (0..3)
            .map(|raw| place(raw).rank.map(NonZeroU32::get))
            .collect();
        assert_eq!(shown, vec![Some(3), Some(1), Some(2)]);
        assert_eq!(audit.winners, vec![SeatId::new(1)]);
        for raw in 0..3_u8 {
            let held = place(raw);
            assert_eq!(held.of, 3);
            let own = audit
                .lines
                .iter()
                .find(|line| line.seat == SeatId::new(raw))
                .expect("every seat is audited");
            assert_eq!(i64::from(held.score), own.score.raw());
            let ahead = audit
                .lines
                .iter()
                .filter(|other| other.score > own.score)
                .count();
            assert_eq!(
                held.rank.map(NonZeroU32::get),
                u32::try_from(ahead).ok().and_then(|n| n.checked_add(1)),
                "seat {raw}: with every score distinct, the rank is the score's order"
            );
        }
    }

    /// The recap's licence line under the tally's fog rule (S3's plan, item
    /// 156; decisions-log item 145 (7)): between rounds a seat is told its own
    /// award at this settlement and nobody else's, and an award of an earlier
    /// round is not announced again; once the match has ended every seat's
    /// standing award is told, ascending by seat. The prose names the seat's
    /// own award at this settlement only.
    #[test]
    fn the_recaps_licence_line_keeps_the_fog_rule() {
        use pharmakos_proto::gp::v1::Licence;
        use pharmakos_proto::json::Json;
        let rules = RulesTable::load(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("rules")
                .join("rules.v1.json"),
        )
        .expect("the shipped rules table");
        let mut world = World::new(&WorldConfig {
            match_seed: 0x0000_0000_ca5c_aded,
            seats: 2,
            rules,
            match_settings: MatchSettings {
                segment_lengths_ms: vec![60_000],
                round_limit: 3,
                first_round: None,
            },
        })
        .expect("a world");
        assert!(world.award_licence_directly(SeatId::new(0), Licence::ResonanceSpire, 2));
        assert!(world.award_licence_directly(SeatId::new(1), Licence::ResonanceSpire, 1));
        let facts = super::RecapFacts {
            round: 2,
            ticks: 20,
            settled: Vec::new(),
            dark: Vec::new(),
            held: Vec::new(),
            failures: Vec::new(),
            dropped: 0,
            tallies: Vec::new(),
            sentry_fire: Some(Vec::new()),
            blast_own: Some(Vec::new()),
            ward_drops: Some(Vec::new()),
            study: Some(Vec::new()),
            tampering: Some(crate::surface::Tampering::default()),
            reports: Some(Vec::new()),
        };
        let row = |seat: &str, round: u32| {
            Json::Object(vec![
                (String::from("seat"), Json::String(String::from(seat))),
                (
                    String::from("licence"),
                    Json::String(String::from("resonance_spire")),
                ),
                (
                    String::from("round_awarded"),
                    Json::Number(round.to_string()),
                ),
            ])
        };
        let rows = super::licence_rows(&world).expect("the licences");
        let line = |seat: u8, ended: bool| {
            let mut prose = String::new();
            let told = super::licence_line(&rows, &facts, SeatId::new(seat), ended, &mut prose)
                .expect("a line");
            (told, prose)
        };

        assert_eq!(
            line(0, false),
            (
                Some(Json::Array(vec![row("seat.0", 2)])),
                String::from(" Licence awarded: Resonance Spire.")
            ),
            "seat 0 is told its own award at this settlement"
        );
        assert_eq!(
            line(1, false),
            (None, String::new()),
            "seat 1's award was an earlier round's, and seat 0's is not its to know"
        );
        assert_eq!(
            line(1, true),
            (
                Some(Json::Array(vec![row("seat.0", 2), row("seat.1", 1)])),
                String::from(
                    " The licences that stand at the match's end: seat 0's Resonance Spire, \
                     from round 2; seat 1's Resonance Spire, from round 1."
                )
            ),
            "at the match's end the fog lifts on every standing award, in words too (probw, \
             item 6)"
        );
        assert_eq!(
            line(0, true).1,
            " Licence awarded: Resonance Spire. The licences that stand at the match's end: \
             seat 0's Resonance Spire, from round 2; seat 1's Resonance Spire, from round 1.",
            "the seat's own line first, then every award that stands"
        );
    }
}
