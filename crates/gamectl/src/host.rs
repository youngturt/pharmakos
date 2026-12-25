// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `gamectl host`: serve one match to the Godot client over this process's own
//! stdio pipe.
//!
//! Decisions-log item 107 (2), confirmed by the owner as item 108 (2): the
//! Godot lobby spawns this command beside its executable, writes **one** config
//! line on its standard input, reads **one** announce line (the port, the match
//! id, the admin token and the human seat's token) from its standard output,
//! keeps standard input open for the life of the match and closes it on quit.
//! Every line of that protocol, and all of the hosting, is
//! `pharmakos_gateway::serve`; this file is the thirty lines the plan names as
//! run 2's place in this crate (skeleton plan T16, amended by
//! `docs/design/skeleton-plan-t16a-notes.md` section A (3)).
//!
//! # What it does, in order
//!
//! 1. **Refuses to run with a terminal on standard output.** The announce line
//!    carries two bearer tokens, and a token printed to a console is a token in
//!    a scrollback buffer, a screen share and a terminal log. A pipe is the only
//!    reader this command writes for.
//! 2. Reads the rules table to **text** — the gateway parses it, so this crate
//!    names no `pharmakos-sim` type here (item 107 (11)).
//! 3. Hands text, the template library's folder ([`LIBRARY_PATH`] under
//!    `--root`) and the built-in operator's factory ([`EasyOperators`], over
//!    the same rules text) to `serve::run`, with the process's own standard
//!    input and standard output. It returns when standard input reaches end
//!    of file, which is the whole of the shutdown protocol: no heartbeat and
//!    no clock; or at once, whatever its parent does, when a write the match
//!    needs fails (the gateway's boundary rule, `serve`'s `Writer`), saying
//!    why on standard error.
//!
//! # The operator's adapters (T18)
//!
//! `pharmakos-operator` depends on `pharmakos-proto` alone and is driven
//! through a call closure, `FnMut(&str, Json) -> Json` (decisions-log item
//! 111, decision C4). The gateway's two seams hand a closure over its own
//! `Request` instead. The adapters below are the whole of the bridge: they
//! wrap a method name and its params into a `Request` and hand the answer
//! back untouched, and they copy the operator's advice into the gateway's
//! plain types field for field. Nothing here decides anything.
//!
//! [`EasyOperators`] is the factory `serve::run` asks once the config line is
//! read: an Easy **built-in seat** for every seat that is not the human's
//! (plan, submit, `set_ready`), and an Easy **advisor** for every other seat
//! (its safe playbook and one suggestion per template). Each is a fresh
//! `Easy` built from the rules text, so no seat shares state with another.
//!
//! A built-in seat's round says on standard error what the gateway refused it
//! (S3's `opr3`, fix pass 2, item 5): the refusal that kept the round from
//! being read, every route estimate refused for another reason than
//! `NOT_FOUND`, each of which dropped the goal it weighed, and why last
//! round's failed stones were not all known when they were not
//! (`Played::failed_stones`), and what became of its guns at the core: what
//! was refused or left out, each kind stood down over its own traffic and
//! the Ledger's last word on the rest (M3's `gun3` and `site`). One line a
//! round, and none for a round with nothing to say ([`refusals_said`]). A line
//! standard error would not take is not dropped silently: it is counted by
//! its reason ([`Unsaid`], with `checked_add`, a count past `u64::MAX` said
//! as more than it), the next line that is written says how many went
//! unwritten before it, and what is still unsaid when the host ends is said
//! once by its last line ([`say_unsaid_at_close`]) or in the message of the
//! failure it ended on ([`with_unsaid`]). Standard error is the only door this command
//! has besides the announce line: the host's other counters (the dropped
//! connections) are the gateway's, which `serve.rs` writes into the audit log
//! it closes, and no seam takes a count of this crate's there. Returning the
//! error would not help: the gateway's caller of a built-in seat cannot act
//! on a full pipe.
//!
//! # Exit codes
//!
//! The table in [`crate::exit`], and nothing new:
//!
//! | code | when |
//! |---|---|
//! | 0 | the parent closed standard input and the match was put down |
//! | 1 | standard output is a terminal, so nothing was started |
//! | 2 | the rules table could not be read, the rules table is one the verifier refuses (S3's `vfyq2`, fix pass 5, item L8), or the config line was one this host refuses |
//! | 4 | the host could not start: no loopback bind, no entropy for a token, no private match cache; or it stopped because a write the match needed (a save, a sealed playbook, a replay chain, the audit log) failed, said with what the disk holds |
//!
//! Standard output belongs to the announce line alone. Everything else this
//! command has to say goes to standard error, which is where the lobby's
//! "host failed to start" message reads it from.
//!
//! The rules table and the template library are both read from `--root`, as
//! every other command reads the rules. Beside a shipped binary they are the
//! zip's `rules/` and `library/`, laid out like the repository's, and the
//! exported lobby passes the executable's folder as `--root` (decisions-log
//! item 117 (3)).

use std::io::{IsTerminal as _, Write};
use std::path::Path;

use pharmakos_gateway::Code;
use pharmakos_gateway::advice::{
    Advice, Draft, DraftPart, Drafting, StartHere, SuggestedValue, Suggestion,
};
use pharmakos_gateway::rpc::Request;
use pharmakos_gateway::serve::{self, Advisor, BuiltInSeat, Operators, Setup};
use pharmakos_operator::{
    Easy, FailedStones, Played, PushUnread, RulesError, SentryFault, SentryRound, StonesUnread,
    TapsUnread,
};
use pharmakos_proto::json::Json;

use crate::exit::Failure;
use crate::{rules, strings};

/// The built-in operator's factory: Easy for every seat, as a built-in seat
/// or as an advisor (see the module docs).
///
/// It holds one [`Easy`], read once from the public rules text, and the count
/// of lines its seats could not write ([`Unsaid`]), and hands every seat it
/// is asked about a fresh copy of that `Easy`. An `Easy` is its tuning rows
/// and nothing else, so a copy carries no state from one seat to the next,
/// and nothing about a seat can fail once the text has been read (S3's plan,
/// E22: the earlier factory re-read the text for every seat and swallowed a
/// refusal it had already ruled out as `None`).
#[derive(Clone, Debug)]
pub struct EasyOperators {
    easy: Easy,
    unsaid: std::sync::Arc<Unsaid>,
    /// The doctrine each seat plays where it is not Easy's own
    /// ([`pharmakos_operator::doctrine::Steward`]): only a scenario's seat
    /// names one.
    doctrines: std::collections::BTreeMap<u8, pharmakos_operator::doctrine::Steward>,
}

/// Why a built-in seat's line was not written to standard error.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnsaidReason {
    /// The reader hung up (`ErrorKind::BrokenPipe`): the lobby has gone.
    BrokenPipe,
    /// Any other write error.
    Other,
}

impl UnsaidReason {
    /// Every reason, in the order a line names them.
    pub const ALL: [UnsaidReason; 2] = [UnsaidReason::BrokenPipe, UnsaidReason::Other];

    /// Its name in a line.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            UnsaidReason::BrokenPipe => "broken_pipe",
            UnsaidReason::Other => "other",
        }
    }

    /// The reason a write error is counted under.
    #[must_use]
    pub fn of(error: &std::io::Error) -> UnsaidReason {
        match error.kind() {
            std::io::ErrorKind::BrokenPipe => UnsaidReason::BrokenPipe,
            _ => UnsaidReason::Other,
        }
    }
}

