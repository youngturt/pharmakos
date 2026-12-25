// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `gamectl match tally`: what happened in a match played through the
//! external seat, counted from a replay of its folder (decisions-log item
//! 234).
//!
//! **This is not a seat's command.** A seat is told what the fog lets it see
//! and what its recap says. The tally is for whoever keeps the match's
//! folder, the play harness's runner: it replays the match from every seat's
//! sealed playbooks, with no fog, and counts the lines of the match's feed,
//! by round, seat and kind. A program that plays a seat and runs this has
//! read what its seat is not told, as one that reads the folder has
//! ([`crate::external`], "The folder is not secret").
//!
//! # A count is a claim about a replay that matched
//!
//! The match's folder holds what each seat sealed in each round
//! (`seats/<seat>/sealed/<round>.jsonc`) and the chain each round wrote
//! (`replay/<round>.hashes.txt`). The tally seals those files again, round by
//! round, through `submit_plan`, as a scenario's `sealed` seat does
//! ([`crate::scenario::SeatKind::Sealed`]), and plays the rounds the folder
//! holds a chain for. Each round's chain is then held to the folder's own,
//! byte for byte, **before anything is counted**: a replay that differs is
//! another match (another build, other rules, a file changed since), and its
//! events are nobody's, so the command fails (exit 3) and prints no count.
//!
//! The rules table is this build's (`rules/rules.v1.json` under `--root`),
//! and its hash is held to the one the match's `match.json` records before
//! anything is played: other rules are said as other rules, and not as a
//! seat's file the door refused.
//!
//! The rounds counted are 1, 2, ... up to the first with no chain. A chain
//! for a later round than that is a folder with a round missing, and is
//! refused (exit 2): nothing is counted across a gap.
//!
//! # What it prints
//!
//! One JSON object, [`TALLY_FORMAT`]: the match's values, the rounds
//! replayed, how the match ended when it has, how many events the sim's bus
//! dropped, the seats eliminated, `shots`, what S4's slice 1 asks the play
//! harness to measure ([`shots`]: Sentries built, losses to a seat's own fire
//! by cause, commander deaths to it, each seat's first Sentry and the seat's
//! own drones it destroyed, and Sentry credit against seats that were not
//! attacking), `holdfast`, what S4's slice 2 asks it to measure
//! ([`holdfast`]: the Sentries that ran a Challenge card, the walks and time
//! on site of visits that pressed a vouch, and the rounds each Stake driven
//! stood Unkeyed), `network`, what S4's slice 3 asks it to measure
//! ([`network`]: cable laid with its price and drone time, cuts by cause and
//! the time to re-lay them, the time Stakes on the roll stood out of the
//! network, Stakes never joined, machines quiet on an enemy after a fall,
//! friendly kills after one, and the share of Stakes commissioned), `study`,
//! what M5 asks it to measure ([`study`]: the Proving Houses stood, the algs
//! granted and the round of the first, proof and steps by line, clean books,
//! countersigns, benches lost, challenges passed and own fire), `tampering`,
//! what M6 asks it to measure ([`tampering`]: strips done and broken, marks by
//! cause, and scans with what they mended and the doubts they ended), and
//! `counts`, one line for each round, seat and kind that occurred, with how
//! often.
//!
//! * **`shots` reads the events whole.** The feed carries no value, so the
//!   replay keeps every event the sim's bus reports beside the feed
//!   ([`pharmakos_gateway::surface::Surface::keep_events`]) and `shots`
//!   counts from them, under the same rule as the counts: an event the bus
//!   dropped is in neither, and `events_dropped` says so.
//!
//! * **A count is of feed lines.** The feed is the gateway's, read with no
//!   fog: one line an event, except that a seat's sighting refreshes of one
//!   tick are one line. An event the sim's bus dropped for want of room (it
//!   holds `pharmakos_sim::EVENT_BUS_CAPACITY` a tick) is on no line;
//!   `events_dropped` says how many were, so a count that is short says so.
//! * **The sim's kinds, not the gateway's.** A line is counted when its kind
//!   is one of the sim's ([`EventKind`]). The gateway's own lines
//!   (`safe_playbook_filed`, `ledger_memo`) say how a playbook came to be
//!   sealed; the replay seals the files the match kept, so it does not repeat
//!   a filing, and a count of those lines would be the replay's and not the
//!   match's.
//! * **The seat is the feed's.** For a seat's own events it is that seat.
//!   For an event in the world it is the owner of what the event is about:
//!   `unit_destroyed` under seat 1 is a unit seat 1 lost. The match-wide
//!   kinds (`seat_eliminated`, `final_audit` and `match_ended` among them)
//!   are everybody's on the feed and carry no seat (`"seat": null`), and
//!   neither does an event about something no seat owns; who won and each
//!   seat's audit line are in `ending`.
//! * **Who was eliminated** is `eliminated`, one line a seat with the tick it
//!   was eliminated at (a seat whose Keybearer died, or that lost its last
//!   Stake), in seat order, over the rounds replayed whether or not they
//!   ended the match. It is read from the replayed world's own column, which
//!   the chain the replay matched hashes, and not from a feed line, so a
//!   dropped event cannot shorten it.
//! * **The round** is the one the match was in when the line was read off
//!   the feed ([`crate::scenario::run::Fired::round`]).
//!
//! The folder is left as it was: the command holds its lock while it reads,
//! so no other command changes it meanwhile, and writes nothing else.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::num::NonZeroU32;
use std::path::Path;

