// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a Lull holds of the Push before it that lives only in the running
//! gateway, as a save carries it, and how a resume puts it back (lane
//! `opsave`; the owner's ruling, decisions-log item 177 (5)).
//!
//! A Lull's seat reads the Push it has just watched in two places the sim's
//! snapshot does not hold, because both are the gateway's derived state:
//!
//! * **the segment feed** ([`crate::feed::SegmentFeed`]), which the gateway
//!   opens when a Push begins and keeps through its recap and the next Lull:
//!   every line of the Push (its step outcomes and failures, its deaths, its
//!   `segment_ended`, kill credit as it was told), the Ledger's memos and the
//!   safe-playbook lines, the recap's and the Lull's own lines, each with its
//!   audience and the seats that witnessed it as it was published, and the
//!   60-second digests and cursors `get_segment_feed`, `wait_for` and
//!   `list_beacons` compute from them;
//! * **the recap's record** ([`super::RecapFacts`]): the segment's length,
//!   the Ledger's credits, each seat's held value, dark beacons, failures,
//!   tally and Sentries' fire as the segment ended, which `get_recap` reads in the recap, the Lull
//!   and the Push that follow; or the record's loss, when the sim's bus dropped
//!   the segment's end.
//!
//! A save written without them resumed into a Lull whose feed showed no Push
//! and whose recap told none, so a seat read the last Push as unread (the
//! operator's `PushUnread::Resumed`). [`LastPush`] is both, captured where a
//! save is made ([`Surface::last_push`]) and put back by the one restore
//! ([`Surface::restore_last_push`], from `Surface::resume`), so every read of
//! a resumed Lull answers byte for byte what the live Lull did.
//!
//! # Which boundary carries what
//!
//! A `lull` save carries the feed and the record: the Lull resumes with both.
//! A `sealed` save is made as a Push begins, once its feed is that Push's
//! own, and resumes **into** that Push, which replays it line for line; it
//! carries the record alone, because `get_recap` in that Push still tells the
//! round before it.
//!
//! # Secrecy
//!
//! One bus, as the live gateway keeps it: each line with its audience and its
//! witnesses, so the fog filter decides what each seat is shown of the
//! resumed feed exactly as it decided of the live one, and a seat's private
//! line reaches no other seat through the save's read-back. The file is the
//! private match cache's, which holds every seat's playbooks already
//! (AGENTS.md section 7).
//!
//! # Bounds
//!
//! The save is read from disk, so every length and count in it is held to a
//! bound the live feed already has, and a save past one is refused as damaged
//! ([`crate::error::Code::InvalidArgument`]), never cut:
//!
//! * a line's text is at most [`crate::feed::MAX_LINE_CHARS`] and its kind is
//!   a [`Kind`] (at most [`crate::feed::MAX_KIND_CHARS`], the scenario
//!   grammar), and the kind is the sim's ([`EventKind::from_name`]) or one of
//!   the gateway's two lines, each with the shape the gateway gives it;
//! * a line's time is a whole tick of game time, not before the segment's
//!   start, never earlier than the line before it, and not after the tick
//!   the saved world stands at;
//! * the lines are at most [`EVENT_BUS_CAPACITY`] for every drain the
//!   segment made (one a tick it played, and [`DRAINS_BEYOND_TICKS`] more),
//!   plus a safe-playbook line a seat and a memo a [`Memo`];
//! * every seat a line, a witness set or the record names is one of the
//!   match's, a witness set never names its line's owner, and each list the
//!   record keeps a seat is ordered, unique and no longer than the match's
//!   seats (the dark beacons no more than the world's beacon rows);
//! * the Sentries' fire (format version 5; a version-4 save holds none, and
//!   its record is read with the count absent, `None`, which a later save
//!   writes as `null`) is a row a seat, place and card, in ascending order
//!   and each once, a card a rote can hold
//!   ([`pharmakos_sim::rote::MAX_ROTE_CARDS`]), a row that counts something,
//!   and no more openings in all than the segment's lines;
//! * the blasts that hit a seat's own (format version 10; older saves hold
//!   none, read as `None`) are a row a seat and an armament this build
//!   names, ascending and each once, with at least one hit a shell and no
//!   more shells in all than the segment's lines;
//! * a seat's dark beacons are listed, at least one, and from format
//!   version 14 carry the seat's headroom (`headroom_kw`; older saves hold
//!   none, read as `None`);
//! * the dropped wards (format version 12; older saves hold none, read as
//!   `None`) are rows of a seat, a time within the segment, a ward that is not
//!   its own guarantor, and whether the guarantor fell, in the record's order
//!   (time, seat, guarantor, ward), each ward once a tick, and no more rows
//!   than the segment's lines;
//! * the seats' tampering (format version 15; older saves hold none, read as
//!   `None`) is a list of rows in the order they were told, each of a seat of
//!   this match, within the segment's ticks, with a value the sim's own reader
//!   reads, and no more of them than the segment's lines; and the Stakes in
//!   doubt as it ended, each once, ascending by seat and Stake, no more than
//!   the world's beacon rows;
//! * a line's seen time (format version 16; older saves hold none, read as
//!   `None`) is on a line that can be told late ([`crate::held::told_late`]), a whole
//!   tick of game time, before the line's own time, which is the telling and is never past
//!   the world's tick, and not before the match began (`check_seen`);
//! * the Stake a line was told at (`told_at`, format version 17; older saves hold
//!   none, read as `None`) is on a private line that can be told late;
//! * the lines held for a machine out of touch (`held`, format version 17; older
//!   saves hold none, read as an empty queue): its own module says their
//!   bounds ([`held`]);
//! * the reports told late (format version 16; older saves hold none, read as
//!   `None`) are rows in the order they were told, each of a seat of this
//!   match, told within the segment, their seen times held as a line's, and no
//!   more of them than the segment's lines;
//! * the feed's anchor is the tick its Push began, which the world fixes:
//!   its round's whole length before the world's tick (`check_anchor`);
//! * a count of dropped events is any `u64`: the live gateway counts a
//!   segment's drops in a `u64` with a checked add, so every value the codec
//!   reads is one it could have held, and none is refused past it.

mod held;

pub(crate) use held::HELD_LINE_BYTES;

use self::held::SavedHeld;
use super::{
    BlastOwn, DarkAtEnd, LateReport, RecapFacts, Reported, SAFE_PLAYBOOK_FILED_KIND, SentryFire,
    StudyNote, Surface, TamperNote, TamperTold, Tampering, WardDrop,
};
use crate::error::Error;
use crate::feed::{Event, Kind, Witnesses};
use crate::fog::Audience;
use crate::probation::{LEDGER_MEMO_KIND, Memo};
use crate::save::Boundary;
use pharmakos_proto::gp::v1::Voxel;
use pharmakos_proto::json::Json;
use pharmakos_proto::json::grammar::Said;
use pharmakos_proto::said;
use pharmakos_sim::EVENT_BUS_CAPACITY;
use pharmakos_sim::events::EventKind;
use pharmakos_sim::math::quantity::{Kw, MS_PER_TICK, Money, Ms, Tick};
use pharmakos_sim::tables::{SeatId, Tally};

/// How many drains of the sim's bus a segment's feed takes beyond one a tick
/// it played: the Push's opening drain at its first tick's anchor, and the
/// recap's end and the next Lull's opening at its last ([`Surface`]'s
/// `seal_and_open_push`, `end_recap` and `open_lull`), each at most
/// [`EVENT_BUS_CAPACITY`] lines. Round 1's opening feed takes two at tick 0
/// (the attach and the opening Lull), within the same three.
pub const DRAINS_BEYOND_TICKS: u64 = 3;

/// The most feed lines one event of the sim's becomes: a line held may be told
/// in two parts ([`crate::held::Part::Both`]), and a loss its seat did not see is
/// told it beside the world's own line.
pub const LINES_AN_EVENT: u64 = 2;

/// What a Lull holds of the Push before it that a save carries: the feed and
/// the recap's record (the module doc).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LastPush {
    /// The feed, in a `lull` save; none in a `sealed` one, whose Push
    /// replays its own.
    feed: Option<SavedFeed>,
    /// The recap's record, in either.
    recap: SavedRecap,
    /// The lines no seat has been told yet, in either.
    held: SavedHeld,
}

/// A segment's feed as a save carries it.
#[derive(Clone, PartialEq, Eq, Debug)]
struct SavedFeed {
    /// The round it was opened for.
    round: u32,
    /// The segment of that round.
    segment: u32,
    /// The sim tick it was opened at, which every line's time counts from.
    anchor: Tick,
    /// Every line, in order, with the seats that witnessed it.
    lines: Vec<(Event, Witnesses)>,
    /// What the sim's bus has dropped since the segment's end, which the next
    /// segment's record takes (`segment_dropped`).
    dropped_since: u64,
}

/// The recap's record as a save carries it.
#[derive(Clone, PartialEq, Eq, Debug)]
enum SavedRecap {
    /// No segment has ended yet.
    None,
    /// The last segment's end, as the sim reported it: boxed, as the record
    /// is far larger than the other two.
    Facts(Box<RecapFacts>),
    /// The last segment's end was dropped by the bus, with this many events.
    Lost(u64),
}

impl LastPush {
    /// The save's `last_push` member, in the shape this build's format
    /// version writes ([`crate::save::SAVE_FORMAT_VERSION`]).
    #[must_use]
    pub fn render(&self) -> Json {
        self.render_as(crate::save::SAVE_FORMAT_VERSION)
    }

    /// The save's `last_push` member under a stamp of `format_version`, so
    /// that a save read back is written back as it was read. Every save this
    /// build makes is stamped with its own version; an older stamp is one a
    /// parsed save carries. A version-4 record holds no count of Sentry fire
    /// and is written without the member, as it was read. Nothing is ever
    /// left out that the record holds: a count under a version-4 stamp, which
    /// no parsed save has, is written, and that text is then refused as one
    /// version 4 never wrote, rather than read back without it.
    #[must_use]
    pub fn render_as(&self, format_version: u32) -> Json {
        let feed = nullable(self.feed.as_ref(), |feed| render_feed(feed, format_version));
        let recap = match &self.recap {
            SavedRecap::None => object(vec![("none", Json::Bool(true))]),
            SavedRecap::Lost(dropped) => object(vec![("lost", unsigned(*dropped))]),
            SavedRecap::Facts(facts) => {
                object(vec![("facts", render_facts(facts, format_version))])
            }
        };
        let mut members = vec![("feed", feed), ("recap", recap)];
        // As a line's place: never left out where the record holds any.
        if keeps_held(format_version) || !self.held.is_empty() {
            members.push(("held", self.held.render()));
        }
        object(members)
    }

    /// Read a save's `last_push` member: its shape and the bounds that need
    /// no match to check. [`Surface::restore_last_push`] checks the rest
    /// against the match it is put into.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::InvalidArgument`] for a member this build did not
    /// write: a field missing or of the wrong shape, a line past a bound, a
    /// seat past the eight a witness set holds.
    pub fn parse(value: &Json) -> Result<LastPush, Error> {
        LastPush::parse_as(value, crate::save::SAVE_FORMAT_VERSION)
    }

    /// [`LastPush::parse`] for a save stamped `format_version`: a version-4
    /// save's record holds no count of Sentry fire, which is read as not
    /// counted, and one that carries the member is not one that version
    /// wrote; from version 5 the member is required.
    ///
    /// # Errors
    ///
    /// As [`LastPush::parse`].
    pub fn parse_as(value: &Json, format_version: u32) -> Result<LastPush, Error> {
        let feed = match member(value, "feed")? {
            Json::Null => None,
            feed => Some(parse_feed(feed, format_version)?),
        };
        let recap_json = member(value, "recap")?;
        let recap = match recap_json {
            Json::Object(entries) => match entries.as_slice() {
                [(key, Json::Bool(true))] if key == "none" => SavedRecap::None,
                [(key, dropped)] if key == "lost" => SavedRecap::Lost(u64_of(dropped, "lost")?),
                [(key, facts)] if key == "facts" => {
                    SavedRecap::Facts(Box::new(parse_facts(facts, format_version)?))
                }
                _ => {
                    return Err(damaged("its recap is neither `none`, `lost` nor `facts`"));
                }
            },
            _ => return Err(damaged("its recap is not an object")),
        };
        let held = if keeps_held(format_version) {
            only_keys(value, &["feed", "recap", "held"])?;
            SavedHeld::parse(member(value, "held")?)?
        } else {
            only_keys(value, &["feed", "recap"])?;
            SavedHeld::default()
        };
        Ok(LastPush { feed, recap, held })
    }
}