/// How many lines are unwritten for one reason: exactly a count, or more than
/// the largest count a `u64` holds, which is said as such and never wrapped
/// back to zero (fix pass 4, item 4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tally {
    /// Exactly this many.
    Exactly(u64),
    /// More than this many, `u64::MAX`.
    MoreThan(u64),
}

impl Tally {
    /// True when nothing is unwritten.
    const fn is_zero(self) -> bool {
        matches!(self, Tally::Exactly(0))
    }

    /// The tally in a line's words: the count, or "more than" it.
    fn words(self) -> String {
        match self {
            Tally::Exactly(count) => count.to_string(),
            Tally::MoreThan(count) => format!("more than {count}"),
        }
    }
}

/// The lines a host's built-in seats could not write to standard error, by
/// reason, since the last line that was written: shared by every seat of the
/// host, said by the next line that is written (`EasySeat`) and, for what
/// is still unsaid when the host ends, by its last line
/// ([`say_unsaid_at_close`], [`with_unsaid`]).
#[derive(Debug, Default)]
pub struct Unsaid {
    broken_pipe: std::sync::atomic::AtomicU64,
    other: std::sync::atomic::AtomicU64,
    /// Set when a reason's count would have gone past `u64::MAX`.
    broken_pipe_past: std::sync::atomic::AtomicBool,
    other_past: std::sync::atomic::AtomicBool,
}

impl Unsaid {
    const fn counter(
        &self,
        reason: UnsaidReason,
    ) -> (
        &std::sync::atomic::AtomicU64,
        &std::sync::atomic::AtomicBool,
    ) {
        match reason {
            UnsaidReason::BrokenPipe => (&self.broken_pipe, &self.broken_pipe_past),
            UnsaidReason::Other => (&self.other, &self.other_past),
        }
    }

    /// Add `more` lines to `reason`'s count with `checked_add`: a sum past
    /// `u64::MAX` leaves the count at its largest and marks it
    /// [`Tally::MoreThan`].
    fn add(&self, reason: UnsaidReason, more: u64) {
        use std::sync::atomic::Ordering::SeqCst;
        let (count, past) = self.counter(reason);
        if count
            .fetch_update(SeqCst, SeqCst, |held| held.checked_add(more))
            .is_err()
        {
            count.store(u64::MAX, SeqCst);
            past.store(true, SeqCst);
        }
    }

    /// Count one line not written for `reason`.
    pub fn count(&self, reason: UnsaidReason) {
        self.add(reason, 1);
    }

    /// How many lines are unwritten for `reason`.
    #[must_use]
    pub fn of(&self, reason: UnsaidReason) -> Tally {
        use std::sync::atomic::Ordering::SeqCst;
        let (count, past) = self.counter(reason);
        let held = count.load(SeqCst);
        if past.load(SeqCst) {
            Tally::MoreThan(held)
        } else {
            Tally::Exactly(held)
        }
    }

    /// Take the counts, leaving zero: what the next written line says.
    fn take(&self) -> Vec<(UnsaidReason, Tally)> {
        use std::sync::atomic::Ordering::SeqCst;
        UnsaidReason::ALL
            .iter()
            .map(|reason| {
                let (count, past) = self.counter(*reason);
                let held = count.swap(0, SeqCst);
                let tally = if past.swap(false, SeqCst) {
                    Tally::MoreThan(held)
                } else {
                    Tally::Exactly(held)
                };
                (*reason, tally)
            })
            .collect()
    }

    /// Put taken counts back, for a line that was not written either.
    fn restore(&self, taken: &[(UnsaidReason, Tally)]) {
        for (reason, tally) in taken {
            match tally {
                Tally::Exactly(count) => self.add(*reason, *count),
                Tally::MoreThan(_) => {
                    self.add(*reason, u64::MAX);
                    self.counter(*reason)
                        .1
                        .store(true, std::sync::atomic::Ordering::SeqCst);
                }
            }
        }
    }

    /// The taken counts that are above zero, in a line's words; empty when
    /// none is.
    fn said(taken: &[(UnsaidReason, Tally)]) -> Vec<(&'static str, String)> {
        taken
            .iter()
            .filter(|(_, tally)| !tally.is_zero())
            .map(|(reason, tally)| (reason.name(), tally.words()))
            .collect()
    }
}

/// The host's last line, for the counts still unsaid when it ends (fix pass
/// 4, item 4): written once, and nothing when there are none. A last line
/// standard error does not take either is counted like any other, and the
/// process then ends with no door left to say it through, as `main.rs` says
/// of standard error itself.
pub fn say_unsaid_at_close(said: &mut dyn Write, unsaid: &Unsaid) {
    let taken = unsaid.take();
    let earlier = Unsaid::said(&taken);
    if earlier.is_empty() {
        return;
    }
    if let Err(error) = writeln!(said, "{}", strings::operator_unsaid_at_close(&earlier)) {
        unsaid.restore(&taken);
        unsaid.count(UnsaidReason::of(&error));
    }
}

/// A failure's message the host ends on, with the counts still unsaid after
/// it (fix pass 4, item 4): `main.rs` writes it to standard error.
#[must_use]
pub fn with_unsaid(message: String, unsaid: &Unsaid) -> String {
    let earlier = Unsaid::said(&unsaid.take());
    if earlier.is_empty() {
        message
    } else {
        format!("{message} {}", strings::operator_unsaid(&earlier))
    }
}

impl EasyOperators {
    /// A factory scoring with this rules text: the same text the host is
    /// handed (`Setup.rules_json`, decision C17).
    ///
    /// # Errors
    ///
    /// [`RulesError`] when the operator cannot read its rows from the text,
    /// said once here rather than once per seat.
    pub fn new(rules_json: &str) -> Result<EasyOperators, RulesError> {
        Ok(EasyOperators {
            easy: Easy::new(rules_json)?,
            unsaid: std::sync::Arc::default(),
            doctrines: std::collections::BTreeMap::new(),
        })
    }

    /// Seat `seat`'s built-in operator plays `steward`, a doctrine a
    /// scenario names (decisions-log item 264; S4's plan, section 8.4). Its
    /// advisor, which no scenario seats, plays Easy's own.
    pub fn set_doctrine(&mut self, seat: u8, steward: pharmakos_operator::doctrine::Steward) {
        self.doctrines.insert(seat, steward);
    }

    /// The lines this host's built-in seats could not write, by reason, not
    /// yet said by a line that was: shared with every seat it builds, and
    /// held by [`run`] past the factory's hand-over so the host's last line
    /// can say them.
    #[must_use]
    pub fn unsaid(&self) -> std::sync::Arc<Unsaid> {
        std::sync::Arc::clone(&self.unsaid)
    }
}

impl EasyOperators {
    /// Easy's mind playing `steward`, or its own doctrine for `None`, and
    /// saying its refusals on this command's standard error.
    fn seat(&self, steward: Option<pharmakos_operator::doctrine::Steward>) -> EasySeat {
        let easy = match steward {
            Some(steward) => self.easy.clone().playing(steward),
            None => self.easy.clone(),
        };
        EasySeat {
            easy,
            said: Box::new(std::io::stderr()),
            unsaid: std::sync::Arc::clone(&self.unsaid),
        }
    }
}

impl Operators for EasyOperators {
    // `Option` is the gateway's trait (`serve::Operators`); this factory
    // always answers, because the one way it could fail, a rules text Easy
    // cannot read, was refused when it was made.
    fn built_in(&mut self, seat: u8) -> Option<Box<dyn BuiltInSeat>> {
        // A seat no scenario named a doctrine for plays Easy's own: the
        // lobby's seats, and every `builtin` seat whose file names none.
        Some(Box::new(self.seat(self.doctrines.get(&seat).cloned())))
    }