use pharmakos_gateway::cache::MatchCache;
use pharmakos_proto::json::{self, Json};
use pharmakos_sim::events::EventKind;
use pharmakos_sim::rules::RulesTable;
use pharmakos_sim::tables::SeatId;

use crate::exit::Failure;
use crate::external::{self, MATCH_ID};
use crate::scenario::nightly::{compact, number, text};
use crate::scenario::run::{self, Eliminated, Ending, Fired};
use crate::scenario::{Home, MAX_SEGMENT_MS, Scenario, Seat, SeatKind, seeds, ticks_of};
use crate::strings;

pub mod holdfast;
pub mod network;
pub mod shots;
pub mod study;
pub mod tampering;

/// The tally's format name: v3 added `holdfast` (decisions-log item 264), v4
/// `network` (item 274), v5 `study` (item 332), and v6 adds `tampering` (item
/// 344).
pub const TALLY_FORMAT: &str = "pharmakos.match-tally.v6";

/// The folder of a match's cache that holds its rounds' chains, and a
/// chain's file name after its round: the gateway's own layout
/// (`MatchCache::write_replay`).
const REPLAY_DIR: &str = "replay";
const REPLAY_SUFFIX: &str = ".hashes.txt";

/// The folder of a seat's directory that holds its sealed playbooks
/// (`MatchCache::write_sealed`).
const SEALED_DIR: &str = "sealed";

/// The match's header in its cache, and the key of the rules hash in it
/// (`pharmakos_gateway::cache::Header`).
const HEADER_FILE: &str = "match.json";
const HEADER_RULES_HASH: &str = "rules_hash";

/// The most of [`HEADER_FILE`] that is read: its fixed fields, a few hundred
/// bytes, and from S4's `seat1` each seat's recorded doctrine (the human
/// seat's from M4's `draft0`)
/// (`pharmakos_gateway::save::DOCTRINE_RECORD_BYTES`) for as many seats as a
/// match may hold; a longer file is not one.
const HEADER_CAP: usize = 64 * 1024 + pharmakos_gateway::save::DOCTRINE_RECORD_BYTES * HEADER_SEATS;

/// The most seats a match holds (`pharmakos_gateway::host::MAX_SEATS`), each
/// of which may record a doctrine in [`HEADER_FILE`]: this module's tests hold
/// the two equal.
const HEADER_SEATS: usize = 3;

/// The longest line of a chain file: a ten-digit tick, a tab, sixteen hex
/// digits and a line ending of two bytes.
const CHAIN_LINE_BYTES: usize = 29;

/// One line of the tally: how often one kind of feed line occurred in one
/// round for one seat.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Count {
    /// The round, counted from 1.
    pub round: u32,
    /// Whose lines, or `None` for the lines that are no one seat's.
    pub seat: Option<u8>,
    /// The event kind's name, as the sim's bus spells it.
    pub event: String,
    /// How many.
    pub times: u64,
}