impl Surface {
    /// What a save made at `boundary` carries of the last Push (the module
    /// doc): the feed at a `lull` boundary, and the recap's record at both.
    ///
    /// **Host-side**, like [`Surface::lull_save`]: what a save is built from.
    /// It reads the whole bus, every seat's lines, so no handler names it
    /// (`tests/confinement.rs`'s `no_handler_reads_the_save_or_the_replay`).
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] when the surface holds a recap's
    /// record and its loss at once, which [`Surface`]'s own bookkeeping never
    /// does.
    pub fn last_push(&self, boundary: Boundary) -> Result<LastPush, Error> {
        let feed = match boundary {
            Boundary::Sealed | Boundary::Ended => None,
            Boundary::Lull => Some(SavedFeed {
                round: self.feed.round(),
                segment: self.feed.segment(),
                anchor: self.feed_anchor,
                lines: self
                    .feed
                    .lines()
                    // A caption is for watching the Push live and is not saved
                    // (the watch pass's W4): the capture holds none, so a save
                    // carries exactly what a resume restores.
                    .map(|(event, witnesses)| {
                        let mut line = event.clone();
                        line.caption = None;
                        // A save's line names an owner only where owning the
                        // thing tells its seat the line, which its readers
                        // read it by: one about a thing out of touch is saved
                        // as nobody's, with its witnesses, and is told after a
                        // resume to exactly who it was told to before.
                        line.audience = line.told_to();
                        line.out_of_touch = false;
                        (line, witnesses)
                    })
                    .collect(),
                dropped_since: self.segment_dropped,
            }),
        };
        let recap = match (&self.recap, self.recap_lost) {
            (None, None) => SavedRecap::None,
            (Some(facts), None) => SavedRecap::Facts(Box::new(facts.clone())),
            (None, Some(dropped)) => SavedRecap::Lost(dropped),
            (Some(_), Some(_)) => {
                return Err(Error::internal(
                    "the surface holds the last segment's record and its loss at once",
                ));
            }
        };
        let held = SavedHeld::of(&self.held)?;
        Ok(LastPush { feed, recap, held })
    }

    /// Put a save's [`LastPush`] back into a surface resumed at `boundary`:
    /// the feed, its anchor and its cursors' snapshot exactly as the saved
    /// Lull held them, and the recap's record. **Host-side**: the one
    /// restore's, `Surface::resume`'s, and no handler's
    /// (`tests/confinement.rs`'s `no_handler_reads_the_save_or_the_replay`),
    /// called
    /// once the seats' stores are restored (a memo line is checked against
    /// the memos its seat holds) and before a `sealed` save's Push opens.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::InvalidArgument`] for a member that does not fit
    /// this match (the module doc's bounds): a feed in a `sealed` save or none
    /// in a `lull` one, a round, a tick or a seat the match has not got, a
    /// line out of time or past the count, a line whose kind, audience,
    /// witnesses or memo the gateway never writes, a record whose lists are
    /// not the match's seats. As [`Surface::host`] otherwise.
    pub fn restore_last_push(&mut self, boundary: Boundary, saved: &LastPush) -> Result<(), Error> {
        let host = self.host()?;
        let round = host.runner().round();
        let now = host.runner().tick();
        let world_seats: Vec<SeatId> = host
            .world()
            .seats()
            .seats()
            .iter()
            .copied()
            .map(SeatId::new)
            .collect();
        let beacon_rows = host.world().beacons().ids().len();
        let ours: Vec<SeatId> = self.seats.iter().map(|slot| slot.seat).collect();
        let feed = match (boundary, saved.feed.as_ref()) {
            (Boundary::Lull, Some(feed)) => Some(feed),
            (Boundary::Sealed | Boundary::Ended, None) => None,
            (Boundary::Lull, None) => {
                return Err(damaged(
                    "a save made in a Lull carries that Lull's feed, and this one does not",
                ));
            }
            (Boundary::Sealed | Boundary::Ended, Some(_)) => {
                return Err(damaged(
                    "a save made as a Push began carries no feed, since its Push replays its \
                     own, and this one does",
                ));
            }
        };
        // Every count of dropped events is a `u64` the codec read, which is every
        // count the live gateway could have held ([`Surface::count_drops`]
        // adds a segment's drops with `checked_add`, a typed `INTERNAL` at its
        // cause): no further bound applies, and none is written.
        match &saved.recap {
            SavedRecap::None | SavedRecap::Lost(_) => {}
            SavedRecap::Facts(facts) => {
                check_facts(
                    facts,
                    round,
                    feed,
                    now,
                    host_ticks_of(self, facts.round)?,
                    &world_seats,
                    beacon_rows,
                )?;
            }
        }
        // The record first, then the feed's anchor against it.
        let elapsed = match feed {
            Some(feed) => Some(check_anchor(
                feed,
                &saved.recap,
                round,
                now,
                host_ticks_of(self, feed.round)?,
            )?),
            None => None,
        };
        if let (Some(feed), Some(elapsed)) = (feed, elapsed) {
            self.check_lines(feed, elapsed, &ours)?;
            let mut rebuilt =
                crate::feed::SegmentFeed::new(self.match_seed, feed.round, feed.segment);
            for (event, witnesses) in &feed.lines {
                rebuilt
                    .publish(event.clone(), *witnesses)
                    .map_err(|refused| damaged(said!("a line of its feed: {}", refused.said())))?;
            }
            self.feed = rebuilt;
            self.feed_anchor = feed.anchor;
            self.segment_dropped = feed.dropped_since;
        }
        let (recap, lost) = match &saved.recap {
            SavedRecap::None => (None, None),
            SavedRecap::Facts(facts) => (Some(RecapFacts::clone(facts)), None),
            SavedRecap::Lost(dropped) => (None, Some(*dropped)),
        };
        saved.held.check(self.host()?.world())?;
        self.held = saved.held.restored(now);
        self.recap_heard = match feed {
            Some(feed) => Some(super::heard::RoundHeard {
                placed: super::heard::first_of_feed(&self.feed),
                held: super::heard::held_of_the_round(self.host()?.world(), feed.anchor)?,
            }),
            None => None,
        };
        self.recap = recap;
        self.recap_lost = lost;
        Ok(())
    }

    /// The feed's lines against this match (the module doc's bounds).
    fn check_lines(&self, feed: &SavedFeed, elapsed: u32, ours: &[SeatId]) -> Result<(), Error> {
        // A safe-playbook line a seat, and a memo a `Memo`, beside the sim's and
        // the lines held from the Push before.
        let extra = held_room(ours.len())?
            .checked_add(ours.len())
            .and_then(|extra| extra.checked_add(Memo::ALL.len()))
            .ok_or_else(|| Error::internal("more seats and memos than a count holds"))?;
        let most = most_lines(elapsed, extra)?;
        let lines = u64::try_from(feed.lines.len())
            .map_err(|_| Error::internal("more lines than a count holds"))?;
        if lines > most {
            return Err(damaged(said!(
                "its feed holds {} lines, past the {} a segment of {} ticks can",
                lines,
                most,
                elapsed
            )));
        }
        let latest = Ms::from_ticks(elapsed);
        let in_match = |seat: SeatId| ours.contains(&seat);
        for (event, witnesses) in &feed.lines {
            if event.at_ms > latest || event.at_ms.raw().rem_euclid(MS_PER_TICK) != 0 {
                return Err(damaged(said!(
                    "a line of its feed is dated {} ms, which is not a tick of the {} ms its \
                     segment has run",
                    event.at_ms.raw(),
                    latest.raw()
                )));
            }
            if let Some(seen) = event.seen_ms {
                check_seen(event.at_ms, seen, feed.anchor)?;
            }
            let named = match event.audience {
                Audience::Public => None,
                Audience::Private(seat) => Some(seat),
                Audience::World { owner, .. } => owner,
            };
            if named.is_some_and(|seat| !in_match(seat))
                || witnesses.seats().into_iter().any(|seat| !in_match(seat))
            {
                return Err(damaged(
                    "a line of its feed names a seat this match has not got",
                ));
            }
            match event.audience {
                Audience::World { owner, .. } => {
                    if owner.is_some_and(|owner| witnesses.contains(owner)) {
                        return Err(damaged(
                            "a line of its feed is witnessed by the seat it belongs to",
                        ));
                    }
                }
                Audience::Public | Audience::Private(_) => {
                    if *witnesses != Witnesses::NONE {
                        return Err(damaged(
                            "a line of its feed that fog does not decide carries witnesses",
                        ));
                    }
                }
            }
            self.check_line_kind(event)?;
        }
        Ok(())
    }

    /// A line's kind, and the shape the gateway gives a line of that kind.
    fn check_line_kind(&self, event: &Event) -> Result<(), Error> {
        let kind = event.kind.name();
        if kind == LEDGER_MEMO_KIND {
            let Some(memo) = event.memo else {
                return Err(damaged("a memo line of its feed carries no memo"));
            };
            if event.place.is_some() {
                return Err(damaged("a memo line of its feed is told a place"));
            }
            if event.seen_ms.is_some() || event.brought_to.is_some() {
                return Err(damaged(
                    "a memo line of its feed is told a seen time or a Stake",
                ));
            }
            let to = match event.audience {
                Audience::Private(seat) => seat,
                Audience::Public | Audience::World { .. } => {
                    return Err(damaged("a memo line of its feed is not the seat's own"));
                }
            };
            let held = self
                .seats
                .iter()
                .find(|slot| slot.seat == to)
                .is_some_and(|slot| slot.memos.iter().any(|issued| issued.memo == memo));
            if Some(to) != self.human_seat || !held {
                return Err(damaged(said!(
                    "its feed tells seat {} the memo `{}`, which the seat was not issued",
                    to.raw(),
                    memo.name()
                )));
            }
            if event.text != memo.text(&self.rules)? {
                return Err(damaged(said!(
                    "its feed's memo `{}` is not in the Ledger's words",
                    memo.name()
                )));
            }
            return Ok(());
        }
        if event.memo.is_some() {
            return Err(damaged(said!(
                "a `{}` line of its feed carries a memo",
                pharmakos_proto::json::grammar::quoted(kind)
            )));
        }
        if kind == SAFE_PLAYBOOK_FILED_KIND {
            if event.place.is_some() {
                return Err(damaged("a safe-playbook line of its feed is told a place"));
            }
            if event.seen_ms.is_some() || event.brought_to.is_some() {
                return Err(damaged(
                    "a safe-playbook line of its feed is told a seen time or a Stake",
                ));
            }
            let words = [
                crate::strings::SAFE_PLAYBOOK_FILED,
                crate::strings::SAFE_PLAYBOOK_FILED_ON_READY,
                crate::strings::SAFE_PLAYBOOK_FILED_RAN_OUT,
            ];
            if !matches!(event.audience, Audience::Private(_))
                || !words.contains(&event.text.as_str())
            {
                return Err(damaged(
                    "a safe-playbook line of its feed is not the gateway's own words to one seat",
                ));
            }
            return Ok(());
        }
        let Some(told) = EventKind::from_name(kind) else {
            return Err(damaged(said!(
                "its feed holds a `{}` line, a kind neither the sim nor the gateway writes",
                pharmakos_proto::json::grammar::quoted(kind)
            )));
        };
        if (event.seen_ms.is_some() || event.brought_to.is_some())
            && !(crate::held::told_late(told) && matches!(event.audience, Audience::Private(_)))
        {
            return Err(damaged(said!(
                "its feed tells a `{}` line a seen time or a Stake it was told at, which only a \
                 line told late to its own seat has",
                pharmakos_proto::json::grammar::quoted(kind)
            )));
        }
        Ok(())
    }
}

/// A seen time against the telling it goes with, both on the clock of a
/// segment that began at tick `began` (the module doc's bounds). The telling is
/// held to the segment by its own check, so a seen time before it is never past
/// the tick the saved world stands at.
///
/// # Errors
///
/// [`crate::error::Code::InvalidArgument`] for a seen time that is not a whole
/// tick, not before its telling, or before the match began.
fn check_seen(told: Ms, seen: Ms, began: Tick) -> Result<(), Error> {
    let match_ms = i64::from(began.raw())
        .checked_mul(i64::from(MS_PER_TICK))
        .and_then(|began| began.checked_add(i64::from(seen.raw())));
    if seen >= told || seen.raw().rem_euclid(MS_PER_TICK) != 0 || match_ms.is_none_or(|at| at < 0) {
        return Err(damaged(said!(
            "a report told at {} ms was seen at {} ms, which is not a tick of the match before \
             its telling",
            told.raw(),
            seen.raw()
        )));
    }
    Ok(())
}

/// The feed's round, segment and anchor against the world the save restores,
/// and the ticks its segment has run. The feed was opened for this round (a
/// Lull whose feed shows no Push, as after a version-3 save's resume) or the
/// round before (the Push this Lull follows), always as the round's segment 0
/// (every segment the gateway opens is), at the tick its Push began.
///
/// That tick is the world's own, whatever the record says: a Push a Lull
/// follows ran its round's whole length (`full`, the match state's ladder),
/// because the only other end a Push has, the one-tick rule, decides the
/// match, and a decided match opens no Lull. So the anchor of the round
/// before's feed is exactly `full` ticks before the world's tick, with the
/// record's facts, its loss or none; with facts, they say the same ticks.
/// The anchor of this round's own feed is the world's tick.
///
/// # Errors
///
/// [`crate::error::Code::InvalidArgument`] for a round, segment or anchor
/// the match's world does not bear out.
fn check_anchor(
    feed: &SavedFeed,
    recap: &SavedRecap,
    round: u32,
    now: Tick,
    full: u32,
) -> Result<u32, Error> {
    let opened_here = feed.round == round;
    let opened_before = feed.round.checked_add(1) == Some(round);
    if feed.segment != 0 || !(opened_here || opened_before) || feed.anchor > now {
        return Err(damaged(said!(
            "its feed was opened as segment {} of round {} at tick {}, which the world, in round \
             {} at tick {}, does not bear out",
            feed.segment,
            feed.round,
            feed.anchor.raw(),
            round,
            now.raw()
        )));
    }
    let elapsed = now.since(feed.anchor);
    let ran = if opened_here { 0 } else { full };
    let said = match recap {
        SavedRecap::Facts(facts) if opened_before => Some(facts.ticks),
        SavedRecap::Facts(_) | SavedRecap::None | SavedRecap::Lost(_) => None,
    };
    if elapsed != ran || said.is_some_and(|said| said != ran) {
        return Err(damaged(said!(
            "its feed's anchor, tick {}, is not where its segment began: the world stands at \
             tick {}, {} ticks after a Push of round {} began",
            feed.anchor.raw(),
            now.raw(),
            ran,
            feed.round
        )));
    }
    Ok(elapsed)
}

/// The most ticks round `round`'s segment can run: its length on the
/// match state's own ladder, in whole ticks, rounded up.
///
/// # Errors
///
/// As [`Surface::host`].
fn host_ticks_of(surface: &Surface, round: u32) -> Result<u32, Error> {
    Ok(surface
        .host()?
        .world()
        .match_state()
        .length_for_round(round)
        .to_ticks_ceil())
}

/// The recap's record against this match (the module doc's bounds).
fn check_facts(
    facts: &RecapFacts,
    round: u32,
    feed: Option<&SavedFeed>,
    now: Tick,
    longest: u32,
    world_seats: &[SeatId],
    beacon_rows: usize,
) -> Result<(), Error> {
    if facts.round >= round || feed.is_some_and(|feed| feed.round != facts.round) {
        return Err(damaged(said!(
            "its recap tells round {}, which is not the round before round {} or not its feed's",
            facts.round,
            round
        )));
    }
    // The segment ran at most its round's length, the match state's own ladder
    // (`MatchState::length_for_round`): a record of a longer one is not this
    // match's. With a feed, its anchor holds the ticks exactly
    // (`check_anchor`).
    if facts.ticks > longest {
        return Err(damaged(said!(
            "its recap's segment ran {} ticks, past the {} its round's length allows",
            facts.ticks,
            longest
        )));
    }
    let in_match = |seat: &SeatId| world_seats.contains(seat);
    let ascending = |seats: &[SeatId]| {
        seats
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a.raw() < b.raw()))
    };
    let settled: Vec<SeatId> = facts.settled.iter().map(|(seat, _)| *seat).collect();
    let dark: Vec<SeatId> = facts.dark.iter().map(|dark| dark.seat).collect();
    let held: Vec<SeatId> = facts.held.iter().map(|(seat, _)| *seat).collect();
    let tallies: Vec<SeatId> = facts.tallies.iter().map(|(seat, _)| *seat).collect();
    if !settled.iter().all(in_match)
        || !ascending(&settled)
        || !dark.iter().all(in_match)
        || !ascending(&dark)
        || held != world_seats
        || {
            let mut sorted = world_seats.to_vec();
            sorted.sort_unstable_by_key(|seat| seat.raw());
            tallies != sorted
        }
        || !facts.failures.iter().all(|(seat, _)| in_match(seat))
    {
        return Err(damaged(
            "its recap's lists do not name this match's seats, each once and in order",
        ));
    }
    check_dark(&facts.dark, beacon_rows)?;
    // The segment's own length, as the feed saw it or, with no feed (a
    // `sealed` save), as the record says it ran.
    let ticks = match feed {
        Some(feed) => now.since(feed.anchor),
        None => facts.ticks,
    };
    let most = most_lines(ticks, held_room(world_seats.len())?)?;
    let failures = u64::try_from(facts.failures.len())
        .map_err(|_| Error::internal("more failures than a count holds"))?;
    if failures > most {
        return Err(damaged(said!(
            "its recap holds {} failed steps, past the {} a segment of {} ticks can report",
            failures,
            most,
            ticks
        )));
    }
    if let Some(rows) = &facts.sentry_fire {
        check_sentry_fire(rows, world_seats, most, ticks)?;
    }
    if let Some(rows) = &facts.blast_own {
        check_blast_own(rows, world_seats, most, ticks)?;
    }
    if let Some(rows) = &facts.ward_drops {
        check_ward_drops(rows, world_seats, most, ticks)?;
    }
    if let Some(rows) = &facts.study {
        check_study(rows, world_seats, most)?;
    }
    if let Some(tampering) = &facts.tampering {
        check_tampering(tampering, world_seats, most, ticks, beacon_rows)?;
    }
    match &facts.reports {
        // The world stands where the record's segment ended: a `lull` save's
        // Lull and a `sealed` one's opening Push consume no tick after it.
        Some(rows) => check_reports(rows, world_seats, most, ticks, now),
        None => Ok(()),
    }
}

/// The reports told late in the recap's record (M7's `sense2`; the module
/// doc's bounds), as the gateway writes them, of a segment of `ticks` that ended
/// at `now`.
fn check_reports(
    rows: &[LateReport],
    world_seats: &[SeatId],
    most: u64,
    ticks: u32,
    now: Tick,
) -> Result<(), Error> {
    let began = now
        .raw()
        .checked_sub(ticks)
        .map(Tick::new)
        .ok_or_else(|| damaged("its recap's segment ran longer than the match"))?;
    let latest = Ms::from_ticks(ticks);
    let told = rows.iter().all(|row| {
        world_seats.contains(&row.seat)
            && row.told_ms >= Ms::ZERO
            && row.told_ms <= latest
            && row.told_ms.raw().rem_euclid(MS_PER_TICK) == 0
    }) && rows.is_sorted_by_key(|row| row.told_ms);
    if !told {
        return Err(damaged(
            "its recap's late reports are not rows of a seat of this match each, in the order \
             they were told within the segment",
        ));
    }
    for row in rows {
        check_seen(row.told_ms, row.seen_ms, began)?;
    }
    let count = u64::try_from(rows.len())
        .map_err(|_| Error::internal("more late reports than a count holds"))?;
    if count > most {
        return Err(damaged(said!(
            "its recap holds {} late reports, past the {} a segment of {} ticks can report",
            count,
            most,
            ticks
        )));
    }
    Ok(())
}

/// The seats' tampering in the recap's record (M6's `tamp4a`; the module
/// doc's bounds), as the gateway writes it.
fn check_tampering(
    tampering: &Tampering,
    world_seats: &[SeatId],
    most: u64,
    ticks: u32,
    beacon_rows: usize,
) -> Result<(), Error> {
    let told = tampering.notes.iter().all(|note| {
        // A hand seen is another seat's of this match.
        let hand = match note.told {
            TamperTold::Marked(pharmakos_sim::tamper::Mark::HandSeen { by, .. }) => {
                by != note.seat && world_seats.contains(&by)
            }
            TamperTold::Marked(pharmakos_sim::tamper::Mark::LogAnomaly { .. })
            | TamperTold::Done(_)
            | TamperTold::Broken(_)
            | TamperTold::Scanned(_) => true,
        };
        hand && world_seats.contains(&note.seat) && note.after <= ticks
    }) && tampering.notes.is_sorted_by_key(|note| note.after);
    let key = |(seat, stake): &(SeatId, u32)| (seat.raw(), *stake);
    let doubted = tampering
        .doubt
        .iter()
        .all(|(seat, _)| world_seats.contains(seat))
        && tampering
            .doubt
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if key(a) < key(b)))
        && tampering.doubt.len() <= beacon_rows;
    if !told || !doubted {
        return Err(damaged(
            "its recap's tampering is not rows of a seat of this match each, a hand seen another \
             seat's of it, in the order they were told within the segment, and the Stakes in \
             doubt, each once and in order",
        ));
    }
    let count = u64::try_from(tampering.notes.len())
        .map_err(|_| Error::internal("more tampering rows than a count holds"))?;
    if count > most {
        return Err(damaged(said!(
            "its recap holds {} tampering rows, past the {} a segment of {} ticks can report",
            count,
            most,
            ticks
        )));
    }
    Ok(())
}