    // The lobby's choice of a shipped doctrine (S4's `seat1`), checked by the
    // gateway from the library or the save: Easy's mind playing it.
    fn built_in_playing(
        &mut self,
        _seat: u8,
        doctrine: &pharmakos_proto::doctrine::Checked,
    ) -> Option<Box<dyn BuiltInSeat>> {
        let steward = pharmakos_operator::doctrine::Steward::checked(doctrine.clone());
        Some(Box::new(self.seat(Some(steward))))
    }

    fn advisor(&mut self, _seat: u8) -> Option<Box<dyn Advisor>> {
        Some(Box::new(EasyAdvisor {
            easy: self.easy.clone(),
            steward: false,
            may_draft: true,
        }))
    }

    // The lobby's choice of a shipped doctrine for the person's own Steward
    // (M4's `draft0`), checked by the gateway from the library or the save:
    // Easy's mind advising by it.
    fn advisor_playing(
        &mut self,
        _seat: u8,
        doctrine: &pharmakos_proto::doctrine::Checked,
    ) -> Option<Box<dyn Advisor>> {
        let steward = pharmakos_operator::doctrine::Steward::checked(doctrine.clone());
        Some(Box::new(EasyAdvisor {
            easy: self.easy.clone().playing(steward),
            steward: true,
            may_draft: true,
        }))
    }
}

/// Easy playing a seat, and where its round says what was refused: this
/// command's standard error (the module docs).
struct EasySeat {
    easy: Easy,
    said: Box<dyn Write + Send>,
    unsaid: std::sync::Arc<Unsaid>,
}

impl BuiltInSeat for EasySeat {
    fn title(&self) -> pharmakos_gateway::strings::SeatTitle {
        pharmakos_gateway::strings::SeatTitle::Easy
    }

    fn plan(&mut self, seat: u8, call: &mut dyn FnMut(&Request) -> Json) {
        let mut bridged = bridge(call);
        let played = self.easy.play(seat, &mut bridged);
        if let Some(line) = refusals_said(seat, &played) {
            self.say(&line);
        }
    }
}

impl EasySeat {
    /// Write one line, with the count of lines not written before it; a line
    /// that is not written is counted by its reason and its earlier counts
    /// kept for the next (the module docs).
    fn say(&mut self, line: &str) {
        let taken = self.unsaid.take();
        let earlier = Unsaid::said(&taken);
        let written = if earlier.is_empty() {
            writeln!(self.said, "{line}")
        } else {
            writeln!(self.said, "{line} {}", strings::operator_unsaid(&earlier))
        };
        if let Err(error) = written {
            self.unsaid.restore(&taken);
            self.unsaid.count(UnsaidReason::of(&error));
        }
    }
}

/// What a built-in seat's round says on standard error (the module docs):
/// the refusal that kept it from being read, the route estimates refused
/// for another reason than `NOT_FOUND`, the refusal of its Sentry's target,
/// that of its kin-mark rote's read, and what became of its guns at the
/// core ([`guns_said`]); `None` when there is nothing to say.
#[must_use]
pub fn refusals_said(seat: u8, played: &Played) -> Option<String> {
    let read = played.refused.as_ref().map(|refused| {
        strings::operator_read_refused(&refused.method, &refused.code, &refused.message)
    });
    let estimates: Vec<(&str, &str)> = played
        .estimates_refused
        .iter()
        .map(|refused| (refused.code.as_str(), refused.message.as_str()))
        .collect();
    let estimates =
        (!estimates.is_empty()).then(|| strings::operator_estimates_refused(&estimates));
    let stones = stones_unread(&played.failed_stones);
    let taps = played.taps_unread.as_ref().map(taps_unread);
    let sentry = match &played.sentry {
        SentryRound::Refused(refused) => Some(strings::operator_sentry_refused(
            &refused.method,
            &refused.code,
            &refused.message,
        )),
        SentryRound::Unchecked { refused } => Some(strings::operator_sentry_unchecked(
            &refused.method,
            &refused.code,
            &refused.message,
        )),
        SentryRound::Kept { code, refused } => Some(strings::operator_sentry_kept(
            code.as_deref(),
            &refused.method,
            &refused.code,
            &refused.message,
        )),
        SentryRound::NotComposed(fault) => {
            Some(strings::operator_sentry_not_composed(match fault {
                SentryFault::Arithmetic => {
                    "a way, a column or a distance did not fit the arithmetic"
                }
                SentryFault::Unpriced => "its step could not be priced",
            }))
        }
        SentryRound::NotWanted
        | SentryRound::Withdrawn
        | SentryRound::NoClearFacing
        | SentryRound::Stands { .. }
        | SentryRound::Kinned { .. }
        | SentryRound::Faced { .. }
        | SentryRound::Recycled { .. }
        | SentryRound::Stranded { .. }
        | SentryRound::Unfunded
        | SentryRound::NotSealed
        | SentryRound::Raised { .. }
        | SentryRound::Turned { .. }
        | SentryRound::Dropped { .. } => None,
    };
    let kin = played.kin_unread.as_ref().map(|refused| {
        strings::operator_kin_unread(&refused.method, &refused.code, &refused.message)
    });
    let rote = played
        .rote_missing
        .as_deref()
        .map(strings::operator_rote_missing);
    let network = match &played.network {
        pharmakos_operator::NetworkRound::Refused(refused) => Some(
            strings::operator_network_refused(&refused.method, &refused.code, &refused.message),
        ),
        pharmakos_operator::NetworkRound::NotWanted
        | pharmakos_operator::NetworkRound::CoreNotVouched
        | pharmakos_operator::NetworkRound::CoreNotBuilding
        | pharmakos_operator::NetworkRound::NoPartner
        | pharmakos_operator::NetworkRound::Joined { .. }
        | pharmakos_operator::NetworkRound::NotSealed
        | pharmakos_operator::NetworkRound::Withdrawn { .. }
        | pharmakos_operator::NetworkRound::Written { .. } => None,
    };
    let guns = guns_said(played);
    let study = study_said(played);
    let said: Vec<String> = read
        .into_iter()
        .chain(estimates)
        .chain(stones)
        .chain(taps)
        .chain(sentry)
        .chain(kin)
        .chain(rote)
        .chain(network)
        .chain(guns)
        .chain(study)
        .collect();
    (!said.is_empty()).then(|| strings::operator_round(seat, played.round, &said.join(" ")))
}