/// What a replay of a match's folder found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Tally {
    /// The match seed.
    pub seed: u64,
    /// How many seats the match has.
    pub seats: u32,
    /// The seat that was played from outside.
    pub outside_seat: Option<u8>,
    /// The match's round limit.
    pub round_limit: u32,
    /// The rules table the match and the replay ran under.
    pub rules_hash: u64,
    /// The rounds replayed: the ones the folder holds a chain for.
    pub rounds: u32,
    /// How the match ended, when those rounds ended it.
    pub ending: Option<Ending>,
    /// How many events the sim's bus dropped over the replay, which are on
    /// no feed line and so in no count.
    pub events_dropped: u64,
    /// The seats eliminated in those rounds, in seat order.
    pub eliminated: Vec<Eliminated>,
    /// What S4's slice 1 measures ([`shots`]).
    pub shots: shots::Shots,
    /// What S4's slice 2 measures ([`holdfast`]).
    pub holdfast: holdfast::Holdfast,
    /// What S4's slice 3 measures ([`network`]).
    pub network: network::Network,
    /// What M5 measures ([`study`]).
    pub study: study::Study,
    /// What M6 measures ([`tampering`]).
    pub tampering: tampering::Tampering,
    /// The counts, by round, then seat (everybody's last), then kind.
    pub counts: Vec<Count>,
}

/// Replay the match `dir` holds and count what happened in it.
///
/// # Errors
///
/// [`crate::exit::Exit::Input`] for a folder that holds no match of these
/// commands, one another command holds, a match with no round played yet, a
/// folder with a round's chain missing before a later one, and a file that
/// cannot be read; [`crate::exit::Exit::Failed`] for a rules table that is
/// not the match's, a sealed file `submit_plan` refuses and a replay whose
/// chain is not the folder's; [`crate::exit::Exit::Internal`] for what no
/// folder could cause.
pub fn tally(root: &Path, dir: &Path) -> Result<Tally, Failure> {
    // Whole, so the files the replay's runner reads against `--root` are the
    // ones this function reads against the working directory.
    let dir = std::path::absolute(dir).map_err(|error| {
        Failure::input(strings::match_folder(
            &crate::display(dir),
            &error.to_string(),
        ))
    })?;
    let dir = dir.as_path();
    let _held = external::Held::take(dir)?;
    let line = external::kept_line(dir)?;
    let config = &line.config;
    let cache = MatchCache::reopen(dir, MATCH_ID)
        .map_err(|error| Failure::input(strings::match_refused(error.message())))?;

    let (rules_hash, cable) = held_rules(root, cache.directory())?;
    let kept = kept_chains(cache.directory(), config.round_limit)?;
    let rounds = u32::try_from(kept.len())
        .ok()
        .and_then(NonZeroU32::new)
        .ok_or_else(|| {
            Failure::input(strings::tally_no_round(&crate::display(cache.directory())))
        })?;
    let seats = (0..config.seats)
        .map(|seat| {
            let seat = u8::try_from(seat)
                .map_err(|_| Failure::internal("a match of more seats than a u8 names"))?;
            let folder = cache.seat_directory(SeatId::new(seat)).join(SEALED_DIR);
            Ok(Seat {
                seat,
                kind: SeatKind::Sealed(named(&folder)?),
            })
        })
        .collect::<Result<Vec<Seat>, Failure>>()?;
    let scenario = Scenario {
        source: crate::display(dir),
        name: String::from(MATCH_ID),
        summary: String::new(),
        seed: config.seed,
        // Not read by a replay: the runner has one generator.
        generator: String::new(),
        rules: String::from(crate::rules::RULES_PATH),
        round_limit: config.round_limit,
        // The match's own list, as its config line holds it: empty is the
        // rules table's ladder, which is what the match took.
        segment_lengths_ms: config.segment_lengths_ms.clone(),
        // The match's own first-round setting, as its config line holds it.
        first_round: config.first_round_in_play(),
        seats,
        // Not read by a replay either: every round runs the length the
        // match's settings give it.
        segments: Vec::new(),
        assertions: Vec::new(),
        home: Home::Scenario,
    };
    let (played, ending) = run::replay(root, &scenario, rounds)?;
    if let Some((round, line)) = first_difference(&kept, &played.chain, &played.segments)? {
        return Err(Failure::failed(strings::tally_chain_differs(
            &crate::display(dir),
            round,
            line,
        )));
    }
    Ok(Tally {
        seed: config.seed,
        seats: config.seats,
        outside_seat: config.human_seat,
        round_limit: config.round_limit,
        rules_hash,
        rounds: rounds.get(),
        ending,
        events_dropped: played.dropped,
        eliminated: played.eliminated.clone(),
        shots: shots::shots_of(&played.kept, config.seats)?,
        holdfast: holdfast::holdfast_of(&played.kept, config.seats, rounds.get(), played.dropped)?,
        network: network::network_of(
            &played.kept,
            config.seats,
            played.dropped,
            cable,
            ticks_played(&played.segments)?,
        )?,
        study: study::study_of(&played.kept, config.seats, played.dropped)?,
        tampering: tampering::tampering_of(&played.kept, config.seats, played.dropped)?,
        counts: counts_of(&played.events)?,
    })
}