/// The study rows in the recap's record (M5's `study4`; the module doc's
/// bounds), each as the gateway writes it: a seat of this match a row; one
/// entry a seat's line, with no more steps than the line has; one clean book
/// and one countersign a standing Stake, the Ledger's once a settlement and
/// the commander's once a Push; a Stake's challenges on one row, at least one
/// passed and no more kept than passed; a Stake's bench on a line on one row,
/// closed at least once; and no more rows than the segment has lines.
fn check_study(rows: &[StudyNote], world_seats: &[SeatId], most: u64) -> Result<(), Error> {
    let mut seen = std::collections::BTreeSet::new();
    let shaped = rows.iter().all(|row| {
        world_seats.contains(&row.seat())
            && match *row {
                StudyNote::Entered {
                    seat, line, steps, ..
                } => {
                    usize::from(steps) <= line.steps().len()
                        && seen.insert((0, seat.raw(), None, line.id()))
                }
                // A Stake that stood when the Ledger told it is named, so a
                // book or a countersign is once a Stake; an unnamed one is
                // not counted.
                StudyNote::CleanBook { seat, stake, .. } => {
                    stake.is_none() || seen.insert((1, seat.raw(), stake, 0))
                }
                StudyNote::Countersigned { seat, stake, .. } => {
                    stake.is_none() || seen.insert((2, seat.raw(), stake, 0))
                }
                StudyNote::Challenges {
                    seat,
                    stake,
                    passed,
                    kept,
                } => passed >= 1 && kept <= passed && seen.insert((3, seat.raw(), stake, 0)),
                StudyNote::BenchLost {
                    seat,
                    stake,
                    line,
                    times,
                    ..
                } => times >= 1 && seen.insert((4, seat.raw(), stake, line.id())),
            }
    });
    if !shaped {
        return Err(damaged(
            "its recap's study is not a seat of this match a row, each line, Stake and bench \
             once, each count at least one and no more kept than passed, and no more steps than a \
             line has",
        ));
    }
    let count = u64::try_from(rows.len())
        .map_err(|_| Error::internal("more study rows than a count holds"))?;
    if count > most {
        return Err(damaged(said!(
            "its recap holds {} study rows, past the {} its segment can report",
            count,
            most
        )));
    }
    Ok(())
}

/// The wards that lost their cover in the recap's record (M4's surety; the
/// module doc's bounds): each a seat of this match, in the record's order
/// ([`WardDrop::order`]: by time, seat, guarantor and ward), within the
/// segment's ticks, a ward that is not its own guarantor, a ward told once a
/// tick, and no more of them than the segment has lines.
fn check_ward_drops(
    rows: &[WardDrop],
    world_seats: &[SeatId],
    most: u64,
    ticks: u32,
) -> Result<(), Error> {
    let timed = rows
        .windows(2)
        .all(|pair| matches!(pair, [a, b] if a.order() < b.order()));
    let mut told = std::collections::BTreeSet::new();
    let once = rows
        .iter()
        .all(|row| told.insert((row.after, row.seat.raw(), row.ward)));
    let shaped = rows.iter().all(|row| {
        world_seats.contains(&row.seat) && row.after <= ticks && row.ward != row.guarantor
    });
    if !timed || !once || !shaped {
        return Err(damaged(
            "its recap's dropped wards are not a ward of a seat of this match each, told in order \
             within the segment, once a tick, never its own guarantor",
        ));
    }
    let count = u64::try_from(rows.len())
        .map_err(|_| Error::internal("more dropped wards than a count holds"))?;
    if count > most {
        return Err(damaged(said!(
            "its recap holds {} dropped wards, past the {} a segment of {} ticks can report",
            count,
            most,
            ticks
        )));
    }
    Ok(())
}

/// The own blasts in the recap's record (M3; the module doc's bounds): the
/// rows as the live gateway builds them, from an ordered map by seat and
/// armament of counts that each start at one shell, each shell holding at
/// least one of the seat's own, and no more shells than the segment has
/// lines.
fn check_blast_own(
    rows: &[BlastOwn],
    world_seats: &[SeatId],
    most: u64,
    ticks: u32,
) -> Result<(), Error> {
    let key = |row: &BlastOwn| (row.seat.raw(), row.armament);
    let ordered = rows
        .windows(2)
        .all(|pair| matches!(pair, [a, b] if key(a) < key(b)));
    let named = rows
        .iter()
        .all(|row| pharmakos_sim::tables::Armament::from_id(row.armament).is_some());
    let counted = rows
        .iter()
        .all(|row| row.shells > 0 && row.hits >= row.shells);
    if !ordered || !named || !counted || !rows.iter().all(|row| world_seats.contains(&row.seat)) {
        return Err(damaged(
            "its recap's own blasts are not a row a seat of this match and armament, each once \
             and in order, an armament this build names, with a count of shells and at least \
             one hit a shell",
        ));
    }
    let mut shells: u64 = 0;
    for row in rows {
        shells = shells
            .checked_add(u64::from(row.shells))
            .ok_or_else(|| damaged("its recap holds more own blasts than a count holds"))?;
    }
    if shells > most {
        return Err(damaged(said!(
            "its recap holds {} own blasts, past the {} a segment of {} ticks can report",
            shells,
            most,
            ticks
        )));
    }
    Ok(())
}

/// The Sentries' fire in the recap's record (the module doc's bounds): the
/// rows as the live gateway builds them, from an ordered map of counts that
/// each start at one.
fn check_sentry_fire(
    rows: &[SentryFire],
    world_seats: &[SeatId],
    most: u64,
    ticks: u32,
) -> Result<(), Error> {
    let key = |row: &SentryFire| (row.seat.raw(), row.at, row.machine, row.card, row.reading);
    let ordered = rows
        .windows(2)
        .all(|pair| matches!(pair, [a, b] if key(a) < key(b)));
    let cards = rows
        .iter()
        .all(|row| row.card >= 1 && usize::from(row.card) <= pharmakos_sim::rote::MAX_ROTE_CARDS);
    let counted = rows.iter().all(|row| row.own > 0 || row.other > 0);
    let readings = rows
        .iter()
        .all(|row| pharmakos_sim::rote::Reading::from_id(row.reading).is_some());
    let machines = rows
        .iter()
        .all(|row| pharmakos_sim::rote::Machine::from_id(row.machine).is_some());
    if !ordered
        || !cards
        || !counted
        || !readings
        || !machines
        || !rows.iter().all(|row| world_seats.contains(&row.seat))
    {
        return Err(damaged(
            "its recap's gun fire is not a row a seat of this match, place, machine, card and \
             reading, each once and in order, a machine and a reading this build names and a \
             card a rote holds, with a count",
        ));
    }
    let mut openings: u64 = 0;
    for row in rows {
        openings = openings
            .checked_add(u64::from(row.own))
            .and_then(|sum| sum.checked_add(u64::from(row.other)))
            .ok_or_else(|| damaged("its recap holds more gun openings than a count holds"))?;
    }
    if openings > most {
        return Err(damaged(said!(
            "its recap holds {} gun openings, past the {} a segment of {} ticks can report",
            openings,
            most,
            ticks
        )));
    }
    Ok(())
}

// -------------------------------------------------------------------------
// The codec
// -------------------------------------------------------------------------

/// Whether a record of `format_version` names each line's place (version 7 and later,
/// decisions-log item 279).
const fn names_places(format_version: u32) -> bool {
    format_version > crate::save::PLACE_ABSENT
}

/// Whether a record of `format_version` keeps when what a line tells was seen,
/// and the reports told late: from version 16 (M7's `sense2`).
const fn keeps_seen(format_version: u32) -> bool {
    format_version > crate::save::SEEN_ABSENT
}

/// Whether a save of `format_version` keeps the lines no seat has been told yet,
/// and where each line told late was told: from version 17 (M7's `sense1b3`).
const fn keeps_held(format_version: u32) -> bool {
    format_version > crate::save::HELD_ABSENT
}

/// The most lines the gateway holds for `seats` seats.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a product past a `usize`.
fn held_room(seats: usize) -> Result<usize, Error> {
    seats
        .checked_mul(crate::held::HELD_LINES_A_SEAT)
        .ok_or_else(|| Error::internal("more held lines than a count holds"))
}

fn render_feed(feed: &SavedFeed, format_version: u32) -> Json {
    let with_place = names_places(format_version);
    let lines: Vec<Json> = feed
        .lines
        .iter()
        .map(|(event, witnesses)| {
            let audience = match event.audience {
                Audience::Public => object(vec![("to", text("public"))]),
                Audience::Private(seat) => {
                    object(vec![("to", text("private")), ("seat", seat_json(seat))])
                }
                Audience::World { owner, at, .. } => object(vec![
                    ("to", text("world")),
                    ("owner", nullable(owner, seat_json)),
                    (
                        "at",
                        Json::Array(vec![signed(at.x), signed(at.y), signed(at.z)]),
                    ),
                ]),
            };
            let mut members = vec![
                ("at_ms", signed(event.at_ms.raw())),
                ("kind", text(event.kind.name())),
                ("text", Json::String(event.text.clone())),
                ("audience", audience),
                (
                    "witnesses",
                    Json::Array(witnesses.seats().into_iter().map(seat_json).collect()),
                ),
                ("memo", nullable(event.memo, |memo| text(memo.name()))),
            ];
            // Nothing the record holds is left out: a place under an older
            // stamp, which no parsed save has, is written, and that text is
            // then refused as one its version never wrote.
            if with_place || event.place.is_some() {
                members.push((
                    "place",
                    nullable(event.place, |at| {
                        Json::Array(vec![signed(at.x), signed(at.y), signed(at.z)])
                    }),
                ));
            }
            // As the place above: never left out where the line holds one.
            if keeps_seen(format_version) || event.seen_ms.is_some() {
                members.push((
                    "seen_ms",
                    nullable(event.seen_ms, |seen| signed(seen.raw())),
                ));
            }
            if keeps_held(format_version) || event.brought_to.is_some() {
                members.push((
                    "told_at",
                    nullable(event.brought_to, |at| {
                        Json::Array(vec![signed(at.x), signed(at.y), signed(at.z)])
                    }),
                ));
            }
            object(members)
        })
        .collect();
    object(vec![
        ("round", unsigned(feed.round)),
        ("segment", unsigned(feed.segment)),
        ("anchor_tick", unsigned(feed.anchor.raw())),
        ("dropped_since", unsigned(feed.dropped_since)),
        ("lines", Json::Array(lines)),
    ])
}

/// The members a line of a record of `format_version` holds, each version's
/// own.
fn line_keys(format_version: u32) -> Vec<&'static str> {
    let mut keys = vec!["at_ms", "kind", "text", "audience", "witnesses", "memo"];
    if names_places(format_version) {
        keys.push("place");
    }
    if keeps_seen(format_version) {
        keys.push("seen_ms");
    }
    if keeps_held(format_version) {
        keys.push("told_at");
    }
    keys
}

/// A saved line's seen time (M7's `sense2`): in a record that keeps them, game
/// milliseconds or `null`, required; in an older one none, so every line reads
/// as told when it was seen.
fn parse_seen(line: &Json, format_version: u32) -> Result<Option<Ms>, Error> {
    if !keeps_seen(format_version) {
        return Ok(None);
    }
    match member(line, "seen_ms")? {
        Json::Null => Ok(None),
        seen => Ok(Some(Ms::new(i32_of(seen, "seen_ms")?))),
    }
}

/// A saved line's place (`place`, decisions-log item 279): in a record that
/// names places, three coordinates or `null`, required; in an older one,
/// none, so every line's place is `None`.
fn parse_place(line: &Json, format_version: u32) -> Result<Option<Voxel>, Error> {
    if !names_places(format_version) {
        return Ok(None);
    }
    voxel_or_null(line, "place")
}

/// A saved line's Stake (`told_at`, M7's `sense1b3`), as [`parse_place`] reads its
/// place: none in a record older than version 17.
fn parse_told_at(line: &Json, format_version: u32) -> Result<Option<Voxel>, Error> {
    if !keeps_held(format_version) {
        return Ok(None);
    }
    voxel_or_null(line, "told_at")
}

/// The member `key` of a saved line: three coordinates or `null`.
fn voxel_or_null(line: &Json, key: &str) -> Result<Option<Voxel>, Error> {
    let refused = || {
        damaged(said!(
            "a line's `{}` is not three coordinates or null",
            pharmakos_proto::json::grammar::quoted(key)
        ))
    };
    match member(line, key)? {
        Json::Null => Ok(None),
        Json::Array(coordinates) => match coordinates.as_slice() {
            [x, y, z] => Ok(Some(Voxel {
                x: i32_of(x, key)?,
                y: i32_of(y, key)?,
                z: i32_of(z, key)?,
            })),
            _ => Err(refused()),
        },
        _ => Err(refused()),
    }
}

fn parse_feed(value: &Json, format_version: u32) -> Result<SavedFeed, Error> {
    let keys = line_keys(format_version);
    let mut lines: Vec<(Event, Witnesses)> = Vec::new();
    for line in array_at(value, "lines")? {
        only_keys(line, &keys)?;
        let at_ms = Ms::new(i32_of(member(line, "at_ms")?, "at_ms")?);
        let kind = Kind::new(string_at(line, "kind")?)
            .map_err(|refused| damaged(said!("a line's kind: {}", refused.said())))?;
        let words = string_at(line, "text")?;
        // A line's length is held where every line is, live or restored:
        // `SegmentFeed::publish`, which the restore publishes through.
        let audience_json = member(line, "audience")?;
        let audience = match string_at(audience_json, "to")? {
            "public" => {
                only_keys(audience_json, &["to"])?;
                Audience::Public
            }
            "private" => {
                only_keys(audience_json, &["to", "seat"])?;
                Audience::Private(seat_of(member(audience_json, "seat")?)?)
            }
            "world" => {
                only_keys(audience_json, &["to", "owner", "at"])?;
                let owner = match member(audience_json, "owner")? {
                    Json::Null => None,
                    seat => Some(seat_of(seat)?),
                };
                let at = match array_at(audience_json, "at")? {
                    [x, y, z] => Voxel {
                        x: i32_of(x, "at")?,
                        y: i32_of(y, "at")?,
                        z: i32_of(z, "at")?,
                    },
                    _ => return Err(damaged("a line's place is not three coordinates")),
                };
                // A feed line is told at its place (`Surface::world_audience`
                // and the shots' audience), so the save keeps no height: a
                // place's is the line's.
                Audience::World {
                    owner,
                    at,
                    top: pharmakos_sim::sight::rows::Height::PLACE,
                }
            }
            _ => return Err(damaged("a line's audience is not public, private or world")),
        };
        let listed = array_at(line, "witnesses")?;
        if listed.len() > 8 {
            return Err(damaged("a line is witnessed by more than eight seats"));
        }
        let mut seats: Vec<SeatId> = Vec::with_capacity(listed.len());
        for seat in listed {
            let seat = seat_of(seat)?;
            if seats.last().is_some_and(|last| last.raw() >= seat.raw()) {
                return Err(damaged("a line's witnesses are not ascending, each once"));
            }
            seats.push(seat);
        }
        let witnesses = Witnesses::of_seats(&seats)
            .map_err(|refused| damaged(said!("a line's witnesses: {}", refused.said())))?;
        let memo = match member(line, "memo")? {
            Json::Null => None,
            Json::String(name) => {
                Some(Memo::parse(name).map_err(|refused| damaged(refused.said()))?)
            }
            _ => return Err(damaged("a line's memo is not a memo's name")),
        };
        let place = parse_place(line, format_version)?;
        let seen_ms = parse_seen(line, format_version)?;
        let brought_to = parse_told_at(line, format_version)?;
        lines.push((
            Event {
                at_ms,
                kind,
                text: words.to_owned(),
                audience,
                memo,
                place,
                seen_ms,
                brought_to,
                caption: None,
                out_of_touch: false,
            },
            witnesses,
        ));
    }
    only_keys(
        value,
        &["round", "segment", "anchor_tick", "dropped_since", "lines"],
    )?;
    Ok(SavedFeed {
        round: u32_of(member(value, "round")?, "round")?,
        segment: u32_of(member(value, "segment")?, "segment")?,
        anchor: Tick::new(u32_of(member(value, "anchor_tick")?, "anchor_tick")?),
        lines,
        dropped_since: u64_of(member(value, "dropped_since")?, "dropped_since")?,
    })
}

fn render_facts(facts: &RecapFacts, format_version: u32) -> Json {
    let seat_value = |seat: SeatId, key: &str, value: Json| {
        object(vec![("seat", seat_json(seat)), (key, value)])
    };
    let mut members = vec![
        ("round", unsigned(facts.round)),
        ("ticks", unsigned(facts.ticks)),
        (
            "settled",
            Json::Array(
                facts
                    .settled
                    .iter()
                    .map(|(seat, credit)| seat_value(*seat, "dollars", signed(*credit)))
                    .collect(),
            ),
        ),
        (
            "dark",
            Json::Array(
                facts
                    .dark
                    .iter()
                    .map(|dark| render_dark(dark, format_version))
                    .collect(),
            ),
        ),
        (
            "held",
            Json::Array(
                facts
                    .held
                    .iter()
                    .map(|(seat, held)| {
                        seat_value(
                            *seat,
                            "dollars",
                            nullable(*held, |money| signed(money.raw())),
                        )
                    })
                    .collect(),
            ),
        ),
        (
            "failures",
            Json::Array(
                facts
                    .failures
                    .iter()
                    .map(|(seat, value)| seat_value(*seat, "value", signed(*value)))
                    .collect(),
            ),
        ),
        ("dropped", unsigned(facts.dropped)),
        (
            "tallies",
            Json::Array(
                facts
                    .tallies
                    .iter()
                    .map(|(seat, tally)| {
                        object(vec![
                            ("seat", seat_json(*seat)),
                            ("destroyed", signed(tally.destroyed.raw())),
                            ("kills", unsigned(tally.kills)),
                            ("shared_kills", unsigned(tally.shared_kills)),
                            ("losses", unsigned(tally.losses)),
                        ])
                    })
                    .collect(),
            ),
        ),
    ];
    // Format version 5's member: the count, or `null` for a record that holds
    // none (one read from a version-4 save). Under a version-4 stamp a record
    // with no count is written as that version wrote it, with no member.
    let as_version_4 =
        format_version == crate::save::SENTRY_FIRE_ABSENT && facts.sentry_fire.is_none();
    if !as_version_4 {
        members.push((
            "sentry_fire",
            nullable(facts.sentry_fire.as_deref(), |rows| {
                render_sentry_fire(rows, format_version)
            }),
        ));
    }
    // Format version 10's member (M3): the count, or `null` for a record
    // that holds none (one read from an older save). Under an older stamp it
    // is written as that version wrote it, with no member; a count is never
    // left out, and is refused when read as one that version never wrote.
    if names_machines(format_version) || facts.blast_own.is_some() {
        members.push((
            "blast_own",
            nullable(facts.blast_own.as_deref(), render_blast_own),
        ));
    }
    push_ward_drops(&mut members, facts, format_version);
    push_study(&mut members, facts, format_version);
    push_tampering(&mut members, facts, format_version);
    push_reports(&mut members, facts, format_version);
    object(members)
}