/// What became of the round's Proving House and scans, when it is worth
/// saying: a refused call for either, and an own-fire card read false for
/// want of the record (M5's `study3`).
fn study_said(played: &Played) -> Vec<String> {
    let house =
        match &played.house {
            pharmakos_operator::HouseRound::Refused(refused) => Some(
                strings::operator_house_refused(&refused.method, &refused.code, &refused.message),
            ),
            pharmakos_operator::HouseRound::NotWanted
            | pharmakos_operator::HouseRound::Stands { .. }
            | pharmakos_operator::HouseRound::Waiting { .. }
            | pharmakos_operator::HouseRound::LineHeld { .. }
            | pharmakos_operator::HouseRound::NoStake { .. }
            | pharmakos_operator::HouseRound::Poor { .. }
            | pharmakos_operator::HouseRound::NoColumn { .. }
            | pharmakos_operator::HouseRound::Unfunded { .. }
            | pharmakos_operator::HouseRound::NotSealed
            | pharmakos_operator::HouseRound::Withdrawn { .. }
            | pharmakos_operator::HouseRound::NotOffered { .. }
            | pharmakos_operator::HouseRound::NotComposed
            | pharmakos_operator::HouseRound::LastWordFirst { .. }
            | pharmakos_operator::HouseRound::Written { .. } => None,
        };
    let scan =
        match &played.scan {
            pharmakos_operator::ScanRound::Refused(refused) => Some(
                strings::operator_scan_refused(&refused.method, &refused.code, &refused.message),
            ),
            pharmakos_operator::ScanRound::NotWanted
            | pharmakos_operator::ScanRound::NoBench
            | pharmakos_operator::ScanRound::NotSealed
            | pharmakos_operator::ScanRound::Withdrawn { .. }
            | pharmakos_operator::ScanRound::Written { .. } => None,
        };
    let doubt =
        match &played.doubt {
            pharmakos_operator::DoubtRound::Refused(refused) => Some(
                strings::operator_doubt_refused(&refused.method, &refused.code, &refused.message),
            ),
            pharmakos_operator::DoubtRound::Unread => Some(strings::operator_doubt_unread()),
            pharmakos_operator::DoubtRound::NotWanted
            | pharmakos_operator::DoubtRound::NoneInDoubt
            | pharmakos_operator::DoubtRound::Countersigned
            | pharmakos_operator::DoubtRound::NotPassed { .. }
            | pharmakos_operator::DoubtRound::NotSealed
            | pharmakos_operator::DoubtRound::Withdrawn { .. }
            | pharmakos_operator::DoubtRound::Written { .. } => None,
        };
    let strip =
        match &played.strip {
            pharmakos_operator::StripRound::Refused(refused) => Some(
                strings::operator_strip_refused(&refused.method, &refused.code, &refused.message),
            ),
            pharmakos_operator::StripRound::Unread => Some(strings::operator_strip_unread()),
            pharmakos_operator::StripRound::NotWanted
            | pharmakos_operator::StripRound::NoneSeen
            | pharmakos_operator::StripRound::TooFar
            | pharmakos_operator::StripRound::NotSealed
            | pharmakos_operator::StripRound::Withdrawn { .. }
            | pharmakos_operator::StripRound::Written { .. } => None,
        };
    let own_fire = played
        .own_fire_untold
        .then(strings::operator_own_fire_untold);
    house
        .into_iter()
        .chain(scan)
        .chain(doubt)
        .chain(strip)
        .chain(own_fire)
        .collect()
}

/// What became of the round's guns at the core, when it is worth saying: a
/// refused call that armed none, each kind stood down over the seat's own
/// traffic and the Ledger's last word on the guns left firing, then each gun
/// left out with its reason (M3's `gun3` and `site`; decisions-log items 306
/// and 308).
fn guns_said(played: &Played) -> Vec<String> {
    let mut said = Vec::new();
    match &played.guns {
        pharmakos_operator::GunsRound::Refused(refused) => said.push(
            strings::operator_guns_refused(&refused.method, &refused.code, &refused.message),
        ),
        pharmakos_operator::GunsRound::Written {
            stood_down,
            last_word,
            ..
        } => {
            said.extend(stood_down.iter().map(stood_down_said));
            said.extend(last_word_said(last_word));
        }
        pharmakos_operator::GunsRound::NotWanted
        | pharmakos_operator::GunsRound::Basic
        | pharmakos_operator::GunsRound::NoneArmed
        | pharmakos_operator::GunsRound::Withdrawn
        | pharmakos_operator::GunsRound::NotSealed => {}
    }
    let unarmed = played.unarmed.iter().map(|unarmed| match unarmed {
        pharmakos_operator::Unarmed::Missing(rote) => strings::operator_gun_rote_missing(rote),
        pharmakos_operator::Unarmed::NoStandDown(gun) => {
            strings::operator_gun_no_stand_down(gun_word(*gun))
        }
        pharmakos_operator::Unarmed::ListUnread(refused) => {
            strings::operator_gun_list_unread(&refused.method, &refused.code, &refused.message)
        }
        pharmakos_operator::Unarmed::Locked(gun) => strings::operator_gun_locked(gun_word(*gun)),
    });
    said.extend(unarmed);
    said
}

/// One gun of a kind, in the host's words.
const fn gun_word(gun: pharmakos_proto::doctrine::Gun) -> &'static str {
    match gun {
        pharmakos_proto::doctrine::Gun::Core => "core gun",
        pharmakos_proto::doctrine::Gun::Autocannon => "autocannon",
        pharmakos_proto::doctrine::Gun::Mortar => "mortar",
    }
}

/// Why a kind of gun at the core stood down (M3's `site`).
fn stood_down_said(kind: &pharmakos_operator::StoodDown) -> String {
    let gun = gun_word(kind.gun);
    match kind.why {
        pharmakos_operator::OverTraffic::Walked => strings::operator_gun_stood_down_walked(gun),
        pharmakos_operator::OverTraffic::Untold => strings::operator_gun_stood_down_untold(gun),
        pharmakos_operator::OverTraffic::Warned(pharmakos_operator::Warning {
            code,
            named: true,
        }) => strings::operator_gun_stood_down_warned(gun, code),
        pharmakos_operator::OverTraffic::Warned(pharmakos_operator::Warning {
            code,
            named: false,
        }) => strings::operator_gun_stood_down_counted(gun, code),
    }
}

/// What the Ledger's last word left as sealed over a gun it warned fires on
/// the seat's own units (M3's `site`): each warned kind with no stand-down
/// rote, and why a second seal did not take the first one's place. A second
/// seal that did is said by its stood-down kinds.
fn last_word_said(last_word: &pharmakos_operator::LastWord) -> Vec<String> {
    let left = |guns: &[pharmakos_proto::doctrine::Gun]| -> Vec<String> {
        guns.iter()
            .map(|gun| strings::operator_gun_warned_no_stand_down(gun_word(*gun)))
            .collect()
    };
    match last_word {
        pharmakos_operator::LastWord::Clear => Vec::new(),
        pharmakos_operator::LastWord::Resealed { no_stand_down }
        | pharmakos_operator::LastWord::NoStandDown(no_stand_down) => left(no_stand_down),
        pharmakos_operator::LastWord::Withdrawn => {
            vec![strings::operator_gun_last_word(
                strings::GUN_LAST_WORD_WITHDRAWN,
            )]
        }
        pharmakos_operator::LastWord::NotSealed => {
            vec![strings::operator_gun_last_word(
                strings::GUN_LAST_WORD_NOT_SEALED,
            )]
        }
        pharmakos_operator::LastWord::Refused(refused) => {
            vec![strings::operator_gun_reseal_refused(
                &refused.method,
                &refused.code,
                &refused.message,
            )]
        }
        pharmakos_operator::LastWord::Unread(refused) => {
            vec![strings::operator_gun_report_unread(&refused.message)]
        }
    }
}

/// Why the tap probe composed no tap, when it could not say (S3's `vcap`).
fn taps_unread(unread: &TapsUnread) -> String {
    match unread {
        TapsUnread::Refused(refused) => {
            strings::operator_taps_refused(&refused.method, &refused.code, &refused.message)
        }
        TapsUnread::Spent { answered, pairs } => strings::operator_taps_spent(*answered, *pairs),
        TapsUnread::LeftOutWithNoneListed { part } => {
            strings::operator_taps_left_out_with_none_listed(*part)
        }
        TapsUnread::StepPastThePart { part, path } => {
            strings::operator_taps_step_past_the_part(*part, path)
        }
        TapsUnread::PastTheTarget => strings::operator_taps_past_the_target(),
    }
}