/// A folder's path as the text a `sealed` seat names it by, when that text
/// names the same folder. A path the text does not survive (a name that is
/// not UTF-8, one that holds a backslash where a backslash is a character
/// of a name, a form of path the text does not spell) is refused rather
/// than read as another folder.
fn named(folder: &Path) -> Result<String, Failure> {
    let shown = crate::display(folder);
    if Path::new(&shown) == folder {
        Ok(shown)
    } else {
        Err(Failure::input(strings::tally_folder_unnamed(&shown)))
    }
}

/// This build's rules hash, when it is the one the match's header records.
fn held_rules(
    root: &Path,
    directory: &Path,
) -> Result<(u64, pharmakos_sim::cable::CableRows), Failure> {
    let path = directory.join(HEADER_FILE);
    let unreadable = |why: &str| {
        Failure::input(strings::unreadable(
            "match's header",
            &crate::display(&path),
            why,
        ))
    };
    let header =
        external::read_capped(&path, HEADER_CAP).map_err(|unread| unreadable(&unread.why))?;
    let header = json::read(&header).map_err(|error| unreadable(&error.to_string()))?;
    let Some(Json::String(recorded)) = header.get(HEADER_RULES_HASH) else {
        return Err(unreadable("it records no `rules_hash`"));
    };
    let rules = root.join(crate::rules::RULES_PATH);
    let table = RulesTable::load(&rules).map_err(|error| {
        Failure::input(strings::unreadable(
            "rules table",
            &crate::display(&rules),
            &error.to_string(),
        ))
    })?;
    let hash = table.rules_hash();
    let ours = pharmakos_sim::hex(hash);
    if *recorded == ours {
        Ok((hash, table.cable()))
    } else {
        Err(Failure::failed(strings::tally_rules_differ(
            &crate::display(&rules),
            &ours,
            recorded,
        )))
    }
}

/// The last tick the replay played: every segment's ticks, summed.
///
/// # Errors
///
/// [`Failure::internal`] past a `u32` of ticks, which no match plays.
fn ticks_played(segments: &[u32]) -> Result<u32, Failure> {
    segments.iter().try_fold(0u32, |sum, ticks| {
        sum.checked_add(*ticks)
            .ok_or_else(|| Failure::internal("more ticks than a u32 counts"))
    })
}

/// The chain files of rounds 1, 2, ... of the match under `directory`, up to
/// the first round that has none, each file's text in round order.
///
/// # Errors
///
/// [`crate::exit::Exit::Input`] for a file that cannot be read, and for a
/// round with a chain after a round with none.
fn kept_chains(directory: &Path, round_limit: u32) -> Result<Vec<String>, Failure> {
    // A round's chain at the longest a segment plays.
    let cap = usize::try_from(ticks_of(MAX_SEGMENT_MS))
        .ok()
        .and_then(|ticks| ticks.checked_mul(CHAIN_LINE_BYTES))
        .ok_or_else(|| Failure::internal("a chain file's bound this platform cannot hold"))?;
    let mut kept = Vec::new();
    let mut missing = None;
    for round in 1..=round_limit {
        let path = directory
            .join(REPLAY_DIR)
            .join(format!("{round}{REPLAY_SUFFIX}"));
        match (external::read_capped(&path, cap), missing) {
            (Ok(chain), None) => kept.push(chain),
            (Ok(_), Some(gap)) => {
                return Err(Failure::input(strings::tally_round_missing(
                    &crate::display(directory),
                    gap,
                    round,
                )));
            }
            (Err(unread), None) if unread.missing => missing = Some(round),
            (Err(unread), Some(_)) if unread.missing => {}
            (Err(unread), _) => {
                return Err(Failure::input(strings::unreadable(
                    "round's chain",
                    &crate::display(&path),
                    &unread.why,
                )));
            }
        }
    }
    Ok(kept)
}