/// Format version 16's member (M7's `sense2`), as version 13's.
fn push_reports(members: &mut Vec<(&str, Json)>, facts: &RecapFacts, format_version: u32) {
    if keeps_seen(format_version) || facts.reports.is_some() {
        members.push((
            "reports",
            nullable(facts.reports.as_deref(), render_reports),
        ));
    }
}

/// The most bytes one late report takes in a save, its indentation and its
/// comma counted: five members at their widest and a place's three numbers,
/// for [`crate::save::Save::max_bytes`].
pub(crate) const LATE_REPORT_BYTES: usize = 512;

/// The record's late reports (format version 16), a row a line, each with its
/// `kind`: `found`, with its place or `null`, or `refreshed`, with how many
/// looks.
fn render_reports(rows: &[LateReport]) -> Json {
    Json::Array(
        rows.iter()
            .map(|row| {
                let (kind, what) = match row.what {
                    Reported::Found(at) => (
                        "found",
                        (
                            "at",
                            nullable(at, |at| Json::Array(at.into_iter().map(signed).collect())),
                        ),
                    ),
                    Reported::Refreshed(looks) => ("refreshed", ("looks", unsigned(looks.get()))),
                };
                object(vec![
                    ("kind", text(kind)),
                    ("seat", seat_json(row.seat)),
                    ("told_ms", signed(row.told_ms.raw())),
                    ("seen_ms", signed(row.seen_ms.raw())),
                    what,
                ])
            })
            .collect(),
    )
}

/// Format version 13's member (M5's `study4`), as version 12's: the rows,
/// or `null` for a record that holds none, and under an older stamp no
/// member for a record that holds none.
fn push_study(members: &mut Vec<(&str, Json)>, facts: &RecapFacts, format_version: u32) {
    if lists_study(format_version) || facts.study.is_some() {
        members.push(("study", nullable(facts.study.as_deref(), render_study)));
    }
}

/// The record's study rows (format version 13), a row an event or a
/// Stake's challenges, each with its `kind`.
fn render_study(rows: &[StudyNote]) -> Json {
    let stake_json = |stake: Option<u32>| nullable(stake, unsigned);
    Json::Array(
        rows.iter()
            .map(|row| match *row {
                StudyNote::Entered {
                    seat,
                    line,
                    proof,
                    steps,
                } => object(vec![
                    ("kind", text("entered")),
                    ("seat", seat_json(seat)),
                    ("line", unsigned(line.id())),
                    ("proof", unsigned(proof)),
                    ("steps", unsigned(steps)),
                ]),
                StudyNote::CleanBook { seat, stake, proof } => object(vec![
                    ("kind", text("clean_book")),
                    ("seat", seat_json(seat)),
                    ("stake", stake_json(stake)),
                    ("proof", unsigned(proof)),
                ]),
                StudyNote::Challenges {
                    seat,
                    stake,
                    passed,
                    kept,
                } => object(vec![
                    ("kind", text("challenges")),
                    ("seat", seat_json(seat)),
                    ("stake", stake_json(stake)),
                    ("passed", unsigned(passed)),
                    ("kept", unsigned(kept)),
                ]),
                StudyNote::Countersigned { seat, stake, proof } => object(vec![
                    ("kind", text("countersigned")),
                    ("seat", seat_json(seat)),
                    ("stake", stake_json(stake)),
                    ("proof", unsigned(proof)),
                ]),
                StudyNote::BenchLost {
                    seat,
                    stake,
                    line,
                    times,
                    loose,
                } => object(vec![
                    ("kind", text("bench_lost")),
                    ("seat", seat_json(seat)),
                    ("stake", stake_json(stake)),
                    ("line", unsigned(line.id())),
                    ("times", unsigned(times)),
                    ("loose", unsigned(loose)),
                ]),
            })
            .collect(),
    )
}

/// Format version 15's member (M6's `tamp4a`), as version 13's.
fn push_tampering(members: &mut Vec<(&str, Json)>, facts: &RecapFacts, format_version: u32) {
    if lists_tampering(format_version) || facts.tampering.is_some() {
        members.push((
            "tampering",
            nullable(facts.tampering.as_ref(), render_tampering),
        ));
    }
}

/// The record's tampering (format version 15): its rows, each with its `kind`
/// and the event's own `value`, and the Stakes in doubt.
fn render_tampering(tampering: &Tampering) -> Json {
    let notes = tampering
        .notes
        .iter()
        .map(|note| {
            let (kind, value) = match note.told {
                TamperTold::Done(stripped) => ("done", stripped.encode()),
                TamperTold::Broken(broken) => ("broken", broken.encode()),
                TamperTold::Marked(mark) => ("marked", mark.encode()),
                TamperTold::Scanned(found) => ("scanned", found.encode()),
            };
            let [x, y, z] = note.at;
            object(vec![
                ("kind", text(kind)),
                ("seat", seat_json(note.seat)),
                ("after", unsigned(note.after)),
                ("stake", nullable(note.stake, unsigned)),
                ("x", signed(x)),
                ("y", signed(y)),
                ("z", signed(z)),
                ("value", signed(value)),
            ])
        })
        .collect();
    let doubt = tampering
        .doubt
        .iter()
        .map(|(seat, stake)| {
            object(vec![
                ("seat", seat_json(*seat)),
                ("stake", unsigned(*stake)),
            ])
        })
        .collect();
    object(vec![
        ("notes", Json::Array(notes)),
        ("doubt", Json::Array(doubt)),
    ])
}

/// Format version 12's member (M4's surety), as version 10's in
/// [`render_facts`]: the list, or `null` for a record that holds none, and
/// under an older stamp no member for a record that holds none.
fn push_ward_drops(members: &mut Vec<(&str, Json)>, facts: &RecapFacts, format_version: u32) {
    if lists_ward_drops(format_version) || facts.ward_drops.is_some() {
        members.push((
            "ward_drops",
            nullable(facts.ward_drops.as_deref(), render_ward_drops),
        ));
    }
}

/// The record's dropped wards (format version 12), a row a ward.
fn render_ward_drops(rows: &[WardDrop]) -> Json {
    Json::Array(
        rows.iter()
            .map(|drop| {
                object(vec![
                    ("seat", seat_json(drop.seat)),
                    ("after", unsigned(drop.after)),
                    ("ward", unsigned(drop.ward)),
                    ("guarantor", unsigned(drop.guarantor)),
                    ("fell", Json::Bool(drop.fell)),
                ])
            })
            .collect(),
    )
}

/// The record's own blasts (format version 10), a row a seat and armament.
fn render_blast_own(rows: &[BlastOwn]) -> Json {
    Json::Array(
        rows.iter()
            .map(|blast| {
                object(vec![
                    ("seat", seat_json(blast.seat)),
                    ("armament", unsigned(blast.armament)),
                    ("shells", unsigned(blast.shells)),
                    ("hits", unsigned(blast.hits)),
                ])
            })
            .collect(),
    )
}

/// The record's count of Sentry fire, a row a seat, place, card and, from
/// format version 6, the card's reading.
fn render_sentry_fire(rows: &[SentryFire], format_version: u32) -> Json {
    let with_reading = names_readings(format_version);
    let with_machine = names_machines(format_version);
    Json::Array(
        rows.iter()
            .map(|fire| {
                let mut members = vec![
                    ("seat", seat_json(fire.seat)),
                    (
                        "at",
                        Json::Array(fire.at.iter().map(|axis| signed(*axis)).collect()),
                    ),
                ];
                // A row an older version wrote is a Sentry's, so the member
                // is written under an older stamp only when it is not.
                if with_machine || fire.machine != SENTRY {
                    members.push(("machine", unsigned(fire.machine)));
                }
                members.push(("card", unsigned(fire.card)));
                if with_reading {
                    members.push(("reading", unsigned(fire.reading)));
                }
                members.push(("own", unsigned(fire.own)));
                members.push(("other", unsigned(fire.other)));
                object(members)
            })
            .collect(),
    )
}

/// Whether a record of `format_version` names each Sentry fire row's
/// reading: from version 6 (S4's slice 2). Before it every card read motion
/// in the arc, the one reading those builds had.
const fn names_readings(format_version: u32) -> bool {
    format_version > crate::save::FIRST_ROUND_ABSENT
}

/// Whether a record of `format_version` names each gun fire row's machine
/// and counts own blasts: from version 10 (M3). Before it the one gun that
/// ran a rote was the Sentry.
const fn names_machines(format_version: u32) -> bool {
    format_version > crate::save::GUN_FIRE_ABSENT
}

/// Whether a record of `format_version` lists the wards that lost their
/// cover: from version 12 (M4's surety).
const fn lists_ward_drops(format_version: u32) -> bool {
    format_version > crate::save::WARD_DROPS_ABSENT
}

/// The record's dark beacons against this match (decisions-log item 333):
/// each seat's a list of at least one ordinal, ascending, each once, no more
/// than the world's beacon rows; every row keeping a headroom or none
/// keeping one (a record carried from a version-13 save keeps none, and
/// every build since writes one on every row); with none, a shed above zero,
/// since no build that kept none wrote another; and with one, a shed less it
/// that fits, so the recap can tell it.
///
/// # Errors
///
/// [`crate::error::Code::InvalidArgument`], as damaged, for any other.
fn check_dark(dark: &[DarkAtEnd], beacon_rows: usize) -> Result<(), Error> {
    let kept = dark.iter().filter(|row| row.headroom.is_some()).count();
    if kept != 0 && kept != dark.len() {
        return Err(damaged(
            "its recap's dark beacons keep a headroom on some rows and not on others",
        ));
    }
    for row in dark {
        let ordered = row
            .ordinals
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a < b));
        if !ordered || row.ordinals.is_empty() || row.ordinals.len() > beacon_rows {
            return Err(damaged(said!(
                "its recap's dark beacons of seat {} are not the beacons a seat can have, each \
                 once and in order",
                row.seat.raw()
            )));
        }
        let told = match row.headroom {
            None => row.shed.raw() > 0,
            Some(headroom) => row.shed.raw().checked_sub(headroom.raw()).is_some(),
        };
        if !told {
            return Err(damaged(said!(
                "its recap's dark beacons of seat {} shed {} kW, which no build wrote with that \
                 headroom",
                row.seat.raw(),
                row.shed.raw()
            )));
        }
    }
    Ok(())
}

/// One seat's dark beacons as the record writes them under
/// `format_version`, the headroom from version 14: and below it too when the
/// record keeps one, which the older version's reader then refuses, since
/// nothing is ever left out (`render_as`).
fn render_dark(dark: &DarkAtEnd, format_version: u32) -> Json {
    let mut row = vec![
        ("seat", seat_json(dark.seat)),
        (
            "ordinals",
            Json::Array(dark.ordinals.iter().map(|o| unsigned(*o)).collect()),
        ),
        ("shed_kw", signed(dark.shed.raw())),
    ];
    if keeps_headroom(format_version) || dark.headroom.is_some() {
        row.push((
            "headroom_kw",
            nullable(dark.headroom.as_ref(), |kw| signed(kw.raw())),
        ));
    }
    object(row)
}

/// One seat's dark beacons read back from a record of `format_version`
/// ([`render_dark`]'s shape, and no other member).
///
/// # Errors
///
/// [`crate::error::Code::InvalidArgument`] for a row of another shape, a
/// value of the wrong kind or range, or more dark beacons than a seat can
/// have.
fn parse_dark(row: &Json, format_version: u32) -> Result<DarkAtEnd, Error> {
    if keeps_headroom(format_version) {
        only_keys(row, &["seat", "ordinals", "shed_kw", "headroom_kw"])?;
    } else {
        only_keys(row, &["seat", "ordinals", "shed_kw"])?;
    }
    let listed = array_at(row, "ordinals")?;
    if listed.len() > usize::from(u16::MAX) {
        return Err(damaged(
            "its recap lists more dark beacons than a seat can have",
        ));
    }
    let mut ordinals = Vec::with_capacity(listed.len());
    for ordinal in listed {
        ordinals.push(u32_of(ordinal, "ordinals")?);
    }
    let headroom = if keeps_headroom(format_version) {
        match member(row, "headroom_kw")? {
            Json::Null => None,
            kw => Some(Kw::new(i32_of(kw, "headroom_kw")?)),
        }
    } else {
        None
    };
    Ok(DarkAtEnd {
        seat: seat_of(member(row, "seat")?)?,
        ordinals,
        shed: Kw::new(i32_of(member(row, "shed_kw")?, "shed_kw")?),
        headroom,
    })
}

/// Whether a record of `format_version` carries each dark-beacon row's
/// headroom: from version 14 (`darkfix`, decisions-log item 333).
const fn keeps_headroom(format_version: u32) -> bool {
    format_version > crate::save::HEADROOM_ABSENT
}

/// Whether a record of `format_version` lists the seats' tampering: from
/// version 15 (M6's `tamp4a`).
const fn lists_tampering(format_version: u32) -> bool {
    format_version > crate::save::TAMPERING_ABSENT
}

/// Whether a record of `format_version` lists the seats' study: from
/// version 13 (M5's `study4`).
const fn lists_study(format_version: u32) -> bool {
    format_version > crate::save::STUDY_ABSENT
}

/// The Sentry's machine id, which every row an older version wrote names.
const SENTRY: u8 =
    pharmakos_sim::rote::Machine::Structure(pharmakos_sim::tables::StructureKind::Sentry).id();

/// Read the record's count of Sentry fire: each row's shape. Its bounds are
/// [`check_sentry_fire`]'s, against the match.
fn parse_sentry_fire(listed: &[Json], format_version: u32) -> Result<Vec<SentryFire>, Error> {
    let with_reading = names_readings(format_version);
    let with_machine = names_machines(format_version);
    let mut rows = Vec::new();
    for row in listed {
        let mut keys = vec!["seat", "at"];
        if with_machine {
            keys.push("machine");
        }
        keys.push("card");
        if with_reading {
            keys.push("reading");
        }
        keys.extend(["own", "other"]);
        only_keys(row, &keys)?;
        let [x, y, z] = array_at(row, "at")? else {
            return Err(damaged(
                "its recap names a Sentry's place that is not three whole numbers",
            ));
        };
        rows.push(SentryFire {
            seat: seat_of(member(row, "seat")?)?,
            at: [i32_of(x, "at")?, i32_of(y, "at")?, i32_of(z, "at")?],
            // A row before version 10 was the one gun that ran a rote then.
            machine: if with_machine {
                fits(member(row, "machine")?, "machine")?
            } else {
                SENTRY
            },
            card: fits(member(row, "card")?, "card")?,
            // A version-5 row was written by the one reading that build had.
            reading: if with_reading {
                fits(member(row, "reading")?, "reading")?
            } else {
                pharmakos_sim::rote::Reading::MotionInArc.id()
            },
            own: u32_of(member(row, "own")?, "own")?,
            other: u32_of(member(row, "other")?, "other")?,
        });
    }
    Ok(rows)
}

/// The members a record of `format_version` holds, each version's own.
fn facts_keys(format_version: u32) -> Vec<&'static str> {
    // Version 4 wrote no count of Sentry fire, so a version-4 record that
    // holds the member is not one that version wrote; from version 5 the
    // member is required (`member` below refuses its absence).
    let counted = format_version != crate::save::SENTRY_FIRE_ABSENT;
    let mut keys = vec![
        "round", "ticks", "settled", "dark", "held", "failures", "dropped", "tallies",
    ];
    if counted {
        keys.push("sentry_fire");
    }
    if names_machines(format_version) {
        keys.push("blast_own");
    }
    if lists_ward_drops(format_version) {
        keys.push("ward_drops");
    }
    if lists_study(format_version) {
        keys.push("study");
    }
    if lists_tampering(format_version) {
        keys.push("tampering");
    }
    if keeps_seen(format_version) {
        keys.push("reports");
    }
    keys
}