/// Why last round's failed stones were not all known, when they were not.
fn stones_unread(stones: &FailedStones) -> Option<String> {
    let FailedStones::Unread { why, .. } = stones else {
        return None;
    };
    Some(match why {
        StonesUnread::Push(PushUnread::Resumed) => strings::operator_push_not_in_feed(),
        StonesUnread::Push(PushUnread::PastPages) => {
            strings::operator_failures_past_pages(pharmakos_operator::easy::PAGES_MAX)
        }
        StonesUnread::NoCarriedSeal => strings::operator_no_carried_seal(),
        StonesUnread::CarriedOfRound(round) => strings::operator_carried_of_round(*round),
        StonesUnread::CarriedUnread(refused) => {
            strings::operator_carried_unread(&refused.method, &refused.code, &refused.message)
        }
    })
}

/// Easy advising a seat. It drafts the seat's round only for a seat with a
/// Steward of its own (M4's `draft1`), whose doctrine it plays, and only
/// while its host files drafts (`stop_drafting`). A seat with none is
/// advised by Easy's own doctrine and drafted nothing.
#[derive(Debug)]
struct EasyAdvisor {
    easy: Easy,
    /// Whether the seat has a Steward of its own.
    steward: bool,
    /// Whether the host files drafts.
    may_draft: bool,
}

impl Advisor for EasyAdvisor {
    fn advise(&mut self, seat: u8, call: &mut dyn FnMut(&Request) -> Json) -> Advice {
        let mut bridged = bridge(call);
        advice_of(if self.steward && self.may_draft {
            self.easy.advise_drafting(seat, &mut bridged)
        } else {
            self.easy.advise(seat, &mut bridged)
        })
    }

    // The person's own Steward as they left it in the rule list (M4's
    // `stew0`): Easy's mind advising by it, and drafting its round, from the
    // next Lull on.
    fn advise_by(&mut self, doctrine: &pharmakos_proto::doctrine::Checked) -> bool {
        let steward = pharmakos_operator::doctrine::Steward::checked(doctrine.clone());
        self.easy = self.easy.clone().playing(steward);
        self.steward = true;
        true
    }

    fn stop_drafting(&mut self) {
        self.may_draft = false;
    }
}

/// The operator's call closure over the gateway's: a method name and params
/// in, a `Request` to the seat's own door, the answer back as it came.
fn bridge(call: &mut dyn FnMut(&Request) -> Json) -> impl FnMut(&str, Json) -> Json + '_ {
    move |method: &str, params: Json| {
        call(&Request {
            id: Json::Number(String::from("1")),
            method: method.to_owned(),
            params,
        })
    }
}

/// The operator's advice in the gateway's plain types, field for field.
#[must_use]
fn advice_of(advice: pharmakos_operator::Advice) -> Advice {
    Advice {
        safe_playbook_jsonc: advice.safe_playbook_jsonc,
        suggestions: advice
            .suggestions
            .into_iter()
            .map(|suggestion| Suggestion {
                template_id: suggestion.template_id,
                parameters: suggestion
                    .parameters
                    .into_iter()
                    .map(|value| SuggestedValue {
                        pointer: value.pointer,
                        value: value.value,
                    })
                    .collect(),
                why: suggestion.why,
                why_card: suggestion.why_card,
            })
            .collect(),
        start_here: advice.start_here.map(|start| StartHere {
            template_id: start.template_id,
            why: start.why,
        }),
        // The round the seat's own Steward drafted (M4's `draft1`), which
        // the gateway checks once more when it files it.
        drafting: match advice.drafting {
            pharmakos_operator::Drafting::Nothing => Drafting::Nothing,
            pharmakos_operator::Drafting::Drafted(draft) => Drafting::Drafted(Draft {
                playbook_jsonc: draft.playbook_jsonc,
                parts: draft
                    .parts
                    .into_iter()
                    .map(|part| DraftPart {
                        pointer: part.pointer,
                        card: part.card,
                        line: part.line,
                    })
                    .collect(),
                doctrine_id: draft.doctrine_id,
            }),
            pharmakos_operator::Drafting::Undrafted(undrafted) => {
                Drafting::Undrafted(undrafted_sentence(undrafted))
            }
        },
    }
}

/// Why the Steward's round could not be drafted, in one sentence of English
/// on one line, as the gateway files it (M4's `draft1`).
#[must_use]
pub fn undrafted_sentence(undrafted: pharmakos_operator::Undrafted) -> String {
    match undrafted {
        pharmakos_operator::Undrafted::Unread => {
            String::from("the drafted text does not read once its comments are gone")
        }
        pharmakos_operator::Undrafted::NoRoute => String::from("the drafted text carries no route"),
        pharmakos_operator::Undrafted::NoParts => {
            String::from("no step of the drafted route is one a card wrote")
        }
        pharmakos_operator::Undrafted::Unplaced => {
            String::from("a part's step was not found to write its comment above")
        }
        pharmakos_operator::Undrafted::NoCard => {
            String::from("a step's claim names no card of the doctrine")
        }
        pharmakos_operator::Undrafted::Refused(refused) => format!(
            "a call the draft made, {}, was answered {}, which no round plans for",
            refused.method, refused.code
        ),
    }
}

/// The template library, relative to the root: the flat `library/` folder
/// the gateway reads to list and instantiate templates (decisions-log item
/// 111, decision C13), beside [`crate::rules::RULES_PATH`].
///
/// Beside a shipped binary it is the zip's `library/`, next to `gamectl` and
/// `rules/`, as in a checkout (decisions-log item 117 (3)); the zip's manifest
/// golden pins the three templates' paths.
pub const LIBRARY_PATH: &str = "library";

/// Host one match until standard input closes, with the Push view's test switch
/// in it when `unreported_view` is set (`--unreported-view`;
/// `serve::run_with_unreported_view`). The switch itself starts off, and only
/// the game client's own calls turn it.
///
/// # Errors
///
/// As the module's exit-code table: [`crate::exit::Exit::Usage`] with a
/// terminal on standard output, [`crate::exit::Exit::Input`] for an unreadable
/// rules table or a refused config line, and [`crate::exit::Exit::Internal`]
/// when the host could not start.
pub fn run(root: &Path, unreported_view: bool) -> Result<String, Failure> {
    if std::io::stdout().is_terminal() {
        return Err(Failure::usage(strings::host_on_a_terminal()));
    }
    let (setup, unsaid) = setup(root)?;
    let announced = std::cell::Cell::new(false);
    let announce = Recorded {
        inner: std::io::stdout().lock(),
        wrote: &announced,
    };
    let served = if unreported_view {
        serve::run_with_unreported_view(setup, std::io::stdin(), announce)
    } else {
        serve::run(setup, std::io::stdin(), announce)
    };
    // The host has ended: what its seats could not write is said once, in
    // the message of the failure it ended on or in a last line of its own. A
    // failure before the announce line is a match that could not be hosted;
    // one after it, a match that stopped.
    served.map_err(|error| {
        let said = if announced.get() {
            strings::host_stopped(&error.to_string())
        } else {
            strings::host_refused(&error.to_string())
        };
        let message = with_unsaid(said, &unsaid);
        if error.code() == Code::InvalidArgument {
            Failure::input(message)
        } else {
            Failure::internal(message)
        }
    })?;
    say_unsaid_at_close(&mut std::io::stderr(), &unsaid);
    // Nothing more goes to standard output: the announce line was the whole of
    // what this command writes there.
    Ok(String::new())
}