/// The first place the replay's chain differs from the folder's: the round,
/// counted from 1, and the line of that round's file, counted from 1; or
/// `None` when every round's chain is the same bytes.
///
/// The replay's chain is one text; `ticks` says how many lines of it each
/// round wrote. A round the replay did not play, or played to another
/// length, differs at the first line one side has and the other has not.
fn first_difference(
    kept: &[String],
    replayed: &str,
    ticks: &[u32],
) -> Result<Option<(u32, usize)>, Failure> {
    let mut lines = replayed.split_inclusive('\n');
    for (index, kept) in kept.iter().enumerate() {
        let round = u32::try_from(index)
            .ok()
            .and_then(|index| index.checked_add(1))
            .ok_or_else(|| Failure::internal("more rounds than a u32 counts"))?;
        // A round the replay never reached wrote no line.
        let wrote = match ticks.get(index) {
            Some(ticks) => usize::try_from(*ticks).map_err(|_| {
                Failure::internal("a round of more ticks than this platform counts")
            })?,
            None => 0,
        };
        let mut ours = lines.by_ref().take(wrote);
        let mut theirs = kept.split_inclusive('\n');
        let mut line = 1_usize;
        loop {
            match (theirs.next(), ours.next()) {
                (None, None) => break,
                (Some(a), Some(b)) if a == b => {
                    line = line
                        .checked_add(1)
                        .ok_or_else(|| Failure::internal("more lines than this platform counts"))?;
                }
                _ => return Ok(Some((round, line))),
            }
        }
    }
    Ok(None)
}

/// The feed's lines of the sim's kinds, counted by round, seat and kind, in
/// that order with the lines that are no one seat's after every seat's. A
/// line of the gateway's own (a kind [`EventKind`] does not name) is not
/// counted: the module's documentation says why.
fn counts_of(events: &[Fired]) -> Result<Vec<Count>, Failure> {
    let mut counts: BTreeMap<(u32, Whose, &str), u64> = BTreeMap::new();
    for event in events {
        if EventKind::from_name(&event.kind).is_none() {
            continue;
        }
        let whose = match event.seat {
            Some(seat) => Whose::Seat(seat),
            None => Whose::Everybody,
        };
        let count = counts
            .entry((event.round, whose, event.kind.as_str()))
            .or_insert(0);
        *count = count
            .checked_add(1)
            .ok_or_else(|| Failure::internal("more events of one kind than a u64 counts"))?;
    }
    Ok(counts
        .into_iter()
        .map(|((round, whose, event), count)| Count {
            round,
            seat: match whose {
                Whose::Seat(seat) => Some(seat),
                Whose::Everybody => None,
            },
            event: event.to_owned(),
            times: count,
        })
        .collect())
}

/// Whose a feed line is, in the order the tally lists them: the seats
/// ascending, then everybody's.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Whose {
    Seat(u8),
    Everybody,
}