fn parse_facts(value: &Json, format_version: u32) -> Result<RecapFacts, Error> {
    only_keys(value, &facts_keys(format_version))?;
    let seated = |key: &str| -> Result<Vec<&Json>, Error> {
        let rows = array_at(value, key)?;
        if rows.len() > 8 {
            return Err(damaged(said!(
                "its recap's `{}` names more seats than a match has",
                pharmakos_proto::json::grammar::quoted(key)
            )));
        }
        Ok(rows.iter().collect())
    };
    let mut settled = Vec::new();
    for row in seated("settled")? {
        only_keys(row, &["seat", "dollars"])?;
        settled.push((
            seat_of(member(row, "seat")?)?,
            i64_of(member(row, "dollars")?, "dollars")?,
        ));
    }
    let mut dark = Vec::new();
    for row in seated("dark")? {
        dark.push(parse_dark(row, format_version)?);
    }
    let mut held = Vec::new();
    for row in seated("held")? {
        only_keys(row, &["seat", "dollars"])?;
        let dollars = match member(row, "dollars")? {
            Json::Null => None,
            dollars => Some(Money::new(i64_of(dollars, "dollars")?)),
        };
        held.push((seat_of(member(row, "seat")?)?, dollars));
    }
    let mut failures = Vec::new();
    for row in array_at(value, "failures")? {
        only_keys(row, &["seat", "value"])?;
        failures.push((
            seat_of(member(row, "seat")?)?,
            i64_of(member(row, "value")?, "value")?,
        ));
    }
    let mut tallies = Vec::new();
    for row in seated("tallies")? {
        only_keys(
            row,
            &["seat", "destroyed", "kills", "shared_kills", "losses"],
        )?;
        tallies.push((
            seat_of(member(row, "seat")?)?,
            Tally {
                destroyed: Money::new(i64_of(member(row, "destroyed")?, "destroyed")?),
                kills: u32_of(member(row, "kills")?, "kills")?,
                shared_kills: u32_of(member(row, "shared_kills")?, "shared_kills")?,
                losses: u32_of(member(row, "losses")?, "losses")?,
            },
        ));
    }
    let (sentry_fire, blast_own) = parse_gun_fire(value, format_version)?;
    let ward_drops = parse_ward_drops_member(value, format_version)?;
    let study = parse_study_member(value, format_version)?;
    let tampering = parse_tampering_member(value, format_version)?;
    let reports = parse_reports_member(value, format_version)?;
    Ok(RecapFacts {
        round: u32_of(member(value, "round")?, "round")?,
        ticks: u32_of(member(value, "ticks")?, "ticks")?,
        settled,
        dark,
        held,
        failures,
        dropped: u64_of(member(value, "dropped")?, "dropped")?,
        tallies,
        sentry_fire,
        blast_own,
        ward_drops,
        study,
        tampering,
        reports,
    })
}

/// The record's late reports: format version 16's list, or `None` for a record
/// that holds none (`null`) or an older one, which wrote none.
fn parse_reports_member(
    value: &Json,
    format_version: u32,
) -> Result<Option<Vec<LateReport>>, Error> {
    if !keeps_seen(format_version) || matches!(member(value, "reports")?, Json::Null) {
        return Ok(None);
    }
    array_at(value, "reports")?
        .iter()
        .map(parse_report)
        .collect::<Result<Vec<LateReport>, Error>>()
        .map(Some)
}

/// Read one late report's shape by its `kind`: the save's own size cap bounds
/// the list, and its bounds are [`check_reports`]'s.
fn parse_report(row: &Json) -> Result<LateReport, Error> {
    let what = match string_at(row, "kind")? {
        "found" => {
            only_keys(row, &["kind", "seat", "told_ms", "seen_ms", "at"])?;
            Reported::Found(match member(row, "at")? {
                Json::Null => None,
                Json::Array(coordinates) => match coordinates.as_slice() {
                    [x, y, z] => Some([i32_of(x, "at")?, i32_of(y, "at")?, i32_of(z, "at")?]),
                    _ => return Err(damaged("a late report's place is not three coordinates")),
                },
                _ => {
                    return Err(damaged(
                        "a late report's place is not three coordinates or null",
                    ));
                }
            })
        }
        "refreshed" => {
            only_keys(row, &["kind", "seat", "told_ms", "seen_ms", "looks"])?;
            Reported::Refreshed(
                core::num::NonZeroU32::new(u32_of(member(row, "looks")?, "looks")?)
                    .ok_or_else(|| damaged("a late report refreshes no sighting"))?,
            )
        }
        _ => {
            return Err(damaged(
                "its recap holds a late report of a kind this build does not read",
            ));
        }
    };
    Ok(LateReport {
        seat: seat_of(member(row, "seat")?)?,
        told_ms: Ms::new(i32_of(member(row, "told_ms")?, "told_ms")?),
        seen_ms: Ms::new(i32_of(member(row, "seen_ms")?, "seen_ms")?),
        what,
    })
}

/// The record's tampering: format version 15's, or `None` for a record that
/// holds none (`null`) or an older one, which wrote none.
fn parse_tampering_member(value: &Json, format_version: u32) -> Result<Option<Tampering>, Error> {
    if !lists_tampering(format_version) {
        return Ok(None);
    }
    match member(value, "tampering")? {
        Json::Null => Ok(None),
        tampering => parse_tampering(tampering).map(Some),
    }
}

/// Read the record's tampering, each row's shape, and its value by the sim's
/// own reader of that kind of event: the save's own size cap bounds the
/// lists, and their bounds are [`check_tampering`]'s.
fn parse_tampering(value: &Json) -> Result<Tampering, Error> {
    use pharmakos_sim::tamper::{Broken, Mark, ScanFound, Stripped};
    only_keys(value, &["notes", "doubt"])?;
    let listed = array_at(value, "notes")?;
    let mut notes = Vec::with_capacity(listed.len());
    for row in listed {
        only_keys(
            row,
            &["kind", "seat", "after", "stake", "x", "y", "z", "value"],
        )?;
        let written = i64_of(member(row, "value")?, "value")?;
        let told = match string_at(row, "kind")? {
            "done" => Stripped::of_value(written).map(TamperTold::Done),
            "broken" => Broken::of_value(written).map(TamperTold::Broken),
            "marked" => Mark::of_value(written).map(TamperTold::Marked),
            "scanned" => ScanFound::of_value(written).map(TamperTold::Scanned),
            _ => None,
        }
        .ok_or_else(|| {
            damaged(
                "its recap's tampering holds a row of a kind or a value this build does not read",
            )
        })?;
        notes.push(TamperNote {
            seat: seat_of(member(row, "seat")?)?,
            after: u32_of(member(row, "after")?, "after")?,
            stake: match member(row, "stake")? {
                Json::Null => None,
                stake => Some(u32_of(stake, "stake")?),
            },
            at: [
                i32_of(member(row, "x")?, "x")?,
                i32_of(member(row, "y")?, "y")?,
                i32_of(member(row, "z")?, "z")?,
            ],
            told,
        });
    }
    let mut doubt = Vec::new();
    for row in array_at(value, "doubt")? {
        only_keys(row, &["seat", "stake"])?;
        doubt.push((
            seat_of(member(row, "seat")?)?,
            u32_of(member(row, "stake")?, "stake")?,
        ));
    }
    Ok(Tampering { notes, doubt })
}

/// The record's study member: format version 13's list, or `None` for a
/// record that holds none (`null`) or an older one, which wrote none.
fn parse_study_member(value: &Json, format_version: u32) -> Result<Option<Vec<StudyNote>>, Error> {
    if lists_study(format_version) && !matches!(member(value, "study")?, Json::Null) {
        Ok(Some(parse_study(array_at(value, "study")?)?))
    } else {
        Ok(None)
    }
}

/// Read the record's study rows, each row's shape by its `kind`, as the
/// failures are read: the save's own size cap bounds the list, and its
/// bounds are [`check_study`]'s.
fn parse_study(listed: &[Json]) -> Result<Vec<StudyNote>, Error> {
    let line_at = |row: &Json| {
        u8::try_from(u32_of(member(row, "line")?, "line")?)
            .ok()
            .and_then(pharmakos_sim::study::Line::from_id)
            .ok_or_else(|| damaged("its recap's study names a line this build does not"))
    };
    let stake_at = |row: &Json| match member(row, "stake")? {
        Json::Null => Ok(None),
        stake => u32_of(stake, "stake").map(Some),
    };
    let mut rows = Vec::with_capacity(listed.len());
    for row in listed {
        let seat = || seat_of(member(row, "seat")?);
        let note = match string_at(row, "kind")? {
            "entered" => {
                only_keys(row, &["kind", "seat", "line", "proof", "steps"])?;
                StudyNote::Entered {
                    seat: seat()?,
                    line: line_at(row)?,
                    proof: u64_of(member(row, "proof")?, "proof")?,
                    steps: u8::try_from(u32_of(member(row, "steps")?, "steps")?).map_err(|_| {
                        damaged("its recap's study grants more steps than a line has")
                    })?,
                }
            }
            "clean_book" => {
                only_keys(row, &["kind", "seat", "stake", "proof"])?;
                StudyNote::CleanBook {
                    seat: seat()?,
                    stake: stake_at(row)?,
                    proof: u64_of(member(row, "proof")?, "proof")?,
                }
            }
            "challenges" => {
                only_keys(row, &["kind", "seat", "stake", "passed", "kept"])?;
                StudyNote::Challenges {
                    seat: seat()?,
                    stake: stake_at(row)?,
                    passed: u32_of(member(row, "passed")?, "passed")?,
                    kept: u32_of(member(row, "kept")?, "kept")?,
                }
            }
            "countersigned" => {
                only_keys(row, &["kind", "seat", "stake", "proof"])?;
                StudyNote::Countersigned {
                    seat: seat()?,
                    stake: stake_at(row)?,
                    proof: u64_of(member(row, "proof")?, "proof")?,
                }
            }
            "bench_lost" => {
                only_keys(row, &["kind", "seat", "stake", "line", "times", "loose"])?;
                StudyNote::BenchLost {
                    seat: seat()?,
                    stake: stake_at(row)?,
                    line: line_at(row)?,
                    times: u32_of(member(row, "times")?, "times")?,
                    loose: u64_of(member(row, "loose")?, "loose")?,
                }
            }
            _ => {
                return Err(damaged(
                    "its recap's study holds a row of a kind this build does not name",
                ));
            }
        };
        rows.push(note);
    }
    Ok(rows)
}

/// The record's dropped wards (from format version 12), `None` where the
/// version kept none or the record holds `null`.
fn parse_ward_drops_member(
    value: &Json,
    format_version: u32,
) -> Result<Option<Vec<WardDrop>>, Error> {
    if lists_ward_drops(format_version) && !matches!(member(value, "ward_drops")?, Json::Null) {
        Ok(Some(parse_ward_drops(array_at(value, "ward_drops")?)?))
    } else {
        Ok(None)
    }
}

/// Read the record's dropped wards, each row's shape, as the failures are
/// read: the save's own size cap bounds the list, and its bounds are
/// [`check_ward_drops`]'s, against the segment's lines.
fn parse_ward_drops(listed: &[Json]) -> Result<Vec<WardDrop>, Error> {
    let mut rows = Vec::with_capacity(listed.len());
    for row in listed {
        only_keys(row, &["seat", "after", "ward", "guarantor", "fell"])?;
        let fell = match member(row, "fell")? {
            Json::Bool(fell) => *fell,
            _ => return Err(damaged("its recap's `fell` is not true or false")),
        };
        rows.push(WardDrop {
            seat: seat_of(member(row, "seat")?)?,
            after: u32_of(member(row, "after")?, "after")?,
            ward: u32_of(member(row, "ward")?, "ward")?,
            guarantor: u32_of(member(row, "guarantor")?, "guarantor")?,
            fell,
        });
    }
    Ok(rows)
}

/// A record's two counts of gun fire, as [`parse_gun_fire`] reads them.
type GunFire = (Option<Vec<SentryFire>>, Option<Vec<BlastOwn>>);

/// The record's two counts of gun fire: the openings (from format version 5)
/// and the own blasts (from version 10), each `None` where the version kept
/// none or the record holds `null`.
fn parse_gun_fire(value: &Json, format_version: u32) -> Result<GunFire, Error> {
    let counted = format_version != crate::save::SENTRY_FIRE_ABSENT;
    let sentry_fire = if counted && !matches!(member(value, "sentry_fire")?, Json::Null) {
        Some(parse_sentry_fire(
            array_at(value, "sentry_fire")?,
            format_version,
        )?)
    } else {
        None
    };
    let blast_own =
        if names_machines(format_version) && !matches!(member(value, "blast_own")?, Json::Null) {
            Some(parse_blast_own(array_at(value, "blast_own")?)?)
        } else {
            None
        };
    Ok((sentry_fire, blast_own))
}

/// Read the record's own blasts: each row's shape, the list held to a
/// match's seats times the armaments a byte names before each row is read.
/// Its bounds are [`check_blast_own`]'s, against the match.
fn parse_blast_own(listed: &[Json]) -> Result<Vec<BlastOwn>, Error> {
    if listed.len() > 8 * 256 {
        return Err(damaged(
            "its recap lists more own blasts than a match's seats and armaments can hold",
        ));
    }
    let mut rows = Vec::with_capacity(listed.len());
    for row in listed {
        only_keys(row, &["seat", "armament", "shells", "hits"])?;
        rows.push(BlastOwn {
            seat: seat_of(member(row, "seat")?)?,
            armament: fits(member(row, "armament")?, "armament")?,
            shells: u32_of(member(row, "shells")?, "shells")?,
            hits: u32_of(member(row, "hits")?, "hits")?,
        });
    }
    Ok(rows)
}

// -------------------------------------------------------------------------
// JSON helpers: the save's own spelling (`crate::save`), each refusal the
// save's `damaged` sentence
// -------------------------------------------------------------------------

/// The refusal for a member that is not one this build wrote: the save's own
/// sentence ([`crate::save`]'s), so a resume says one thing however it fails.
fn damaged(why: impl Into<Said>) -> Error {
    Error::invalid(said!(
        "this is not a save this build can resume: its last Push: {}",
        why.into()
    ))
}

fn object(entries: Vec<(&str, Json)>) -> Json {
    Json::Object(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    )
}

fn text(value: &str) -> Json {
    Json::String(value.to_owned())
}

fn unsigned(value: impl Into<u64>) -> Json {
    Json::Number(value.into().to_string())
}

fn signed(value: impl Into<i64>) -> Json {
    Json::Number(value.into().to_string())
}

fn seat_json(seat: SeatId) -> Json {
    unsigned(seat.raw())
}

/// `null` for none, the value's JSON for one: the save's spelling of an
/// optional field.
fn nullable<T>(value: Option<T>, json: impl FnOnce(T) -> Json) -> Json {
    match value {
        Some(value) => json(value),
        None => Json::Null,
    }
}

/// The most sim lines a segment of `ticks` ticks can put on its feed:
/// [`EVENT_BUS_CAPACITY`] for each of its drains, one a tick it played and
/// [`DRAINS_BEYOND_TICKS`] more, each told in [`LINES_AN_EVENT`] at most, plus
/// `extra` lines of the gateway's own.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a sum past `u64`, which a `u32` of
/// ticks, a 512-event bus and a few seats cannot reach.
fn most_lines(ticks: u32, extra: usize) -> Result<u64, Error> {
    let past = || Error::internal("a segment's line bound does not fit a count");
    let capacity = u64::try_from(EVENT_BUS_CAPACITY).map_err(|_| past())?;
    let extra = u64::try_from(extra).map_err(|_| past())?;
    u64::from(ticks)
        .checked_add(DRAINS_BEYOND_TICKS)
        .and_then(|drains| drains.checked_mul(capacity))
        .and_then(|events| events.checked_mul(LINES_AN_EVENT))
        .and_then(|lines| lines.checked_add(extra))
        .ok_or_else(past)
}

/// Refuse an object holding a key this build does not write.
fn only_keys(value: &Json, keys: &[&str]) -> Result<(), Error> {
    let Json::Object(entries) = value else {
        return Err(damaged("an entry is not an object"));
    };
    match entries
        .iter()
        .find(|(key, _)| !keys.contains(&key.as_str()))
    {
        Some((key, _)) => Err(damaged(said!(
            "it holds `{}`, which this build does not write",
            pharmakos_proto::json::grammar::quoted(key)
        ))),
        None => Ok(()),
    }
}

fn member<'a>(value: &'a Json, key: &str) -> Result<&'a Json, Error> {
    value.get(key).ok_or_else(|| {
        damaged(said!(
            "it has no `{}`",
            pharmakos_proto::json::grammar::quoted(key)
        ))
    })
}

fn string_at<'a>(value: &'a Json, key: &str) -> Result<&'a str, Error> {
    match member(value, key)? {
        Json::String(words) => Ok(words.as_str()),
        _ => Err(damaged(said!(
            "`{}` is not a string",
            pharmakos_proto::json::grammar::quoted(key)
        ))),
    }
}

fn array_at<'a>(value: &'a Json, key: &str) -> Result<&'a [Json], Error> {
    match member(value, key)? {
        Json::Array(items) => Ok(items.as_slice()),
        _ => Err(damaged(said!(
            "`{}` is not an array",
            pharmakos_proto::json::grammar::quoted(key)
        ))),
    }
}

/// A whole number in the save's spelling: decimal digits, a minus sign for a
/// negative one, no leading zero, nothing else.
fn integer(value: &Json, key: &str) -> Result<i128, Error> {
    let refused = || {
        damaged(said!(
            "`{}` is not a whole number",
            pharmakos_proto::json::grammar::quoted(key)
        ))
    };
    let Json::Number(lexeme) = value else {
        return Err(refused());
    };
    let digits = match lexeme.strip_prefix('-') {
        Some(magnitude) => magnitude,
        None => lexeme,
    };
    if digits.is_empty()
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
        || (digits.len() > 1 && digits.starts_with('0'))
        || digits.len() > 20
    {
        return Err(refused());
    }
    lexeme.parse::<i128>().map_err(|_| refused())
}

fn fits<T: TryFrom<i128>>(value: &Json, key: &str) -> Result<T, Error> {
    T::try_from(integer(value, key)?).map_err(|_| {
        damaged(said!(
            "`{}` does not fit",
            pharmakos_proto::json::grammar::quoted(key)
        ))
    })
}