/// What every host this binary runs hands the gateway: the rules table's
/// text, the template library's folder and Easy for every seat, with the
/// count of lines Easy's seats could not write. One function for `host` and
/// for the external seat's commands ([`crate::external`]), so the two hosts
/// seat the same operator over the same files.
///
/// # Errors
///
/// [`crate::exit::Exit::Input`] for a rules table that cannot be read, or
/// that Easy cannot score with.
pub fn setup(root: &Path) -> Result<(Setup, std::sync::Arc<Unsaid>), Failure> {
    let path = root.join(rules::RULES_PATH);
    let rules_json = std::fs::read_to_string(&path).map_err(|error| {
        Failure::input(strings::unreadable(
            "rules table",
            &crate::display(&path),
            &error.to_string(),
        ))
    })?;
    let operators = EasyOperators::new(&rules_json).map_err(|error| {
        Failure::input(strings::unreadable(
            "rules table",
            &crate::display(&path),
            &error.to_string(),
        ))
    })?;
    let unsaid = operators.unsaid();
    let setup = Setup {
        rules_json,
        // A path, not a check: the gateway reads the folder on every
        // `list_templates` and says so when it cannot, and a checkout always
        // has one.
        library: Some(root.join(LIBRARY_PATH)),
        // The lobby's host keeps the player's own library, under the data
        // root beside the match cache (decisions-log item 263).
        player_library: true,
        // Easy for every seat: it plays the seats nobody at this machine
        // plays and advises the human's (T18).
        operators: Box::new(operators),
    };
    Ok((setup, unsaid))
}

/// Standard output, recording whether anything was written to it: the
/// announce line is the only thing this command writes there, so a byte
/// written is the match announced. Plumbing only, no gateway type.
struct Recorded<'a, W: Write> {
    inner: W,
    wrote: &'a std::cell::Cell<bool>,
}