/// The tally as one JSON object: its values a line each, and every count on
/// a line of its own.
#[must_use]
pub fn render(tally: &Tally) -> String {
    let mut out = String::from("{\n");
    let ending = match &tally.ending {
        None => Json::Null,
        Some(ending) => Json::Object(vec![
            (
                String::from("winners"),
                Json::Array(ending.winners.iter().map(|seat| number(seat)).collect()),
            ),
            (String::from("end_reason"), text(ending.reason)),
            (String::from("end_tick"), number(&ending.end_tick)),
            (String::from("rounds"), number(&ending.rounds)),
            (
                String::from("audit"),
                Json::Array(
                    ending
                        .audit
                        .iter()
                        .map(|line| {
                            Json::Object(vec![
                                (String::from("seat"), number(&line.seat)),
                                (String::from("held"), number(&line.held)),
                                (String::from("destroyed"), number(&line.destroyed)),
                                (String::from("beacons_lost"), number(&line.beacons_lost)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]),
    };
    for (key, value) in [
        ("format", text(TALLY_FORMAT)),
        ("seed", text(&seeds::spell(tally.seed))),
        ("seats", number(&tally.seats)),
        ("outside_seat", seat_json(tally.outside_seat)),
        ("seats_played", seats_played(tally)),
        ("round_limit", number(&tally.round_limit)),
        ("rules_hash", text(&pharmakos_sim::hex(tally.rules_hash))),
        ("rounds_replayed", number(&tally.rounds)),
        ("ended", Json::Bool(tally.ending.is_some())),
        ("ending", ending),
        ("events_dropped", number(&tally.events_dropped)),
        (
            "eliminated",
            Json::Array(
                tally
                    .eliminated
                    .iter()
                    .map(|out| {
                        Json::Object(vec![
                            (String::from("seat"), number(&out.seat)),
                            (String::from("tick"), number(&out.tick)),
                        ])
                    })
                    .collect(),
            ),
        ),
    ] {
        let _ = writeln!(out, "  {}: {},", compact(&text(key)), compact(&value));
    }
    for (key, value) in [
        ("shots", shots::render(&tally.shots)),
        ("holdfast", holdfast::render(&tally.holdfast)),
        ("network", network::render(&tally.network)),
        ("study", study::render(&tally.study)),
        ("tampering", tampering::render(&tally.tampering)),
    ] {
        let _ = writeln!(out, "  {}: {},", compact(&text(key)), compact(&value));
    }
    let lines: Vec<String> = tally
        .counts
        .iter()
        .map(|count| {
            let line = Json::Object(vec![
                (String::from("round"), number(&count.round)),
                (String::from("seat"), seat_json(count.seat)),
                (String::from("event"), text(&count.event)),
                (String::from("count"), number(&count.times)),
            ]);
            format!("    {}", compact(&line))
        })
        .collect();
    let _ = writeln!(out, "  \"counts\": [\n{}\n  ]", lines.join(",\n"));
    out.push_str("}\n");
    out
}

/// Who played each seat, in seat order: `outside` for the seat a program
/// played from outside, and `built_in` for each of the others, which these
/// commands' matches seat with the built-in operator at Easy, the one
/// difficulty this build has (decisions-log items 231 and 258). A count
/// "per difficulty" reads its seat's line here.
fn seats_played(tally: &Tally) -> Json {
    Json::Array(
        (0..tally.seats)
            .map(|seat| {
                let outside = tally
                    .outside_seat
                    .is_some_and(|outside| u32::from(outside) == seat);
                Json::Object(vec![
                    (String::from("seat"), number(&seat)),
                    (
                        String::from("by"),
                        text(if outside { "outside" } else { "built_in" }),
                    ),
                ])
            })
            .collect(),
    )
}

/// A seat's number, or `null` for everybody's.
fn seat_json(seat: Option<u8>) -> Json {
    match seat {
        Some(seat) => number(&seat),
        None => Json::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::{Count, TALLY_FORMAT, Tally, counts_of, first_difference, render};
    use crate::scenario::run::{Eliminated, Fired};
    use pharmakos_proto::json::{self, Json};

    /// The header's cap counts a recorded doctrine for every seat a match may
    /// hold.
    #[test]
    fn the_header_cap_counts_every_seat_a_match_may_hold() {
        assert_eq!(
            u32::try_from(super::HEADER_SEATS).ok(),
            Some(pharmakos_gateway::host::MAX_SEATS)
        );
    }

    /// The eliminated seats are a member of their own, a line a seat with its
    /// tick, in the order given (the world's seat order), and an empty list
    /// when nobody was.
    #[test]
    fn the_eliminated_seats_are_rendered_with_their_ticks() {
        let tally = |eliminated: Vec<Eliminated>| Tally {
            seed: 1,
            seats: 3,
            outside_seat: Some(0),
            round_limit: 2,
            rules_hash: 2,
            rounds: 1,
            ending: None,
            events_dropped: 0,
            eliminated,
            shots: super::shots::Shots {
                sentries_built: vec![(0, 0)],
                own_fire: Vec::new(),
                own_commander_deaths: vec![(0, 0)],
                first_sentry: Vec::new(),
                bystander_credit: Vec::new(),
            },
            holdfast: super::holdfast::Holdfast {
                complete: true,
                challenge: Vec::new(),
                vouching: Vec::new(),
                stakes: Vec::new(),
            },
            network: super::network::Network {
                complete: true,
                seats: Vec::new(),
            },
            study: super::study::Study {
                complete: true,
                seats: Vec::new(),
            },
            tampering: super::tampering::Tampering {
                complete: true,
                seats: Vec::new(),
            },
            counts: vec![Count {
                round: 1,
                seat: None,
                event: String::from("push_started"),
                times: 1,
            }],
        };
        let read = |tally: &Tally| json::read(&render(tally)).expect("one JSON object");
        let out = read(&tally(vec![
            Eliminated {
                seat: 1,
                tick: 7_429,
            },
            Eliminated { seat: 2, tick: 90 },
        ]));
        assert_eq!(
            out.get("format"),
            Some(&Json::String(TALLY_FORMAT.to_owned()))
        );
        assert_eq!(
            out.get("eliminated")
                .map(crate::scenario::nightly::compact)
                .as_deref(),
            Some("[{\"seat\": 1, \"tick\": 7429}, {\"seat\": 2, \"tick\": 90}]")
        );
        assert_eq!(
            read(&tally(Vec::new())).get("eliminated"),
            Some(&Json::Array(Vec::new()))
        );
    }

    fn fired(round: u32, seat: Option<u8>, kind: &str) -> Fired {
        Fired {
            tick: 0,
            kind: kind.to_owned(),
            seat,
            round,
        }
    }

    #[test]
    fn lines_are_counted_by_round_then_seat_then_kind_with_everybodys_last() {
        let counts = counts_of(&[
            fired(2, Some(1), "unit_destroyed"),
            fired(1, None, "push_started"),
            fired(1, Some(1), "plan_sealed"),
            fired(1, Some(0), "plan_sealed"),
            fired(2, Some(1), "unit_destroyed"),
            fired(1, Some(0), "beacon_placed"),
            // The gateway's own lines, which the replay does not repeat.
            fired(1, Some(0), "safe_playbook_filed"),
            fired(1, Some(0), "ledger_memo"),
        ])
        .expect("counts");
        let line = |round, seat, event: &str, times| Count {
            round,
            seat,
            event: event.to_owned(),
            times,
        };
        assert_eq!(
            counts,
            vec![
                line(1, Some(0), "beacon_placed", 1),
                line(1, Some(0), "plan_sealed", 1),
                line(1, Some(1), "plan_sealed", 1),
                line(1, None, "push_started", 1),
                line(2, Some(1), "unit_destroyed", 2),
            ]
        );
    }

    #[test]
    fn two_chains_differ_at_a_round_and_a_line_of_its_file() {
        let kept = [String::from("1\ta\n2\tb\n"), String::from("3\tc\n4\td\n")];
        let differs = |replayed: &str, ticks: &[u32]| {
            first_difference(&kept, replayed, ticks).expect("a comparison")
        };
        assert_eq!(differs("1\ta\n2\tb\n3\tc\n4\td\n", &[2, 2]), None);
        // The line is the round's file's, not the whole chain's.
        assert_eq!(differs("1\ta\n2\tb\n3\tc\n4\tx\n", &[2, 2]), Some((2, 2)));
        assert_eq!(differs("1\tx\n2\tb\n3\tc\n4\td\n", &[2, 2]), Some((1, 1)));
        // A round the replay played shorter, or not at all, differs at the
        // first line it lacks; one it played longer, at the first extra one.
        assert_eq!(differs("1\ta\n3\tc\n4\td\n", &[1, 2]), Some((1, 2)));
        assert_eq!(differs("1\ta\n2\tb\n", &[2]), Some((2, 1)));
        assert_eq!(
            differs("1\ta\n2\tb\n2\tb\n3\tc\n4\td\n", &[3, 2]),
            Some((1, 3))
        );
        // A line ending is part of the line: CRLF is not LF, and a last line
        // that lost its ending is not the line.
        assert_eq!(differs("1\ta\r\n2\tb\n3\tc\n4\td\n", &[2, 2]), Some((1, 1)));
        assert_eq!(differs("1\ta\n2\tb\n3\tc\n4\td", &[2, 2]), Some((2, 2)));
    }
}