fn u32_of(value: &Json, key: &str) -> Result<u32, Error> {
    fits(value, key)
}

fn u64_of(value: &Json, key: &str) -> Result<u64, Error> {
    fits(value, key)
}

fn i32_of(value: &Json, key: &str) -> Result<i32, Error> {
    fits(value, key)
}

fn i64_of(value: &Json, key: &str) -> Result<i64, Error> {
    fits(value, key)
}

fn seat_of(value: &Json) -> Result<SeatId, Error> {
    Ok(SeatId::new(fits::<u8>(value, "seat")?))
}

#[cfg(test)]
mod tests {
    use crate::error::Code;
    use crate::fog::FogPolicy;
    use crate::surface::Surface;
    use pharmakos_sim::math::quantity::Damage;
    use pharmakos_sim::rules::RulesTable;
    use pharmakos_sim::runner::MatchSettings;
    use pharmakos_sim::tables::{SeatId, UnitId};
    use pharmakos_sim::world::{DamageOrder, DamageTarget, WorldConfig};

    /// A two-seat match of one one-second round, hosted, in its Lull.
    fn hosted() -> Surface {
        let rules = || {
            RulesTable::load(
                &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("..")
                    .join("..")
                    .join("rules")
                    .join("rules.v1.json"),
            )
            .expect("the shipped rules table")
        };
        let seed = 0x0000_0000_ca5c_aded;
        let mut surface = Surface::new(
            "m-opsave-unsaved",
            seed,
            rules(),
            FogPolicy::fogged(),
            &[SeatId::new(0), SeatId::new(1)],
        )
        .expect("a surface");
        let host = crate::host::Host::open(
            &WorldConfig {
                match_seed: seed,
                seats: 2,
                rules: rules(),
                match_settings: MatchSettings {
                    segment_lengths_ms: vec![1_000],
                    round_limit: 1,
                    first_round: None,
                },
            },
            None,
        )
        .expect("a match");
        surface.attach(host).expect("attached");
        surface.open_lull().expect("the opening Lull");
        surface
    }

    /// A match's end whose save cannot be built is not an audit line alone:
    /// the refusal is typed, returned, and left where the host loop stops on
    /// it (`Persistence::unsaved`), so no `sealed` save of the final Push is
    /// left to be resumed as live without the host saying so. Here a host
    /// order waits for a tick, so the match cannot be saved.
    #[test]
    fn an_end_that_cannot_be_saved_is_refused_and_carried_to_the_host_loop() {
        let mut surface = hosted();
        surface
            .host_mut()
            .expect("a match")
            .file_damage(DamageOrder {
                target: DamageTarget::Unit(UnitId::new(0)),
                amount: Damage::new(1).expect("a positive amount"),
                by: SeatId::NEUTRAL,
                source: None,
            })
            .expect("an order filed");
        let error = surface.persist_end().expect_err("an order waits");
        assert_eq!(error.code(), Code::Internal);
        assert!(
            error
                .message()
                .starts_with("the `ended` save of round 1 could not be built ("),
            "{}",
            error.message()
        );
        let pending = surface.take_persistence();
        assert_eq!(pending.unsaved, Some(error));
        assert!(pending.save.is_none());
        assert!(!surface.end_saved, "nothing was saved");
    }

    /// The end a tick reports is saved at that tick (`Surface::after_tick`),
    /// and a save that cannot be built there is the step's own refusal as
    /// well as the host loop's: a caller with no loop behind it (`gamectl
    /// scenario run`, a test) is told, and nothing is swallowed (mutant N4b).
    #[test]
    fn a_tick_that_ends_the_match_unsaved_is_refused() {
        let mut surface = hosted();
        surface
            .host_mut()
            .expect("a match")
            .file_damage(DamageOrder {
                target: DamageTarget::Unit(UnitId::new(0)),
                amount: Damage::new(1).expect("a positive amount"),
                by: SeatId::NEUTRAL,
                source: None,
            })
            .expect("an order filed");
        let tick = surface.host().expect("a match").runner().tick();
        let report = pharmakos_sim::runner::TickReport {
            tick,
            hash: 0,
            phase: pharmakos_sim::runner::MatchPhase::Recap,
            segment_ended: true,
            match_ended: true,
        };
        let error = surface
            .after_tick(Some(report))
            .expect_err("the end could not be saved");
        assert_eq!(error.code(), Code::Internal);
        assert_eq!(surface.take_persistence().unsaved, Some(error));
    }

    /// The recap's close tripwire (fix pass 3, item 10): a match that has
    /// ended with no `ended` save written is a typed refusal, carried to the
    /// host loop, never silence; with the save written, it passes.
    #[test]
    fn an_end_with_no_ended_save_at_the_recaps_close_is_refused() {
        let mut surface = hosted();
        let error = surface
            .ended_unsaved_tripwire()
            .expect_err("no ended save was written");
        assert_eq!(error.code(), Code::Internal);
        assert!(
            error.message().contains("no `ended` save was written"),
            "{}",
            error.message()
        );
        assert_eq!(surface.take_persistence().unsaved, Some(error));
        surface.end_saved = true;
        surface
            .ended_unsaved_tripwire()
            .expect("an end that was saved passes");
    }

    /// Decisions-log item 279: a version-7 feed line names its place, a
    /// private line's as told and every other line's as `null`, and reads
    /// back as it was; a version-6 line names none, writes none and reads
    /// back with none; and neither version reads the other's shape.
    #[test]
    fn a_lines_place_round_trips_and_version_6_holds_none() {
        use super::{SavedFeed, parse_feed, render_feed};
        use crate::feed::{Event, Kind, Witnesses};
        use crate::fog::Audience;
        use pharmakos_proto::gp::v1::Voxel;
        use pharmakos_proto::json::Json;
        use pharmakos_sim::math::quantity::Ms;
        let line = |kind: &str, audience: Audience, place: Option<Voxel>| {
            (
                Event {
                    at_ms: Ms::new(50),
                    kind: Kind::new(kind).expect("a kind"),
                    text: String::from("t"),
                    audience,
                    memo: None,
                    place,
                    seen_ms: None,
                    brought_to: None,
                    caption: None,
                    out_of_touch: false,
                },
                Witnesses::NONE,
            )
        };
        let feed = |placed: bool| SavedFeed {
            round: 1,
            segment: 1,
            anchor: pharmakos_sim::math::quantity::Tick::new(0),
            lines: vec![
                line(
                    "fired_on_card",
                    Audience::Private(SeatId::new(0)),
                    placed.then_some(Voxel { x: 4, y: -5, z: 6 }),
                ),
                line("killing_shot", Audience::Private(SeatId::new(0)), None),
                line("match_started", Audience::Public, None),
            ],
            dropped_since: 0,
        };
        let now = crate::save::SAVE_FORMAT_VERSION;
        let before = crate::save::PLACE_ABSENT;
        let rendered = render_feed(&feed(true), now);
        let places = |value: &Json| -> Vec<Option<Json>> {
            match value.get("lines") {
                Some(Json::Array(lines)) => lines
                    .iter()
                    .map(|line| line.get("place").cloned())
                    .collect(),
                _ => panic!("lines"),
            }
        };
        let coordinates = |x: i32, y: i32, z: i32| {
            Json::Array(vec![super::signed(x), super::signed(y), super::signed(z)])
        };
        assert_eq!(
            places(&rendered),
            vec![
                Some(coordinates(4, -5, 6)),
                Some(Json::Null),
                Some(Json::Null)
            ]
        );
        assert_eq!(
            parse_feed(&rendered, now).expect("it reads back"),
            feed(true)
        );

        let old = render_feed(&feed(false), before);
        assert_eq!(places(&old), vec![None, None, None]);
        assert_eq!(
            parse_feed(&old, before).expect("version 6 reads"),
            feed(false)
        );
        assert_eq!(
            parse_feed(&old, now)
                .expect_err("version 7 needs the member")
                .code(),
            Code::InvalidArgument
        );
        assert_eq!(
            parse_feed(&rendered, before)
                .expect_err("version 6 never wrote it")
                .code(),
            Code::InvalidArgument
        );
        // A place that is not three coordinates is refused.
        let text = pharmakos_proto::json::write(&rendered);
        let start = text.find("\"place\": [").expect("a place");
        let end = start + text[start..].find(']').expect("its end") + 1;
        let bad = pharmakos_proto::json::read(&format!(
            "{}\"place\": [4, -5]{}",
            &text[..start],
            &text[end..]
        ))
        .expect("json");
        assert_eq!(
            parse_feed(&bad, now).expect_err("two coordinates").code(),
            Code::InvalidArgument
        );
    }

    /// M7's `sense2`: under format version 16 each line of the feed keeps when
    /// what it tells was seen, or `null`; a version-15 line holds none, read as
    /// `None`, and neither version reads the other's shape.
    #[test]
    fn a_lines_seen_time_is_kept_from_version_16() {
        use super::{SavedFeed, parse_feed, render_feed};
        use crate::feed::{Event, Kind, Witnesses};
        use crate::fog::Audience;
        use pharmakos_proto::json::Json;
        use pharmakos_sim::math::quantity::Ms;
        let now = crate::save::SAVE_FORMAT_VERSION;
        let before = crate::save::SEEN_ABSENT;

        let feed = |seen: Option<i32>| SavedFeed {
            round: 1,
            segment: 1,
            anchor: pharmakos_sim::math::quantity::Tick::new(40),
            lines: [seen, None]
                .into_iter()
                .map(|seen| {
                    let line = Event {
                        at_ms: Ms::new(50),
                        kind: Kind::new("enemy_beacon_found").expect("a kind"),
                        text: String::from("t"),
                        audience: Audience::Private(SeatId::new(0)),
                        memo: None,
                        place: None,
                        seen_ms: seen.map(Ms::new),
                        brought_to: None,
                        caption: None,
                        out_of_touch: false,
                    };
                    (line, Witnesses::NONE)
                })
                .collect(),
            dropped_since: 0,
        };
        let rendered = render_feed(&feed(Some(-100)), now);
        let Some(Json::Array(lines)) = rendered.get("lines") else {
            panic!("lines");
        };
        assert_eq!(
            lines
                .iter()
                .map(|line| line.get("seen_ms").cloned())
                .collect::<Vec<_>>(),
            [Some(super::signed(-100)), Some(Json::Null)]
        );
        assert_eq!(
            parse_feed(&rendered, now).expect("it reads back"),
            feed(Some(-100))
        );
        let old = render_feed(&feed(None), before);
        assert_eq!(
            parse_feed(&old, before).expect("version 15 reads"),
            feed(None)
        );
        refused(parse_feed(&old, now).map(drop), "version 16 needs it");
        refused(parse_feed(&rendered, before).map(drop), "15 never wrote it");
    }

    /// The widest late report, as a save holds it, fits the room
    /// `Save::max_bytes` counts for one.
    #[test]
    fn a_late_report_fits_its_room_in_a_save() {
        use super::{LateReport, Reported, render_reports};
        use pharmakos_proto::json::{Json, write};
        use pharmakos_sim::math::quantity::Ms;
        // As deep as a save holds it: in the save, its last Push, the record
        // and the record's list.
        let size = |rows: &[LateReport]| {
            let mut nested = render_reports(rows);
            for name in ["reports", "recap", "last_push"] {
                nested = Json::Object(vec![(String::from(name), nested)]);
            }
            write(&nested).len()
        };
        for what in [
            Reported::Found(Some([i32::MIN; 3])),
            Reported::Refreshed(core::num::NonZeroU32::MAX),
        ] {
            let row = LateReport {
                seat: SeatId::new(u8::MAX),
                told_ms: Ms::new(i32::MIN),
                seen_ms: Ms::new(i32::MIN),
                what,
            };
            let took = size(&[row, row]).checked_sub(size(&[row])).expect("a row");
            assert!(
                took <= super::LATE_REPORT_BYTES,
                "{took} bytes for {what:?}"
            );
        }
    }

    /// And its record keeps each report told late, in the text this test pins;
    /// a version-15 record holds none, read as `None`, and neither version
    /// reads the other's shape; a row of an unknown kind, with a stray member,
    /// with no seen time or a refresh of nothing is damaged.
    #[test]
    fn the_late_reports_are_kept_from_version_16() {
        use super::{LateReport, Reported, parse_facts, render_facts};
        use pharmakos_proto::json::Json;
        use pharmakos_sim::math::quantity::Ms;
        let now = crate::save::SAVE_FORMAT_VERSION;
        let before = crate::save::SEEN_ABSENT;
        let (_, base) = facts_with_sentry_fire();
        let base = super::RecapFacts {
            blast_own: Some(Vec::new()),
            ..base
        };
        let report = |told: i32, seen: i32, what: Reported| LateReport {
            seat: SeatId::new(0),
            told_ms: Ms::new(told),
            seen_ms: Ms::new(seen),
            what,
        };
        let looks = core::num::NonZeroU32::new(3).expect("three");
        let facts = super::RecapFacts {
            reports: Some(vec![
                report(50, -100, Reported::Found(Some([4, -5, 6]))),
                report(50, 0, Reported::Found(None)),
                report(100, 50, Reported::Refreshed(looks)),
            ]),
            ..base.clone()
        };
        let rendered = render_facts(&facts, now);
        assert_eq!(parse_facts(&rendered, now).expect("it reads back"), facts);
        let compact = pharmakos_proto::json::write(rendered.get("reports").expect("a member"))
            .split_whitespace()
            .collect::<String>();
        assert_eq!(
            compact,
            concat!(
                r#"[{"kind":"found","seat":0,"told_ms":50,"seen_ms":-100,"at":[4,-5,6]},"#,
                r#"{"kind":"found","seat":0,"told_ms":50,"seen_ms":0,"at":null},"#,
                r#"{"kind":"refreshed","seat":0,"told_ms":100,"seen_ms":50,"looks":3}]"#,
            )
        );
        let none = render_facts(&base, now);
        assert_eq!(none.get("reports"), Some(&Json::Null));
        assert_eq!(parse_facts(&none, now).expect("null reads"), base);
        let fifteenth = render_facts(&base, before);
        assert!(fifteenth.get("reports").is_none());
        assert_eq!(parse_facts(&fifteenth, before).expect("15 reads"), base);
        refused(parse_facts(&fifteenth, now).map(drop), "16 requires it");
        refused(parse_facts(&rendered, before).map(drop), "15 wrote none");
        for (from, to, why) in [
            ("\"kind\": \"found\"", "\"kind\": \"spare\"", "a kind"),
            ("\"looks\": 3", "\"looks\": 0", "a refresh of nothing"),
            (
                "\"looks\": 3",
                "\"looks\": 3, \"at\": null",
                "a stray member",
            ),
            ("\"seen_ms\": -100", "\"seen_ms\": null", "no seen time"),
        ] {
            let text = pharmakos_proto::json::write(&rendered);
            assert!(text.contains(from), "{why}: the text holds {from}");
            let damaged =
                pharmakos_proto::json::read(&text.replacen(from, to, 1)).expect("still JSON");
            refused(parse_facts(&damaged, now).map(drop), why);
        }
    }

    /// A record with no feed beside it says itself how long its segment ran,
    /// and one longer than the world has stood is damaged: when its reports
    /// were seen could not be held to a match that began after them.
    #[test]
    fn a_record_of_a_segment_longer_than_the_match_is_refused() {
        use super::{LateReport, Reported, Tick, check_reports};
        use pharmakos_sim::math::quantity::Ms;
        let row = LateReport {
            seat: SeatId::new(0),
            told_ms: Ms::new(100),
            seen_ms: Ms::new(50),
            what: Reported::Found(None),
        };
        let held = |ticks| check_reports(&[row], &[SeatId::new(0)], 10, ticks, Tick::new(200));
        held(200).expect("a segment as long as the match");
        let error = held(201).expect_err("a tick longer");
        assert_eq!(error.code(), Code::InvalidArgument);
        assert!(
            error.message().contains("ran longer than the match"),
            "{}",
            error.message()
        );
    }

    /// A shape refused as a damaged file.
    fn refused(outcome: Result<(), crate::error::Error>, why: &str) {
        assert_eq!(
            outcome.expect_err(why).code(),
            Code::InvalidArgument,
            "{why}"
        );
    }

    /// A row of the recap's Sentry fire.
    fn fire(seat: u8, at: [i32; 3], card: u8, own: u32, other: u32) -> super::SentryFire {
        super::SentryFire {
            seat: SeatId::new(seat),
            at,
            machine: super::SENTRY,
            card,
            reading: pharmakos_sim::rote::Reading::MotionInArc.id(),
            own,
            other,
        }
    }

    /// Four rows of Sentry fire as the live gateway builds them, nine openings
    /// in all, and a record that holds them.
    fn facts_with_sentry_fire() -> (Vec<super::SentryFire>, super::RecapFacts) {
        let rows = vec![
            fire(0, [-3, 9, 7], 1, 2, 0),
            fire(0, [20, 5, 7], 1, 1, 4),
            fire(0, [20, 5, 7], 2, 0, 1),
            fire(1, [3, 9, 7], 8, 1, 0),
        ];
        let facts = super::RecapFacts {
            round: 1,
            ticks: 200,
            settled: Vec::new(),
            dark: Vec::new(),
            held: Vec::new(),
            failures: Vec::new(),
            dropped: 0,
            tallies: Vec::new(),
            sentry_fire: Some(rows.clone()),
            blast_own: None,
            ward_drops: None,
            study: None,
            tampering: None,
            reports: None,
        };
        (rows, facts)
    }