impl<W: Write> Write for Recorded<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let written = self.inner.write(bytes)?;
        if written > 0 {
            self.wrote.set(true);
        }
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use pharmakos_operator::{Refused, Submitted};

    use super::*;

    /// A seat the gateway gives a shipped doctrine plays that doctrine, not
    /// Easy's own (S4's `seat1`): the seat both doors build is one builder's.
    #[test]
    fn a_seat_given_a_doctrine_plays_it() {
        let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let text = std::fs::read_to_string(root.join(rules::RULES_PATH)).expect("the rules");
        let factory = EasyOperators::new(&text).expect("the committed rules");
        let read = pharmakos_plan_core::library::doctrine_file(
            &root.join("scenarios/doctrines/never_vouch.jsonc"),
        )
        .expect("the never-vouch arm");
        let played = factory.seat(Some(pharmakos_operator::doctrine::Steward::checked(
            read.checked.clone(),
        )));
        assert_eq!(played.easy.steward().id(), "never_vouch");
        assert_eq!(factory.seat(None).easy.steward().id(), "easy");
    }

    /// E22: the factory reads the rules text once and answers for every seat
    /// it is asked about, as a built-in seat and as an advisor, with no
    /// refusal left to swallow.
    #[test]
    fn the_factory_answers_for_every_seat_from_one_reading() {
        let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let text = std::fs::read_to_string(root.join(rules::RULES_PATH)).expect("the rules");
        let mut factory = EasyOperators::new(&text).expect("the committed rules");
        for seat in [0_u8, 1, 2] {
            assert!(factory.built_in(seat).is_some(), "seat {seat}");
            assert!(factory.advisor(seat).is_some(), "seat {seat}");
        }
        assert!(
            EasyOperators::new("{}").is_err(),
            "a text Easy cannot read is refused once"
        );
    }

    fn refused(method: &str, code: &str, message: &str) -> Refused {
        Refused {
            method: method.to_owned(),
            code: code.to_owned(),
            message: message.to_owned(),
        }
    }

    fn played(refused: Option<Refused>, estimates_refused: Vec<Refused>) -> Played {
        Played {
            round: 2,
            submitted: Submitted::Own,
            playbook_jsonc: None,
            repairs: 0,
            ready: true,
            calls: 40,
            why: String::new(),
            refused,
            estimates_refused,
            fundable: 0,
            failed_stones: FailedStones::None,
            taps_unread: None,
            sentry: SentryRound::NotWanted,
            kin_unread: None,
            rote_missing: None,
            network: pharmakos_operator::NetworkRound::NotWanted,
            joins: pharmakos_operator::JoinRound::NotWanted,
            surety: pharmakos_operator::SuretyRound::NotWanted,
            guns: pharmakos_operator::GunsRound::NotWanted,
            unarmed: Vec::new(),
            house: pharmakos_operator::HouseRound::NotWanted,
            scan: pharmakos_operator::ScanRound::NotWanted,
            doubt: pharmakos_operator::DoubtRound::NotWanted,
            strip: pharmakos_operator::StripRound::NotWanted,
            own_fire_untold: false,
        }
    }

    /// The House's and the scans' refusals are said, each by its code, and
    /// an own-fire card read false for want of the record (M5's `study3`).
    #[test]
    fn a_refused_house_or_scan_and_an_untold_own_fire_are_said() {
        let refused = Refused {
            method: String::from("compose_build_target"),
            code: String::from("NOT_FOUND"),
            message: String::from("no such beacon"),
        };
        let mut round = played(None, Vec::new());
        round.house = pharmakos_operator::HouseRound::Refused(refused.clone());
        round.scan = pharmakos_operator::ScanRound::Refused(Refused {
            method: String::from("patch_plan"),
            ..refused
        });
        round.own_fire_untold = true;
        let said = refusals_said(1, &round).expect("said");
        assert!(
            said.contains("compose_build_target with NOT_FOUND"),
            "{said}"
        );
        assert!(said.contains("for the Proving House"), "{said}");
        assert!(said.contains("patch_plan with NOT_FOUND"), "{said}");
        assert!(said.contains("for the scans"), "{said}");
        assert!(said.contains("the card that reads it read false"), "{said}");
    }

    /// The guns not armed are said: a refused call by its code, a rote the
    /// library does not list by its name, an unread Build list by its code,
    /// each gun left out whatever became of the step (M3's `gun3`).
    #[test]
    fn the_guns_not_armed_are_said() {
        let mut round = played(None, Vec::new());
        round.guns = pharmakos_operator::GunsRound::NoneArmed;
        round.unarmed = vec![
            pharmakos_operator::Unarmed::Missing(String::from("core.kin")),
            pharmakos_operator::Unarmed::ListUnread(refused(
                "get_beacon",
                "RATE_LIMITED",
                "too many calls",
            )),
        ];
        let said = refusals_said(0, &round).expect("said");
        assert!(
            said.contains(
                "The doctrine arms a gun with the rote core.kin, which the library does not \
                 list, so that gun was not armed this round. The gateway refused get_beacon \
                 with RATE_LIMITED (too many calls) for the core's Build list, so the guns it \
                 raises were not armed this round."
            ),
            "{said}"
        );
        round.unarmed.clear();
        round.guns = pharmakos_operator::GunsRound::Refused(refused(
            "get_beacon",
            "RATE_LIMITED",
            "too many calls",
        ));
        let said = refusals_said(0, &round).expect("said");
        assert!(
            said.contains(
                "The gateway refused get_beacon with RATE_LIMITED (too many calls) for the guns \
                 at the core, so none was armed this round."
            ),
            "{said}"
        );
        round.guns = pharmakos_operator::GunsRound::Withdrawn;
        assert_eq!(refusals_said(0, &round), None);
    }

    /// M3's `site`: each kind stood down over the seat's own traffic is
    /// said with why, as is a kind with no stand-down rote and every way
    /// the Ledger's last word leaves the first seal standing; a round that
    /// stands nothing down and keeps its seal says nothing of its guns.
    #[test]
    fn the_guns_stood_down_and_the_ledgers_last_word_are_said() {
        use pharmakos_operator::{GunsRound, LastWord, OverTraffic, StoodDown, Warning};
        use pharmakos_proto::doctrine::Gun;
        let written = |stood_down: Vec<StoodDown>, last_word: LastWord| GunsRound::Written {
            rotes: vec![String::from("core.stand_down")],
            vouched: false,
            stood_down,
            last_word,
        };
        let said = |guns: GunsRound, unarmed: Vec<pharmakos_operator::Unarmed>| {
            let mut round = played(None, Vec::new());
            round.guns = guns;
            round.unarmed = unarmed;
            refusals_said(0, &round)
        };
        assert_eq!(said(written(Vec::new(), LastWord::Clear), Vec::new()), None);
        let warned = |named| {
            OverTraffic::Warned(Warning {
                code: "W0713",
                named,
            })
        };
        let kinds = vec![
            StoodDown {
                gun: Gun::Core,
                why: OverTraffic::Walked,
            },
            StoodDown {
                gun: Gun::Autocannon,
                why: OverTraffic::Untold,
            },
            StoodDown {
                gun: Gun::Mortar,
                why: warned(true),
            },
            StoodDown {
                gun: Gun::Autocannon,
                why: warned(false),
            },
        ];
        let line = said(
            written(
                kinds,
                LastWord::Resealed {
                    no_stand_down: vec![Gun::Mortar],
                },
            ),
            vec![pharmakos_operator::Unarmed::NoStandDown(Gun::Autocannon)],
        )
        .expect("said");
        for expected in [
            strings::operator_gun_stood_down_walked("core gun"),
            strings::operator_gun_stood_down_untold("autocannon"),
            strings::operator_gun_stood_down_warned("mortar", "W0713"),
            strings::operator_gun_stood_down_counted("autocannon", "W0713"),
            strings::operator_gun_warned_no_stand_down("mortar"),
            strings::operator_gun_no_stand_down("autocannon"),
        ] {
            assert!(line.contains(&expected), "{expected:?} in {line}");
        }
        assert!(
            line.contains(
                "A way the seat walks runs inside the danger area of a core gun at its core, \
                 which may fire on the seat's own units, so every core gun there stands down \
                 this round."
            ),
            "{line}"
        );
        for (last_word, expected) in [
            (
                LastWord::Withdrawn,
                strings::operator_gun_last_word(strings::GUN_LAST_WORD_WITHDRAWN),
            ),
            (
                LastWord::NotSealed,
                strings::operator_gun_last_word(strings::GUN_LAST_WORD_NOT_SEALED),
            ),
            (
                LastWord::Refused(Box::new(refused("submit_plan", "RATE_LIMITED", "too many"))),
                strings::operator_gun_reseal_refused("submit_plan", "RATE_LIMITED", "too many"),
            ),
            (
                LastWord::Unread(Box::new(refused("submit_plan", "MALFORMED", "no report"))),
                strings::operator_gun_report_unread("no report"),
            ),
            (
                LastWord::NoStandDown(vec![Gun::Core]),
                strings::operator_gun_warned_no_stand_down("core gun"),
            ),
        ] {
            let line = said(written(Vec::new(), last_word), Vec::new()).expect("said");
            assert!(line.contains(&expected), "{expected:?} in {line}");
        }
    }

    /// A Sentry rote the doctrine names and the library does not list is
    /// said by its name (S4's plan, section 8.4).
    #[test]
    fn a_rote_the_library_does_not_list_is_said() {
        let mut round = played(None, Vec::new());
        round.rote_missing = Some(String::from("sentry.mark"));
        let said = refusals_said(0, &round).expect("said");
        assert!(
            said.contains(
                "The doctrine's Sentry names the rote sentry.mark, which the library does \
                 not list, so the Sentry's step neither installed it nor vouched for the core."
            ),
            "{said}"
        );
    }

    /// A refused read of the kin-mark rote is said with its code
    /// (decisions-log item 261).
    #[test]
    fn a_refused_kin_mark_read_is_said() {
        let mut round = played(None, Vec::new());
        assert_eq!(refusals_said(0, &round), None);
        round.kin_unread = Some(refused("get_vocabulary", "RATE_LIMITED", "too many calls"));
        let said = refusals_said(0, &round).expect("said");
        assert!(
            said.contains("get_vocabulary with RATE_LIMITED (too many calls)")
                && said.contains("kin-mark rote"),
            "{said}"
        );
    }

    /// A refused Sentry target is said with its code; every other end of
    /// the Sentry says nothing, as nothing was refused.
    #[test]
    fn a_refused_sentry_is_said_and_nothing_else_of_it() {
        let mut round = played(None, Vec::new());
        round.sentry = SentryRound::Refused(refused(
            "compose_build_target",
            "INVALID_ARGUMENT",
            "a wall stands here",
        ));
        let said = refusals_said(0, &round).expect("said");
        assert!(
            said.contains("compose_build_target with INVALID_ARGUMENT (a wall stands here)"),
            "{said}"
        );
        round.sentry = SentryRound::Unchecked {
            refused: refused("verify_plan", "RATE_LIMITED", "too many calls"),
        };
        let said = refusals_said(0, &round).expect("said");
        assert!(said.contains("verify_plan with RATE_LIMITED"), "{said}");
        assert!(said.contains("taken out"), "{said}");
        round.sentry = SentryRound::Kept {
            code: Some(String::from("W0710")),
            refused: refused("patch_plan", "INTERNAL", "no"),
        };
        let said = refusals_said(0, &round).expect("said");
        assert!(
            said.contains("W0710") && said.contains("patch_plan with INTERNAL"),
            "{said}"
        );
        for quiet in [
            SentryRound::NotWanted,
            SentryRound::Withdrawn,
            SentryRound::NoClearFacing,
            SentryRound::Stands { facing: 3 },
            SentryRound::Faced { from: 0, facing: 2 },
            SentryRound::Recycled { facing: 1 },
            SentryRound::Stranded { facing: 3 },
            SentryRound::Unfunded,
            SentryRound::NotSealed,
            SentryRound::Raised { facing: 1 },
            SentryRound::Turned { facing: 2 },
            SentryRound::Dropped {
                code: String::from("W0710"),
            },
        ] {
            round.sentry = quiet;
            assert_eq!(refusals_said(0, &round), None);
        }
    }

    #[test]
    fn a_tap_probe_that_could_not_say_is_said() {
        let mut round = played(None, Vec::new());
        round.taps_unread = Some(TapsUnread::Spent {
            answered: 20,
            pairs: 30,
        });
        let said = refusals_said(0, &round).expect("said");
        assert!(said.contains("20 of its 30 pairs"), "{said}");
        round.taps_unread = Some(TapsUnread::LeftOutWithNoneListed { part: 2 });
        let said = refusals_said(0, &round).expect("said");
        assert!(said.contains("part 2"), "{said}");
        round.taps_unread = Some(TapsUnread::Refused(refused(
            "verify_plan",
            "INVALID_ARGUMENT",
            "no",
        )));
        let said = refusals_said(0, &round).expect("said");
        assert!(said.contains("verify_plan with INVALID_ARGUMENT"), "{said}");
    }

    #[test]
    fn a_round_with_nothing_refused_says_nothing() {
        assert_eq!(refusals_said(1, &played(None, Vec::new())), None);
    }

    #[test]
    fn every_estimate_refused_is_said_with_its_code() {
        let said = refusals_said(
            1,
            &played(
                None,
                vec![
                    refused("estimate_route", "RATE_LIMITED", "too many calls"),
                    refused("estimate_route", "INTERNAL", "the router broke a chain"),
                ],
            ),
        )
        .expect("a line");
        assert!(said.starts_with("Easy, seat 1, round 2:"), "{said}");
        assert!(said.contains("2 route estimates"), "{said}");
        assert!(said.contains("RATE_LIMITED (too many calls)"), "{said}");
        assert!(
            said.contains("INTERNAL (the router broke a chain)"),
            "{said}"
        );
    }

    /// Failed stones not all known are said, each with its cause (fix pass
    /// 4, items 1 and 2).
    #[test]
    fn failed_stones_not_all_known_are_said() {
        let mut resumed = played(None, Vec::new());
        resumed.failed_stones = FailedStones::Unread {
            known: Vec::new(),
            why: StonesUnread::Push(PushUnread::Resumed),
        };
        let said = refusals_said(0, &resumed).expect("a line");
        assert!(said.contains("not in this Lull's feed"), "{said}");
        let mut none_carried = played(None, Vec::new());
        none_carried.failed_stones = FailedStones::Unread {
            known: Vec::new(),
            why: StonesUnread::NoCarriedSeal,
        };
        let said = refusals_said(0, &none_carried).expect("a line");
        assert!(said.contains("carried no seal"), "{said}");
        let mut known = played(None, Vec::new());
        known.failed_stones = FailedStones::Known(vec![String::from("seam_1_2")]);
        assert_eq!(refusals_said(0, &known), None);
    }

    #[test]
    fn a_round_not_read_says_which_call_was_refused() {
        let said = refusals_said(
            0,
            &played(
                Some(refused("get_view", "RATE_LIMITED", "slow down")),
                Vec::new(),
            ),
        )
        .expect("a line");
        assert!(said.contains("get_view"), "{said}");
        assert!(said.contains("RATE_LIMITED (slow down)"), "{said}");
    }

    /// A writer the test reads back.
    #[derive(Clone, Default)]
    struct Heard(Arc<Mutex<Vec<u8>>>);

    impl Write for Heard {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().expect("the buffer").extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// The seat writes its line through its door: a gateway refusing every
    /// call refuses the round's first read, and the seat says so.
    #[test]
    fn the_built_in_seat_says_its_refusals_through_its_door() {
        let heard = Heard::default();
        let mut seat = EasySeat {
            easy: Easy::new(
                &std::fs::read_to_string(
                    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rules/rules.v1.json"),
                )
                .expect("the rules text"),
            )
            .expect("the operator reads it"),
            said: Box::new(heard.clone()),
            unsaid: std::sync::Arc::default(),
        };
        let mut refusing = |_: &Request| {
            pharmakos_proto::json::read(
                r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"no","data":{"code":"RATE_LIMITED"}}}"#,
            )
            .expect("a refusal")
        };
        seat.plan(1, &mut refusing);
        let text = String::from_utf8(heard.0.lock().expect("the buffer").clone()).expect("UTF-8");
        assert!(text.starts_with("Easy, seat 1, round 0:"), "{text}");
        assert!(text.contains("RATE_LIMITED (no)"), "{text}");
        assert!(text.ends_with('\n'), "{text}");
    }

    /// A writer that refuses every write, as a full or closed pipe does.
    struct Refusing(std::io::ErrorKind);

    impl Write for Refusing {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::from(self.0))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A line standard error would not take is counted by its reason, and the
    /// next line that is written says how many went unwritten (fix pass 3,
    /// item 7).
    #[test]
    fn a_line_not_written_is_counted_and_said_by_the_next() {
        let unsaid = std::sync::Arc::new(Unsaid::default());
        let rules = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rules/rules.v1.json"),
        )
        .expect("the rules text");
        let mut seat = EasySeat {
            easy: Easy::new(&rules).expect("the operator reads it"),
            said: Box::new(Refusing(std::io::ErrorKind::BrokenPipe)),
            unsaid: std::sync::Arc::clone(&unsaid),
        };
        seat.say("first");
        seat.say("second");
        assert_eq!(unsaid.of(UnsaidReason::BrokenPipe), Tally::Exactly(2));
        seat.said = Box::new(Refusing(std::io::ErrorKind::WriteZero));
        seat.say("third");
        assert_eq!(unsaid.of(UnsaidReason::BrokenPipe), Tally::Exactly(2));
        assert_eq!(unsaid.of(UnsaidReason::Other), Tally::Exactly(1));
        let heard = Heard::default();
        seat.said = Box::new(heard.clone());
        seat.say("fourth");
        let text = String::from_utf8(heard.0.lock().expect("the buffer").clone()).expect("UTF-8");
        assert!(text.starts_with("fourth "), "{text}");
        assert!(text.contains("broken_pipe 2"), "{text}");
        assert!(text.contains("other 1"), "{text}");
        assert_eq!(unsaid.of(UnsaidReason::BrokenPipe), Tally::Exactly(0));
        assert_eq!(unsaid.of(UnsaidReason::Other), Tally::Exactly(0));
    }

    /// The counts still unsaid when the host ends are said once, by the
    /// host's last line, and nothing is said when there are none (fix pass
    /// 4, item 4); a failure the host ends on carries them in its message.
    #[test]
    fn the_counts_unsaid_at_the_end_are_said_once() {
        let unsaid = Unsaid::default();
        let heard = Heard::default();
        say_unsaid_at_close(&mut heard.clone(), &unsaid);
        assert!(heard.0.lock().expect("the buffer").is_empty());
        unsaid.count(UnsaidReason::BrokenPipe);
        unsaid.count(UnsaidReason::Other);
        unsaid.count(UnsaidReason::Other);
        say_unsaid_at_close(&mut heard.clone(), &unsaid);
        let text = String::from_utf8(heard.0.lock().expect("the buffer").clone()).expect("UTF-8");
        assert!(text.contains("broken_pipe 1, other 2"), "{text}");
        assert!(text.ends_with('\n'), "{text}");
        assert_eq!(unsaid.of(UnsaidReason::Other), Tally::Exactly(0));
        // A failure the host ends on says them in its own message.
        unsaid.count(UnsaidReason::Other);
        let message = with_unsaid(String::from("The host failed."), &unsaid);
        assert!(message.starts_with("The host failed. "), "{message}");
        assert!(message.contains("other 1"), "{message}");
        assert_eq!(
            with_unsaid(String::from("The host failed."), &unsaid),
            "The host failed."
        );
        // The last line refused too: counted, for nobody, and not dropped
        // from the tally.
        unsaid.count(UnsaidReason::BrokenPipe);
        say_unsaid_at_close(&mut Refusing(std::io::ErrorKind::BrokenPipe), &unsaid);
        assert_eq!(unsaid.of(UnsaidReason::BrokenPipe), Tally::Exactly(2));
    }

    /// A count past `u64::MAX` is said as more than it, never wrapped back to
    /// zero (fix pass 4, item 4).
    #[test]
    fn a_count_past_the_largest_is_said_as_more_than_it() {
        let unsaid = Unsaid::default();
        unsaid
            .broken_pipe
            .store(u64::MAX, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(
            unsaid.of(UnsaidReason::BrokenPipe),
            Tally::Exactly(u64::MAX)
        );
        unsaid.count(UnsaidReason::BrokenPipe);
        assert_eq!(
            unsaid.of(UnsaidReason::BrokenPipe),
            Tally::MoreThan(u64::MAX)
        );
        let message = with_unsaid(String::from("Done."), &unsaid);
        assert!(
            message.contains("broken_pipe more than 18446744073709551615"),
            "{message}"
        );
        assert_eq!(unsaid.of(UnsaidReason::BrokenPipe), Tally::Exactly(0));
    }
}