    /// Decisions-log item 333: from format version 14 each dark row carries
    /// its seat's headroom, `null` for one carried from an older save; a
    /// version-13 row holds none (read as `None`), and neither version reads
    /// the other's shape; a seat listed dark with no dark beacon is refused.
    #[test]
    fn the_dark_beacons_headroom_is_kept_from_version_14() {
        use super::{Tick, check_facts, parse_facts, render_facts};
        use crate::surface::DarkAtEnd;
        use pharmakos_proto::json::Json;
        use pharmakos_sim::math::quantity::Kw;
        let (_, sentries) = facts_with_sentry_fire();
        let base = super::RecapFacts {
            sentry_fire: None,
            ward_drops: Some(Vec::new()),
            ..sentries
        };
        let dark = |ordinals: Vec<u32>, headroom: Option<i32>| DarkAtEnd {
            seat: SeatId::new(0),
            ordinals,
            shed: Kw::new(-1),
            headroom: headroom.map(Kw::new),
        };
        let facts = super::RecapFacts {
            dark: vec![dark(vec![1, 5], Some(0))],
            ..base.clone()
        };
        let now = crate::save::SAVE_FORMAT_VERSION;
        let before = crate::save::HEADROOM_ABSENT;
        let compact = |value: &Json| {
            pharmakos_proto::json::write(value)
                .split_whitespace()
                .collect::<String>()
        };
        let row = |rendered: &Json| match rendered.get("dark") {
            Some(Json::Array(rows)) => rows.iter().map(compact).collect::<Vec<String>>(),
            other => panic!("dark is a list: {other:?}"),
        };
        let rendered = render_facts(&facts, now);
        assert_eq!(
            row(&rendered),
            [r#"{"seat":0,"ordinals":[1,5],"shed_kw":-1,"headroom_kw":0}"#]
        );
        assert_eq!(parse_facts(&rendered, now).expect("it reads back"), facts);
        // A record carried from an older save writes `null` and reads it so.
        let carried = super::RecapFacts {
            dark: vec![dark(vec![1, 5], None)],
            ..base.clone()
        };
        let unkept = render_facts(&carried, now);
        assert_eq!(
            row(&unkept),
            [r#"{"seat":0,"ordinals":[1,5],"shed_kw":-1,"headroom_kw":null}"#]
        );
        assert_eq!(parse_facts(&unkept, now).expect("null reads"), carried);
        // Version 13's shape: no member, read back with the headroom absent.
        let thirteenth = render_facts(&carried, before);
        assert_eq!(
            row(&thirteenth),
            [r#"{"seat":0,"ordinals":[1,5],"shed_kw":-1}"#]
        );
        assert_eq!(
            parse_facts(&thirteenth, before).expect("version 13 reads"),
            carried
        );
        for (text, version, why) in [
            (&thirteenth, now, "version 14 requires the member"),
            (&rendered, before, "version 13 never wrote it"),
        ] {
            assert_eq!(
                parse_facts(text, version).expect_err(why).code(),
                Code::InvalidArgument,
                "{why}"
            );
        }
        // A seat listed dark with no dark beacon is no record a match makes.
        let seats = [SeatId::new(0)];
        let with = |ordinals: Vec<u32>| super::RecapFacts {
            dark: vec![dark(ordinals, Some(0))],
            held: vec![(SeatId::new(0), None)],
            tallies: vec![(SeatId::new(0), pharmakos_sim::tables::Tally::default())],
            ..base.clone()
        };
        assert!(check_facts(&with(vec![5]), 2, None, Tick::new(200), 200, &seats, 16).is_ok());
        let refused = check_facts(&with(Vec::new()), 2, None, Tick::new(200), 200, &seats, 16)
            .expect_err("an empty list of dark beacons");
        assert_eq!(refused.code(), Code::InvalidArgument);
        assert!(
            refused.message().contains("dark beacons of seat 0"),
            "{}",
            refused.message()
        );
    }

    /// M4's surety: under format version 12 the record's dropped wards go
    /// through the codec as they are, in the text this test pins; a
    /// version-11 record holds none (the list absent), and neither version
    /// reads the other's shape; a list out of order, past the segment, a ward
    /// its own guarantor or of a seat not in the match is refused.
    #[test]
    fn the_dropped_wards_are_kept_from_version_12() {
        use super::{WardDrop, check_ward_drops, parse_facts, render_facts};
        use pharmakos_proto::json::Json;
        let drop = |seat: u8, after: u32, ward: u32, guarantor: u32, fell: bool| WardDrop {
            seat: SeatId::new(seat),
            after,
            ward,
            guarantor,
            fell,
        };
        let (_, sentries) = facts_with_sentry_fire();
        let rows = vec![
            drop(0, 40, 3, 1, true),
            drop(0, 40, 4, 1, true),
            drop(1, 90, 2, 0, false),
        ];
        let facts = super::RecapFacts {
            ward_drops: Some(rows.clone()),
            ..sentries.clone()
        };
        let now = crate::save::SAVE_FORMAT_VERSION;
        let before = crate::save::WARD_DROPS_ABSENT;
        let rendered = render_facts(&facts, now);
        assert_eq!(parse_facts(&rendered, now).expect("it reads back"), facts);
        let compact = |value: &Json| {
            pharmakos_proto::json::write(value)
                .split_whitespace()
                .collect::<String>()
        };
        let listed = match rendered.get("ward_drops") {
            Some(Json::Array(listed)) => listed.iter().map(compact).collect::<Vec<String>>(),
            other => panic!("ward_drops is a list: {other:?}"),
        };
        assert_eq!(
            listed.first().map(String::as_str),
            Some(r#"{"seat":0,"after":40,"ward":3,"guarantor":1,"fell":true}"#)
        );
        // Version 11's shape: no member, read back with the list absent.
        let eleventh = render_facts(&sentries, before);
        assert!(eleventh.get("ward_drops").is_none());
        assert_eq!(
            parse_facts(&eleventh, before).expect("version 11 reads"),
            sentries
        );
        for (text, version, why) in [
            (&eleventh, now, "version 12 requires the member"),
            (&rendered, before, "version 11 never wrote it"),
        ] {
            assert_eq!(
                parse_facts(text, version).expect_err(why).code(),
                Code::InvalidArgument,
                "{why}"
            );
        }
        let seats = [SeatId::new(0), SeatId::new(1)];
        check_ward_drops(&rows, &seats, 10, 200).expect("three drops in order");
        for (bad, why) in [
            (
                vec![drop(0, 90, 3, 1, true), drop(0, 40, 4, 1, true)],
                "out of time order",
            ),
            (
                vec![drop(0, 40, 4, 1, true), drop(0, 40, 3, 1, true)],
                "a tick's wards out of order",
            ),
            (
                vec![drop(0, 40, 3, 1, true), drop(0, 40, 3, 1, true)],
                "a ward twice in a tick",
            ),
            (vec![drop(0, 201, 3, 1, true)], "past the segment"),
            (vec![drop(0, 40, 1, 1, true)], "its own guarantor"),
            (vec![drop(5, 40, 3, 1, true)], "a seat not in the match"),
        ] {
            assert!(check_ward_drops(&bad, &seats, 10, 200).is_err(), "{why}");
        }
        assert!(
            check_ward_drops(&rows, &seats, 2, 200).is_err(),
            "more drops than the segment's lines"
        );
    }

    /// The study rows the two study tests read: every kind of row, a fallen
    /// Stake's included, of two seats.
    fn study_rows() -> Vec<super::StudyNote> {
        use super::StudyNote;
        use pharmakos_sim::study::Line;
        let seat = SeatId::new(0);
        vec![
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
                stake: Some(2),
                passed: 3,
                kept: 2,
            },
            StudyNote::Countersigned {
                seat,
                stake: Some(0),
                proof: 120,
            },
            StudyNote::BenchLost {
                seat: SeatId::new(1),
                stake: None,
                line: Line::Kin,
                times: 2,
                loose: 45,
            },
        ]
    }

    /// M5's `study4`: under format version 13 the record's study rows go
    /// through the codec as they are, every kind of row, a fallen Stake's
    /// included, in the text this test pins; a version-12 record holds none
    /// (the list absent), and neither version reads the other's shape; a row
    /// of an unknown kind, or with a stray member, is damaged.
    #[test]
    fn the_study_is_kept_from_version_13() {
        use super::{parse_facts, render_facts};
        use pharmakos_proto::json::Json;
        let (_, sentries) = facts_with_sentry_fire();
        let base = super::RecapFacts {
            ward_drops: Some(Vec::new()),
            ..sentries
        };
        let rows = study_rows();
        let facts = super::RecapFacts {
            study: Some(rows.clone()),
            ..base.clone()
        };
        let now = crate::save::SAVE_FORMAT_VERSION;
        let before = crate::save::STUDY_ABSENT;
        let rendered = render_facts(&facts, now);
        assert_eq!(parse_facts(&rendered, now).expect("it reads back"), facts);
        let compact = |value: &Json| {
            pharmakos_proto::json::write(value)
                .split_whitespace()
                .collect::<String>()
        };
        let listed = match rendered.get("study") {
            Some(Json::Array(listed)) => listed.iter().map(compact).collect::<Vec<String>>(),
            other => panic!("study is a list: {other:?}"),
        };
        assert_eq!(
            listed,
            [
                r#"{"kind":"entered","seat":0,"line":1,"proof":1200,"steps":1}"#,
                r#"{"kind":"clean_book","seat":0,"stake":0,"proof":300}"#,
                r#"{"kind":"challenges","seat":0,"stake":2,"passed":3,"kept":2}"#,
                r#"{"kind":"countersigned","seat":0,"stake":0,"proof":120}"#,
                r#"{"kind":"bench_lost","seat":1,"stake":null,"line":2,"times":2,"loose":45}"#,
            ]
        );
        // A record that holds none writes `null` and reads it back so.
        let none = render_facts(&base, now);
        assert_eq!(none.get("study"), Some(&Json::Null));
        assert_eq!(parse_facts(&none, now).expect("null reads"), base);
        // Version 12's shape: no member, read back with the list absent.
        let twelfth = render_facts(&base, before);
        assert!(twelfth.get("study").is_none());
        assert_eq!(
            parse_facts(&twelfth, before).expect("version 12 reads"),
            base
        );
        for (text, version, why) in [
            (&twelfth, now, "version 13 requires the member"),
            (&rendered, before, "version 12 never wrote it"),
        ] {
            assert_eq!(
                parse_facts(text, version).expect_err(why).code(),
                Code::InvalidArgument,
                "{why}"
            );
        }
        // An unknown kind of row, or a known kind with a stray member, is
        // damaged, never skipped.
        for (from, to, why) in [
            (
                "\"kind\": \"clean_book\"",
                "\"kind\": \"spare\"",
                "an unknown kind",
            ),
            ("\"kept\": 2", "\"kept\": 2, \"spare\": 1", "a stray member"),
        ] {
            let text = pharmakos_proto::json::write(&rendered);
            assert!(text.contains(from), "{why}: the text holds {from}");
            let damaged =
                pharmakos_proto::json::read(&text.replacen(from, to, 1)).expect("still JSON");
            assert_eq!(
                parse_facts(&damaged, now).expect_err(why).code(),
                Code::InvalidArgument,
                "{why}"
            );
        }
    }

    /// M5's `study4`: the record's study rows are refused as damaged when a
    /// row is of a seat not in the match, a Stake's challenges are on two
    /// rows, more were kept than passed or none passed, a line is granted
    /// more steps than it has, or there are more rows than the segment can
    /// report.
    #[test]
    fn a_damaged_study_record_is_refused() {
        use super::{StudyNote, check_study};
        use pharmakos_sim::study::Line;
        let seat = SeatId::new(0);
        let rows = study_rows();
        let seats = [SeatId::new(0), SeatId::new(1)];
        check_study(&rows, &seats, 10).expect("five rows of two seats");
        let challenges = |stake: Option<u32>, passed: u32, kept: u32| StudyNote::Challenges {
            seat,
            stake,
            passed,
            kept,
        };
        let entered = |line: Line| StudyNote::Entered {
            seat,
            line,
            proof: 1,
            steps: 0,
        };
        let book = |stake: Option<u32>| StudyNote::CleanBook {
            seat,
            stake,
            proof: 1,
        };
        let signed = |stake: Option<u32>| StudyNote::Countersigned {
            seat,
            stake,
            proof: 1,
        };
        let closed = |stake: Option<u32>, times: u32| StudyNote::BenchLost {
            seat,
            stake,
            line: Line::Kin,
            times,
            loose: 1,
        };
        for (bad, why) in [
            (
                vec![StudyNote::CleanBook {
                    seat: SeatId::new(5),
                    stake: Some(0),
                    proof: 1,
                }],
                "a seat not in the match",
            ),
            (
                vec![challenges(Some(2), 1, 0), challenges(Some(2), 1, 1)],
                "a Stake's challenges on two rows",
            ),
            (vec![challenges(None, 2, 3)], "more kept than passed"),
            (vec![challenges(None, 0, 0)], "none passed"),
            (
                vec![StudyNote::Entered {
                    seat,
                    line: Line::Judgement,
                    proof: 1,
                    steps: u8::MAX,
                }],
                "more steps than the line has",
            ),
            (
                vec![entered(Line::Kin), entered(Line::Kin)],
                "a line entered twice",
            ),
            (
                vec![book(Some(4)), book(Some(4))],
                "a Stake's clean book twice",
            ),
            (
                vec![signed(Some(4)), signed(Some(4))],
                "a Stake countersigned twice",
            ),
            (
                vec![closed(Some(4), 1), closed(Some(4), 1)],
                "a Stake's bench on a line on two rows",
            ),
            (vec![closed(None, 0)], "a bench closed no times"),
        ] {
            assert!(check_study(&bad, &seats, 10).is_err(), "{why}");
        }
        // A fallen Stake is not named, so two of its books or countersigns
        // are not counted as one Stake's twice.
        check_study(
            &[book(None), book(None), signed(None), signed(None)],
            &seats,
            10,
        )
        .expect("unnamed Stakes");
        check_study(
            &[
                entered(Line::Kin),
                entered(Line::Judgement),
                closed(Some(4), 3),
            ],
            &seats,
            10,
        )
        .expect("one row each");
        assert!(
            check_study(&rows, &seats, 4).is_err(),
            "more rows than the segment can report"
        );
    }

    /// Every kind of tampering row, of two seats, and two Stakes in doubt.
    fn tampering() -> super::Tampering {
        use super::{TamperNote, TamperTold, Tampering};
        use pharmakos_sim::tables::StructureKind;
        use pharmakos_sim::tamper::{Broken, BrokenBy, Mark, ScanFound, Stripped};
        let [ours, theirs] = [0, 1].map(SeatId::new);
        let note = |seat, after, stake, told| TamperNote {
            seat,
            after,
            stake,
            at: [12, 8, -1],
            told,
        };
        Tampering {
            notes: vec![
                note(ours, 5, Some(1), TamperTold::Done(Stripped::Stake)),
                note(
                    ours,
                    6,
                    Some(1),
                    TamperTold::Broken(Broken {
                        left: 40,
                        by: Some(BrokenBy::OutOfReach),
                    }),
                ),
                note(
                    theirs,
                    6,
                    None,
                    TamperTold::Marked(Mark::HandSeen {
                        by: ours,
                        machine: Some(StructureKind::Sentry),
                    }),
                ),
                note(
                    theirs,
                    9,
                    Some(0),
                    TamperTold::Scanned(ScanFound {
                        sentries: 1,
                        doubt: true,
                        ..ScanFound::default()
                    }),
                ),
            ],
            doubt: vec![(ours, 3), (theirs, 0)],
        }
    }

    /// M6's `tamp4a`: under format version 15 the record's tampering goes
    /// through the codec as it is, in the text this test pins; a version-14
    /// record holds none (`None`), and neither version reads the other's
    /// shape; a row of an unknown kind, with a value the sim's reader of that
    /// kind refuses, or with a stray member is damaged, never skipped.
    #[test]
    fn the_seats_tampering_is_kept_from_version_15() {
        use super::{parse_facts, render_facts};
        use pharmakos_proto::json::Json;
        let (_, base) = facts_with_sentry_fire();
        let base = super::RecapFacts {
            blast_own: Some(Vec::new()),
            ..base
        };
        let facts = super::RecapFacts {
            tampering: Some(tampering()),
            ..base.clone()
        };
        let now = crate::save::SAVE_FORMAT_VERSION;
        let before = crate::save::TAMPERING_ABSENT;
        let rendered = render_facts(&facts, now);
        assert_eq!(parse_facts(&rendered, now).expect("it reads back"), facts);
        let compact = pharmakos_proto::json::write(rendered.get("tampering").expect("a member"))
            .split_whitespace()
            .collect::<String>();
        assert_eq!(
            compact,
            concat!(
                r#"{"notes":["#,
                r#"{"kind":"done","seat":0,"after":5,"stake":1,"x":12,"y":8,"z":-1,"value":2},"#,
                r#"{"kind":"broken","seat":0,"after":6,"stake":1,"x":12,"y":8,"z":-1,"value":8589934632},"#,
                r#"{"kind":"marked","seat":1,"after":6,"stake":null,"x":12,"y":8,"z":-1,"value":67329},"#,
                r#"{"kind":"scanned","seat":1,"after":9,"stake":0,"x":12,"y":8,"z":-1,"value":562949953421313}"#,
                r#"],"doubt":[{"seat":0,"stake":3},{"seat":1,"stake":0}]}"#,
            )
        );
        // A record that holds none writes `null` and reads it back so.
        let none = render_facts(&base, now);
        assert_eq!(none.get("tampering"), Some(&Json::Null));
        assert_eq!(parse_facts(&none, now).expect("null reads"), base);
        // Version 14's shape: no member, read back with the list absent.
        let fourteenth = render_facts(&base, before);
        assert!(fourteenth.get("tampering").is_none());
        assert_eq!(
            parse_facts(&fourteenth, before).expect("version 14 reads"),
            base
        );
        for (text, version, why) in [
            (&fourteenth, now, "version 15 requires the member"),
            (&rendered, before, "version 14 never wrote it"),
        ] {
            assert_eq!(
                parse_facts(text, version).expect_err(why).code(),
                Code::InvalidArgument,
                "{why}"
            );
        }
        for (from, to, why) in [
            (
                "\"kind\": \"done\"",
                "\"kind\": \"spare\"",
                "an unknown kind",
            ),
            ("\"value\": 2", "\"value\": 0", "a value its reader refuses"),
            (
                "\"value\": 2",
                "\"value\": 2, \"spare\": 1",
                "a stray member",
            ),
        ] {
            let text = pharmakos_proto::json::write(&rendered);
            assert!(text.contains(from), "{why}: the text holds {from}");
            let damaged =
                pharmakos_proto::json::read(&text.replacen(from, to, 1)).expect("still JSON");
            assert_eq!(
                parse_facts(&damaged, now).expect_err(why).code(),
                Code::InvalidArgument,
                "{why}"
            );
        }
    }

    /// M6's `tamp4a`: the record's tampering is refused as damaged when a row
    /// is of a seat not in the match, past the segment or out of the order
    /// told; when the Stakes in doubt are out of order, twice, of a seat not in
    /// the match or more than the world's beacons; or when there are more rows
    /// than the segment can report.
    #[test]
    fn a_damaged_tampering_record_is_refused() {
        use super::{TamperTold, Tampering, check_tampering};
        use pharmakos_sim::tamper::Mark;
        type Damage = fn(&mut Tampering);
        fn hand_of(record: &mut Tampering, by: SeatId) {
            for note in &mut record.notes {
                if let TamperTold::Marked(_) = note.told {
                    note.told = TamperTold::Marked(Mark::HandSeen { by, machine: None });
                }
            }
        }
        let seats = [0, 1].map(SeatId::new);
        let good = tampering();
        let check = |record: &Tampering| check_tampering(record, &seats, 4, 9, 2);
        check(&good).expect("the record as written");
        let edited = |edit: Damage| {
            let mut record = tampering();
            edit(&mut record);
            record
        };
        let cases: [(Damage, &str); 10] = [
            (
                |r| hand_of(r, SeatId::new(2)),
                "a hand seen of no seat of the match",
            ),
            (
                |r| hand_of(r, SeatId::new(1)),
                "a hand seen of the Stake's own seat",
            ),
            (
                |r| {
                    r.notes
                        .iter_mut()
                        .for_each(|note| note.seat = SeatId::new(2));
                },
                "a row of no seat of the match",
            ),
            (
                |r| {
                    r.notes.iter_mut().for_each(|note| note.after += 1);
                },
                "a row past the segment",
            ),
            (|r| r.notes.reverse(), "rows out of the order told"),
            (
                |r| r.notes.extend_from_within(3..),
                "more rows than the segment can report",
            ),
            (|r| r.doubt.reverse(), "Stakes in doubt out of order"),
            (
                |r| r.doubt = vec![(SeatId::new(0), 3); 2],
                "a Stake in doubt twice",
            ),
            (
                |r| r.doubt.push((SeatId::new(1), 1)),
                "more Stakes in doubt than beacons",
            ),
            (
                |r| r.doubt = vec![(SeatId::new(2), 0)],
                "a Stake in doubt of no seat of the match",
            ),
        ];
        for (edit, why) in cases {
            assert_eq!(
                check(&edited(edit)).expect_err(why).code(),
                Code::InvalidArgument,
                "{why}"
            );
        }
    }

    /// M3: under format version 10 each row names its machine, and the
    /// record's own blasts go through the codec as they are, in the text
    /// this test pins; a version-9 record names no machine (each row read
    /// as a Sentry's) and holds no own-blast count, and neither version
    /// reads the other's shape.
    #[test]
    fn every_gun_is_named_and_own_blasts_are_counted_from_version_10() {
        use super::{BlastOwn, parse_facts, render_facts};
        use pharmakos_proto::json::Json;
        use pharmakos_sim::rote::Machine;
        use pharmakos_sim::tables::{Armament, StructureKind};
        let (mut rows, facts) = facts_with_sentry_fire();
        if let Some(row) = rows.get_mut(1) {
            row.machine = Machine::Core.id();
        }
        let blasts = vec![
            BlastOwn {
                seat: SeatId::new(0),
                armament: Armament::Structure(StructureKind::Mortar).id(),
                shells: 2,
                hits: 3,
            },
            BlastOwn {
                seat: SeatId::new(1),
                armament: Armament::Core.id(),
                shells: 1,
                hits: 1,
            },
        ];
        let facts = super::RecapFacts {
            sentry_fire: Some(rows),
            blast_own: Some(blasts),
            ..facts
        };
        let now = crate::save::SAVE_FORMAT_VERSION;
        let before = crate::save::GUN_FIRE_ABSENT;
        let rendered = render_facts(&facts, now);
        assert_eq!(parse_facts(&rendered, now).expect("it reads back"), facts);
        let compact = |value: &Json| {
            pharmakos_proto::json::write(value)
                .split_whitespace()
                .collect::<String>()
        };
        let listed = |member: &str| match rendered.get(member) {
            Some(Json::Array(listed)) => listed.iter().map(compact).collect::<Vec<String>>(),
            other => panic!("{member} is a list: {other:?}"),
        };
        assert_eq!(
            listed("sentry_fire").get(..2),
            Some(
                &[
                    String::from(
                        r#"{"seat":0,"at":[-3,9,7],"machine":7,"card":1,"reading":1,"own":2,"other":0}"#
                    ),
                    String::from(
                        r#"{"seat":0,"at":[20,5,7],"machine":0,"card":1,"reading":1,"own":1,"other":4}"#
                    ),
                ][..]
            )
        );
        assert_eq!(
            listed("blast_own"),
            vec![
                String::from(r#"{"seat":0,"armament":35,"shells":2,"hits":3}"#),
                String::from(r#"{"seat":1,"armament":1,"shells":1,"hits":1}"#),
            ]
        );
        // Version 9's shape: a Sentry's row with no machine and no own-blast
        // member, read back as a Sentry's with the count absent.
        let (_, sentries) = facts_with_sentry_fire();
        let ninth = render_facts(&sentries, before);
        assert!(ninth.get("blast_own").is_none());
        let first = match ninth.get("sentry_fire") {
            Some(Json::Array(listed)) => listed.first().map(compact),
            other => panic!("the count is a list: {other:?}"),
        };
        assert_eq!(
            first.as_deref(),
            Some(r#"{"seat":0,"at":[-3,9,7],"card":1,"reading":1,"own":2,"other":0}"#)
        );
        assert_eq!(
            parse_facts(&ninth, before).expect("version 9 reads"),
            sentries
        );
        // This build writes such a record on as `null`.
        let carried = render_facts(&sentries, now);
        assert_eq!(carried.get("blast_own"), Some(&Json::Null));
        assert_eq!(parse_facts(&carried, now).expect("it reads back"), sentries);
        for (text, version, why) in [
            (
                &ninth,
                now,
                "version 10 requires the member and the machines",
            ),
            (&rendered, before, "version 9 never wrote either"),
        ] {
            assert_eq!(
                parse_facts(text, version).expect_err(why).code(),
                Code::InvalidArgument,
                "{why}"
            );
        }
    }

    /// The own blasts the live gateway could not have built are refused as
    /// damaged: out of order, a row twice, an armament this build does not
    /// name, a shell that hit nothing of the seat's own, a seat outside the
    /// match, and more blasts than the segment has lines.
    #[test]
    fn a_damaged_list_of_own_blasts_is_refused() {
        use super::{BlastOwn, check_blast_own};
        let row = |seat: u8, armament: u8, shells: u32, hits: u32| BlastOwn {
            seat: SeatId::new(seat),
            armament,
            shells,
            hits,
        };
        let seats = [SeatId::new(0), SeatId::new(1)];
        let good = [row(0, 1, 2, 2), row(0, 0x23, 1, 4), row(1, 1, 3, 3)];
        check_blast_own(&good, &seats, 6, 200).expect("six blasts in six lines");
        for (rows, most, why) in [
            (vec![row(1, 1, 1, 1), row(0, 1, 1, 1)], 6, "out of order"),
            (vec![row(0, 1, 1, 1), row(0, 1, 1, 1)], 6, "a row twice"),
            (vec![row(0, 0, 1, 1)], 6, "no armament"),
            (vec![row(0, 1, 2, 1)], 6, "a shell that hit nothing"),
            (vec![row(0, 1, 0, 0)], 6, "no shell"),
            (vec![row(2, 1, 1, 1)], 6, "a seat outside the match"),
            (good.to_vec(), 5, "more blasts than lines"),
        ] {
            assert_eq!(
                check_blast_own(&rows, &seats, most, 200)
                    .expect_err(why)
                    .code(),
                Code::InvalidArgument,
                "{why}"
            );
        }
    }

    /// S4's slice 1: the recap's Sentry fire goes through the save's codec as
    /// it is, in the text this test pins. A version-4 record holds no count:
    /// it has no such member, is read back as not counted, and is written on
    /// by this build as `null`; and neither version reads the other's shape.
    #[test]
    fn the_sentry_fire_round_trips_and_version_4_holds_none() {
        use super::{parse_facts, render_facts};
        use pharmakos_proto::json::Json;
        let (_, facts) = facts_with_sentry_fire();
        let now = crate::save::SAVE_FORMAT_VERSION;
        let before = crate::save::SENTRY_FIRE_ABSENT;
        let rendered = render_facts(&facts, now);
        assert_eq!(parse_facts(&rendered, now).expect("it reads back"), facts);
        // The member's text on a player's disk, row by row.
        let listed = match rendered.get("sentry_fire") {
            Some(Json::Array(listed)) => listed.clone(),
            other => panic!("the count is a list: {other:?}"),
        };
        let compact = |value: &Json| {
            pharmakos_proto::json::write(value)
                .split_whitespace()
                .collect::<String>()
        };
        assert_eq!(
            listed.iter().map(compact).collect::<Vec<String>>(),
            vec![
                r#"{"seat":0,"at":[-3,9,7],"machine":7,"card":1,"reading":1,"own":2,"other":0}"#,
                r#"{"seat":0,"at":[20,5,7],"machine":7,"card":1,"reading":1,"own":1,"other":4}"#,
                r#"{"seat":0,"at":[20,5,7],"machine":7,"card":2,"reading":1,"own":0,"other":1}"#,
                r#"{"seat":1,"at":[3,9,7],"machine":7,"card":8,"reading":1,"own":1,"other":0}"#,
            ]
        );
        // Version 5's rows name no reading (S4's slice 2's member), and
        // read back as motion in the arc, the one reading that build had.
        let fifth = crate::save::FIRST_ROUND_ABSENT;
        let as_fifth = render_facts(&facts, fifth);
        assert_eq!(parse_facts(&as_fifth, fifth).expect("it reads back"), facts);
        let fifth_rows = match as_fifth.get("sentry_fire") {
            Some(Json::Array(listed)) => listed.iter().map(compact).collect::<Vec<String>>(),
            other => panic!("the count is a list: {other:?}"),
        };
        assert_eq!(
            fifth_rows.first().map(String::as_str),
            Some(r#"{"seat":0,"at":[-3,9,7],"card":1,"own":2,"other":0}"#)
        );

        let uncounted = super::RecapFacts {
            sentry_fire: None,
            ..facts.clone()
        };
        // Version 4's shape: the same record with no such member, which is
        // what a record with no count is written as under a version-4 stamp.
        let mut old = as_fifth.clone();
        let Json::Object(members) = &mut old else {
            panic!("the facts are an object");
        };
        members.retain(|(key, _)| key != "sentry_fire");
        assert_eq!(render_facts(&uncounted, before), old);
        // A count is never left out: under a version-4 stamp it is written,
        // and the text is refused below as one version 4 never wrote.
        assert_eq!(render_facts(&facts, before), as_fifth);
        assert_eq!(
            parse_facts(&old, before).expect("version 4 reads"),
            uncounted
        );
        let carried = render_facts(&uncounted, now);
        assert_eq!(carried.get("sentry_fire"), Some(&Json::Null));
        assert_eq!(
            parse_facts(&carried, now).expect("it reads back"),
            uncounted
        );
        for (text, version, why) in [
            (&old, now, "version 5 requires the member"),
            (&rendered, before, "version 4 never wrote the member"),
        ] {
            assert_eq!(
                parse_facts(text, version).expect_err(why).code(),
                Code::InvalidArgument,
                "{why}"
            );
        }
    }

    /// A list of Sentry fire the live gateway could not have built is refused
    /// as damaged, naming the Sentry fire: out of order, a row twice, a card
    /// no rote holds, a row that counts nothing, a seat outside the match,
    /// and more openings than the segment has lines.
    #[test]
    fn a_damaged_list_of_sentry_fire_is_refused() {
        use super::{SentryFire, check_sentry_fire};
        let (rows, _) = facts_with_sentry_fire();
        let seats = [SeatId::new(0), SeatId::new(1)];
        check_sentry_fire(&rows, &seats, 9, 200).expect("nine openings in nine lines");
        let refused = |rows: &[SentryFire], most: u64| {
            let error = check_sentry_fire(rows, &seats, most, 200).expect_err("a damaged list");
            assert_eq!(error.code(), Code::InvalidArgument, "{}", error.message());
            error.message().to_owned()
        };
        assert!(
            refused(&rows, 8).contains("9 gun openings, past the 8"),
            "one opening more than the segment has lines"
        );
        let mut swapped = rows.clone();
        swapped.swap(1, 2);
        let mut twice = rows.clone();
        twice.insert(1, fire(0, [-3, 9, 7], 1, 1, 1));
        for (damaged, why) in [
            (swapped, "out of order"),
            (twice, "a row twice"),
            (vec![fire(0, [1, 1, 1], 0, 1, 0)], "card 0"),
            (vec![fire(0, [1, 1, 1], 9, 1, 0)], "a ninth card"),
            (
                vec![fire(0, [1, 1, 1], 1, 0, 0)],
                "a row that counts nothing",
            ),
            (
                vec![fire(2, [1, 1, 1], 1, 1, 0)],
                "a seat outside the match",
            ),
        ] {
            assert!(
                refused(&damaged, 1_000).contains("its recap's gun fire is not"),
                "{why}"
            );
        }
    }

    /// The codec's own refusals of a row of Sentry fire: a place of two
    /// numbers, and a member this build does not write.
    #[test]
    fn a_damaged_row_of_sentry_fire_is_refused_by_the_codec() {
        use super::{parse_facts, render_facts};
        use pharmakos_proto::json::Json;
        /// One edit of a row's members.
        type RowEdit<'a> = &'a dyn Fn(&mut Vec<(String, Json)>);
        let (_, facts) = facts_with_sentry_fire();
        let now = crate::save::SAVE_FORMAT_VERSION;
        let rendered = render_facts(&facts, now);
        let edited = |edit: RowEdit<'_>| {
            let mut value = rendered.clone();
            let Json::Object(members) = &mut value else {
                panic!("the facts are an object");
            };
            let (_, Json::Array(listed)) = members
                .iter_mut()
                .find(|(key, _)| key == "sentry_fire")
                .expect("the Sentry fire")
            else {
                panic!("the Sentry fire is a list");
            };
            let Some(Json::Object(first)) = listed.first_mut() else {
                panic!("its first row is an object");
            };
            edit(first);
            parse_facts(&value, now).expect_err("a damaged row")
        };
        let short = edited(&|row| {
            for (key, value) in row.iter_mut() {
                if key == "at" {
                    *value = Json::Array(vec![Json::Number(String::from("1")); 2]);
                }
            }
        });
        assert_eq!(short.code(), Code::InvalidArgument);
        assert!(
            short.message().contains("not three whole numbers"),
            "{}",
            short.message()
        );
        let extra = edited(&|row| row.push((String::from("shots"), Json::Null)));
        assert_eq!(extra.code(), Code::InvalidArgument, "{}", extra.message());
    }

    /// A save that holds `u64::MAX` drops since its segment's end restores
    /// (every `u64` is a count the live gateway could have held), and one live
    /// drop after it is the typed `INTERNAL` at its cause, the count left as
    /// it was, never wrapped (fix pass 3, item 12).
    #[test]
    fn a_resumed_count_at_u64_max_and_one_live_drop_is_refused_not_wrapped() {
        let mut surface = hosted();
        let mut last = surface
            .last_push(crate::save::Boundary::Lull)
            .expect("the opening Lull's last Push");
        last.feed
            .as_mut()
            .expect("a Lull carries its feed")
            .dropped_since = u64::MAX;
        surface
            .restore_last_push(crate::save::Boundary::Lull, &last)
            .expect("u64::MAX drops restore");
        assert_eq!(surface.segment_dropped, u64::MAX);
        let error = surface
            .take_drops(
                surface.bus_dropped.saturating_add(1),
                pharmakos_sim::runner::MatchPhase::Lull,
                1,
                false,
            )
            .expect_err("one more drop does not fit");
        assert_eq!(error.code(), Code::Internal);
        assert_eq!(surface.segment_dropped, u64::MAX, "never wrapped");
    }
}
