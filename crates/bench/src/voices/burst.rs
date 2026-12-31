// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A whole burst of voices, tick by tick, held to `pharmakos_sim::voice`'s budget: what
//! its dearest tick costs, and how long the last to be asked waits.
//!
//! # What is played
//!
//! Every set of a seat has news on one tick, and every tagged unit murmurs: each tick,
//! every seat makes a call and gives a murmur until all have spoken, and then the air is
//! quiet until the last listener has been asked. Everybody stands as [`super::joint`]
//! puts them, and stays, in one of two ways ([`Crowd`]). A set speaks once a beat, so a
//! burst at one beat's end and another at the next one's start can follow without a pause
//! ([`When`]).
//!
//! # The order, which is the plan's (`docs/design/m8-plan-voices.md`, section 2)
//!
//! Each seat spends its own share of a tick:
//!
//! 1. the line to its Mast of the call it makes;
//! 2. its search for cover, up to a quarter of the share;
//! 3. its listeners, whoever's turn came first going first, a turn's Masts before its
//!    Stakes and those before its units, each asked of all it has not been asked of yet
//!    in the order it was said;
//! 4. the enemy Masts it knows of, for the air page, with what is left.
//!
//! A listener that is not done when the share is spent goes on from the same voice on
//! the next tick, so what is kept between ticks is, for each, the last tick it was done
//! on and one place on the board.

use std::cell::Cell;
use std::num::NonZeroU32;
use std::path::Path;
use std::time::Instant;

use pharmakos_sim::air::{Aerial, Floor, Patch, Rose, Sound, Square, Strength};
use pharmakos_sim::encoding::Enc;
use pharmakos_sim::pathing::surface::Surface;
use pharmakos_sim::picture::Look;
use pharmakos_sim::sight::line::End;
use pharmakos_sim::voice::{
    COVER_PART, Call, LINE_WORK, LISTENER_WORK, PAIR_WORK, ROW_WORK, SHOUT, Share, TICK_WORK,
};

use super::{
    Cuts, Dishes, Field, Holder, ITEMS, Lines, Load, Looks, NOW, Placed, Rooms, Row, SEATS, Scene,
    Table, Tables, Voice, Way, announce_together, apart, heard_over, holder_of_stake, lap, look,
    places_of, rooms_of, settled, square_of, surface_on,
};
use crate::air::{ROUND_TICKS, Rows, STAKES, UNITS, listen, mast_eye};
use crate::error::Error;
use crate::stats::micros;

/// A seat's calls in one burst: one for each of its sets.
const CALLERS: usize = (UNITS + STAKES).div_ceil(SEATS);

/// A seat's murmurs in one: one for each of its units.
const TAGGED: usize = UNITS.div_ceil(SEATS);

/// The ticks from one beat to the next.
const BEAT: usize = 300;

/// Past this many ticks a burst is taken for one that never ends.
const LONGEST: usize = 4_000;

/// The words step B hashes a tick beside the voice rows, each room full: the board (6
/// voices a tick for a beat, 12 words, two of them the Stakes that know a voice for their
/// own), the call log (384 rows, 10), the Mast roll (240, 6), the keys (42, 6), the sets'
/// last two calls (354, 6), the units' last two murmurs (312, 4), the listeners' last
/// turns and places on the board (474, 3), the calls that wait to be counted for the air
/// page (a beat of each seat's, 8) and the medium bits (1,000).
const HASHED_WORDS: u32 =
    6 * 300 * 12 + 384 * 10 + 240 * 6 + 42 * 6 + 354 * 6 + 312 * 4 + 474 * 3 + 3 * 300 * 8 + 1_000;

/// Whose turn comes on which tick of a round.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dealt {
    /// Each kind by its rank among its seat's.
    ByRank,
    /// So, but for 24 Masts on one turn, as rows with fallen ones between could have it.
    MastsTogether,
    /// The dearest of every kind on one turn, the next dearest on the next, and 24
    /// Masts on each while they last.
    DearestTogether,
}

/// Who speaks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Crowd {
    /// Every speaker is at the speakers' place, and every listener where its lines there
    /// are dear. No match can do it: whoever speaks is one of those who listen.
    Apart,
    /// The same sets speak and listen: [`GATHERED`] units of each seat at the speakers'
    /// place, who speak first, and the rest where their lines there are dear, who speak
    /// after them. So many that the pairs with a long line between them are the most.
    TheSame,
}

/// When the sets speak.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum When {
    /// Once, all of them, within a beat.
    Once,
    /// Twice without a pause: at the end of one beat, those gathered last, and from the
    /// start of the next, those gathered first. So the dearest of both bursts meet.
    AcrossTheBeat,
}

impl When {
    /// How many calls a seat makes.
    fn calls(self) -> usize {
        match self {
            When::Once => CALLERS,
            When::AcrossTheBeat => 2 * CALLERS,
        }
    }

    /// Whose turn it is to call, and whose to murmur, on tick `n`, by their place among
    /// the callers and the tagged.
    fn speakers(self, n: usize) -> [Option<usize>; 2] {
        let nth = match self {
            When::Once => Some(n),
            When::AcrossTheBeat if n < CALLERS => Some(CALLERS - 1 - n),
            When::AcrossTheBeat => n.checked_sub(CALLERS),
        };
        [CALLERS, TAGGED].map(|all| nth.filter(|n| *n < all))
    }
}

/// How many units of each seat stand at the speakers' place in [`Crowd::TheSame`]. With
/// `n` of the 118 there, 158 less `n` of the seat's listeners are far from them and hear
/// `n`, and are heard by `n`, but for its 40 Masts: `n` times 276 less twice `n`.
const GATHERED: usize = 69;

/// One burst.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Burst {
    /// The map's seed.
    pub seed: u64,
    /// Its ground.
    pub field: Field,
    /// The speakers' place.
    pub at: (i32, i32),
    /// Who wears a dish.
    pub dishes: Dishes,
    /// Whose turn is when.
    pub dealt: Dealt,
    /// Who speaks.
    pub crowd: Crowd,
    /// And when.
    pub when: When,
}

/// What one burst cost.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Played {
    /// The dearest tick: finding who has news, speaking and seeking cover, listening,
    /// announcing, the hash.
    pub parts_ns: [u128; 5],
    /// The most counted work of one tick.
    pub most: u32,
    /// The farthest one seat passed its share.
    pub past: u32,
    /// The dearest line asked, in reads.
    pub line: u32,
    /// The counted work of the whole burst.
    pub whole: u64,
    /// Ticks from a voice to the last listener asked of it: any listener's, and a Mast's
    /// or a Stake's.
    pub longest: [usize; 2],
    /// How often a listener was asked of a voice.
    pub asked: usize,
    /// The mean over every asking.
    pub mean_wait_tenths: usize,
    /// The most voices still to be asked about on one tick.
    pub board: usize,
    /// The tick on which nobody had anything left to be asked.
    pub quiet: usize,
    /// The most ticks one place for cover took.
    pub cover: usize,
}

impl Played {
    /// The dearest tick, all of it.
    #[must_use]
    pub fn dearest_ns(&self) -> u128 {
        self.parts_ns.iter().sum()
    }
}

/// One listener of a seat.
#[derive(Clone, Copy)]
struct Ear {
    at: End,
    aerial: Aerial,
    holder: Holder,
    /// A Mast or a Stake: what hears murmurs too.
    stays: bool,
    turn: usize,
    /// It has been asked of every voice up to this tick.
    through: usize,
    /// The first voice on the board it has not been asked of.
    next: usize,
}

impl Ear {
    /// The tick its turn comes on, or came on if it still waits.
    fn due(&self) -> usize {
        let round = self.through - self.through.rem_euclid(ROUND_TICKS) + self.turn;
        if round > self.through {
            round
        } else {
            round + ROUND_TICKS
        }
    }
}

/// A voice on the board.
#[derive(Clone, Copy)]
struct Said {
    voice: Voice,
    seat: usize,
    murmur: bool,
    tick: usize,
}

/// What a seat has still to do beside listening.
#[derive(Clone, Default)]
struct Seeking {
    /// Those known who have been asked about the place it looks at, and since when.
    asked: usize,
    since: usize,
    /// Its own calls still to be counted for the air page, and the enemy Masts asked of
    /// the first.
    counting: Vec<End>,
    masts: usize,
}

/// Everything a burst changes.
#[derive(Clone)]
struct State {
    ears: Vec<Vec<Ear>>,
    seeking: Vec<Seeking>,
    board: Vec<Said>,
    tables: Tables,
    looks: Looks<Rooms<Look>>,
}

/// What a burst reads.
struct Stage {
    when: When,
    scene: Scene,
    /// The ground, and the ground as each seat has learnt it.
    ground: Surface,
    learnt: Vec<Surface>,
    first: State,
    broadcasts: Vec<(End, Aerial)>,
    /// Each seat's sets that are not at the speakers' place, where any speaks from its own.
    far: Vec<Vec<End>>,
}

/// The first turn is on this tick, so that no listener was asked before it.
const FIRST: usize = ROUND_TICKS;

fn stage(root: &Path, burst: Burst) -> Result<Stage, Error> {
    let ground = surface_on(root, burst.seed, burst.field)?;
    let load = Load {
        placed: Placed::Joint(burst.at.0, burst.at.1),
        lines: Lines::OnTheGround,
        dishes: burst.dishes,
        cuts: Cuts::default(),
        way: Way::Together,
    };
    let scene = Scene::build(root, burst.seed, load, &ground)?;
    let stands = places_of(&ground, burst.seed, load, mast_eye(root)?)?;
    let stays = settled(load, &stands.stakes, &stands.masts, &stands.callers)?;
    let mut ears: Vec<Vec<Ear>> = vec![Vec::new(); SEATS];
    // Each kind is listed dearest first, so a list's order is a dear way to be ranked.
    let mut put = |kinds: &[(usize, End, Aerial)], a_turn: usize, stays: bool| {
        for (n, at, aerial) in kinds {
            let rank = n.div_euclid(SEATS);
            let turn = match burst.dealt {
                Dealt::MastsTogether if matches!(aerial, Aerial::Mast(_)) => n.div_euclid(24),
                Dealt::ByRank | Dealt::MastsTogether => rank,
                Dealt::DearestTogether => n.div_euclid(a_turn),
            }
            .rem_euclid(ROUND_TICKS);
            let theirs = ears
                .get_mut(n.rem_euclid(SEATS))
                .ok_or(Error::Overflow("a seat"))?;
            let holder = if stays {
                holder_of_stake(rank.rem_euclid(STAKES))
            } else {
                Holder {
                    table: Table::Unit,
                    block: *n,
                }
            };
            theirs.push(Ear {
                at: *at,
                aerial: *aerial,
                holder,
                stays,
                turn,
                through: FIRST - 1,
                next: 0,
            });
        }
        Ok::<(), Error>(())
    };
    let mast = |aerial: Aerial| matches!(aerial, Aerial::Mast(_));
    let of = |masts: bool| {
        stays
            .iter()
            .filter(|machine| mast(machine.aerial) == masts)
            .map(|machine| (machine.row, machine.at, machine.aerial))
            .collect::<Vec<_>>()
    };
    put(&of(true), 24, true)?;
    put(&of(false), 5, true)?;
    let mut units: Vec<_> = stands
        .units
        .iter()
        .enumerate()
        .map(|(n, at)| (n, *at, Aerial::SET))
        .collect();
    let gathered = match burst.crowd {
        Crowd::Apart => 0,
        Crowd::TheSame => GATHERED * SEATS,
    };
    let near = stands.callers.iter().cycle();
    for ((_, at, _), near) in units.iter_mut().rev().zip(near).take(gathered) {
        *at = *near;
    }
    put(&units, 32, false)?;
    // Whoever stands far off speaks after those gathered.
    let mut far = vec![Vec::new(); SEATS];
    if burst.crowd == Crowd::TheSame {
        let away = units
            .iter()
            .take(UNITS - gathered)
            .map(|(n, at, _)| (*n, at));
        for (n, at) in away.chain(stands.stakes.iter().enumerate()) {
            far.get_mut(n.rem_euclid(SEATS))
                .ok_or(Error::Overflow("a seat"))?
                .push(*at);
        }
    }
    let looks = scene.looks.each(rooms_of);
    // One call of each seat goes out through its Mast, as a Keybearer's does.
    let broadcasts = scene.masts.iter().take(SEATS).copied().collect();
    Ok(Stage {
        when: burst.when,
        learnt: vec![ground.clone(); SEATS],
        first: State {
            ears,
            seeking: vec![Seeking::default(); SEATS],
            board: Vec::new(),
            tables: scene.tables.clone(),
            looks,
        },
        scene,
        ground,
        broadcasts,
        far,
    })
}

/// One seat's share of a tick, and what was counted against it.
struct Purse {
    share: Cell<Share>,
    spent: Cell<u32>,
    /// The dearest line asked, in reads.
    line: Cell<u32>,
}

impl Purse {
    fn of(seats: NonZeroU32) -> Purse {
        Purse {
            share: Cell::new(Share::of(seats)),
            spent: Cell::new(0),
            line: Cell::new(0),
        }
    }

    fn spend(&self, work: u32) {
        let mut share = self.share.get();
        share.spend(work);
        self.share.set(share);
        self.spent.set(self.spent.get() + work);
    }

    fn is_spent(&self) -> bool {
        self.share.get().is_spent()
    }

    /// Whether `ground` leaves a line clear, charged.
    fn clear(&self, ground: &Surface, from: End, to: End) -> bool {
        let walk = ground.walk(from, to);
        self.spend(LINE_WORK + walk.read);
        self.line.set(self.line.get().max(walk.read));
        walk.clear
    }
}

/// Room to work in.
#[derive(Default)]
struct Hands {
    due: Vec<(usize, usize)>,
    own: Vec<(Square, u32)>,
    rows: Vec<Row>,
    row_order: Vec<Row>,
    looks: Vec<Look>,
    look_order: Vec<Look>,
    waits: Waits,
}

/// What asking cost in ticks.
#[derive(Clone, Copy, Default)]
struct Waits {
    longest: [usize; 2],
    sum: usize,
    asked: usize,
}

impl Waits {
    fn note(&mut self, wait: usize, stays: bool) {
        let [any, longest_stays] = &mut self.longest;
        *any = wait.max(*any);
        if stays {
            *longest_stays = wait.max(*longest_stays);
        }
        self.sum += wait;
        self.asked += 1;
    }
}

impl Stage {
    /// The voice seat `seat` puts on the board as the `n`th of its burst.
    fn said(&self, seat: usize, n: usize, murmur: bool, tick: usize) -> Result<Said, Error> {
        let voices = if murmur {
            &self.scene.murmurs
        } else {
            &self.scene.calls
        };
        let mut voice = *voices
            .get((n * SEATS + seat).rem_euclid(voices.len()))
            .ok_or(Error::Overflow("a voice"))?;
        if n == 0 && !murmur {
            let (at, aerial) = *self.broadcasts.get(seat).ok_or(Error::Overflow("a Mast"))?;
            (voice.from, voice.aerial) = (at, aerial);
            voice.square = square_of(self.scene.grid, at)?;
        }
        let far = self.far.get(seat).ok_or(Error::Overflow("a seat"))?;
        let own = n.checked_sub(GATHERED).and_then(|n| far.get(n));
        if let Some(at) = own {
            voice.from = *at;
            voice.square = square_of(self.scene.grid, *at)?;
        }
        let stamp = u32::try_from(tick).map_err(|_| Error::Overflow("a tick"))?;
        voice.tick = NOW + stamp;
        Ok(Said {
            voice,
            seat,
            murmur,
            tick,
        })
    }

    /// The enemy Masts of `seat`, by their place among all.
    fn enemy_mast(&self, seat: usize, n: usize) -> Option<(End, Aerial)> {
        // Every third is the seat's own.
        let at = n + n.div_euclid(SEATS - 1);
        let at = at + usize::from(at.rem_euclid(SEATS) >= seat);
        self.scene.masts.get(at).copied()
    }

    /// Find the set of `seat` that speaks next, and which sets have news: each holder's
    /// looks and rows are gone through whole for each, which a tick kept with a holder
    /// would spare.
    fn find_news(&self, state: &State, seat: usize, since: u32) -> Result<usize, Error> {
        let mut news = 0;
        for ear in state.ears.get(seat).ok_or(Error::Overflow("a seat"))? {
            if matches!(ear.aerial, Aerial::Mast(_)) {
                continue;
            }
            let Holder { table, block } = ear.holder;
            let (looks, rows) = match table {
                Table::Unit => (&state.looks.units, &state.tables.units),
                Table::Group => (&state.looks.groups, &state.tables.groups),
                Table::Seat => (&state.looks.seats, &state.tables.seats),
            };
            let newest = looks.rows(block)?.iter().map(|look| look.seen).max();
            let heard = rows.rows(block)?.iter().map(|row| row.last).max();
            news += usize::from(newest.max(heard) > Some(since));
        }
        let waiting = self.scene.waiting.get(seat);
        let waiting = waiting.ok_or(Error::Overflow("a seat"))?;
        let next = waiting
            .iter()
            .min_by_key(|set| set.turn(Square::from_raw(200)));
        std::hint::black_box(next);
        Ok(news)
    }

    /// The call `seat` makes, for its nearest Mast.
    fn call(&self, seat: usize, from: (End, Aerial), purse: &Purse) {
        let mine = self.scene.masts.iter().skip(seat).step_by(SEATS);
        let home = mine.min_by_key(|(at, _)| apart(from.0, *at));
        if let Some(home) = home {
            let call = Call::home(from, *home, |from, to| purse.clear(&self.ground, from, to));
            std::hint::black_box(call);
        }
    }

    /// Look on at the place `seat` thinks of speaking from, over the ground as it has
    /// learnt it, for a part of its share. How long the place took, once it is settled.
    fn seek_cover(
        &self,
        seat: usize,
        tick: usize,
        seeking: &mut Seeking,
        purse: &Purse,
    ) -> Result<Option<usize>, Error> {
        let learnt = self.learnt.get(seat).ok_or(Error::Overflow("a seat"))?;
        let place = *self
            .scene
            .places
            .get(seat)
            .ok_or(Error::Overflow("a seat"))?;
        let clear = |from: End, to: End| purse.clear(learnt, from, to);
        let from = (place, Aerial::SET);
        let mut part = purse.share.get().part(COVER_PART);
        if seeking.asked == 0 {
            seeking.since = tick;
        }
        while !part.is_spent() {
            let Some(to) = self.scene.known.get(seeking.asked) else {
                // Nobody would hear.
                seeking.asked = 0;
                return Ok(Some(tick + 1 - seeking.since));
            };
            let before = purse.spent.get();
            purse.spend(PAIR_WORK);
            let sound = Sound::new(SHOUT, from, *to, Floor::QUIET);
            let hidden =
                sound.strength(true).is_none() && heard_over(SHOUT, from, *to, &clear).is_none();
            part.spend(purse.spent.get() - before);
            seeking.asked += 1;
            if !hidden {
                seeking.asked = 0;
                return Ok(Some(tick + 1 - seeking.since));
            }
        }
        Ok(None)
    }

    /// Ask the listeners of `seat` whose turn has come, until its share is spent.
    fn listen(
        &self,
        seat: usize,
        tick: usize,
        state: &mut State,
        purse: &Purse,
        hands: &mut Hands,
    ) -> Result<(), Error> {
        let State {
            ears,
            board,
            tables,
            looks,
            ..
        } = state;
        let ears = ears.get_mut(seat).ok_or(Error::Overflow("a seat"))?;
        hands.due.clear();
        let due = ears.iter().enumerate().map(|(n, ear)| (ear.due(), n));
        hands.due.extend(due.filter(|(due, _)| *due <= tick));
        hands.due.sort_unstable();
        for at in 0..hands.due.len() {
            let (_, n) = *hands.due.get(at).ok_or(Error::Overflow("a turn"))?;
            let ear = ears.get_mut(n).ok_or(Error::Overflow("an ear"))?;
            if ear.next < board.len() {
                if purse.is_spent() {
                    return Ok(());
                }
                let own = self.scene.last_calls.iter();
                let own = own.filter(|(holder, _, _)| *holder == ear.holder);
                hands.own.clear();
                hands
                    .own
                    .extend(own.map(|(_, square, tick)| (*square, *tick)));
                let rows = tables.of(ear.holder.table);
                let looks = looks.of(ear.holder.table);
                let held = rows.rows(ear.holder.block)?.len() + looks.rows(ear.holder.block)?.len();
                let held = u32::try_from(held).map_err(|_| Error::Overflow("the rows"))?;
                purse.spend(LISTENER_WORK + held);
                self.ask((seat, ear), board, tick, purse, hands)?;
                rows.write_all(ear.holder.block, &mut hands.rows, &mut hands.row_order)?;
                looks.write_all(ear.holder.block, &mut hands.looks, &mut hands.look_order)?;
            }
            if ear.next == board.len() {
                ear.through = tick;
            }
        }
        Ok(())
    }

    /// Count for the air page the enemy Masts `seat`'s calls carry to, with what is left.
    fn count(&self, seat: usize, seeking: &mut Seeking, purse: &Purse) {
        let clear = |from: End, to: End| purse.clear(&self.ground, from, to);
        while let Some(from) = seeking.counting.first().copied() {
            if purse.is_spent() {
                return;
            }
            let done = match self.enemy_mast(seat, seeking.masts) {
                Some(mast) => {
                    purse.spend(PAIR_WORK);
                    heard_over(SHOUT, (from, Aerial::SET), mast, &clear).is_some()
                }
                None => true,
            };
            seeking.masts += 1;
            if done {
                seeking.masts = 0;
                seeking.counting.remove(0);
            }
        }
    }

    /// Play the burst once. Each tick's parts are given to `each`, timed.
    fn play(
        &self,
        guns: &mut impl FnMut(usize) -> Result<(), Error>,
        each: &mut impl FnMut([u128; 5], u32),
    ) -> Result<Played, Error> {
        let seats = u32::try_from(SEATS).map_err(|_| Error::Overflow("the seats"))?;
        let seats = NonZeroU32::new(seats).ok_or(Error::Overflow("no seat"))?;
        let mut state = self.first.clone();
        let mut hands = Hands::default();
        let mut enc = Enc::with_capacity(1 << 21);
        let mut new: Vec<Patch> = Vec::new();
        let mut played = Played::default();
        for tick in FIRST..FIRST + LONGEST {
            let n = tick - FIRST;
            let [calling, murmuring] = self.when.speakers(n);
            // The voices are made before the clock starts; a real one is a row to write.
            let mut calls = Vec::new();
            for seat in 0..SEATS {
                if let Some(nth) = calling {
                    calls.push(self.said(seat, nth, false, tick)?);
                }
                if let Some(nth) = murmuring {
                    state.board.push(self.said(seat, nth, true, tick)?);
                }
            }
            guns(tick)?;
            enc.clear();
            let mut last = Instant::now();
            for seat in 0..SEATS {
                std::hint::black_box(self.find_news(&state, seat, NOW)?);
            }
            let news = lap(&mut last);
            let purses = [(); SEATS].map(|()| Purse::of(seats));
            for ((seat, purse), seeking) in (0..).zip(&purses).zip(&mut state.seeking) {
                if let Some(said) = calls.get(seat) {
                    let from = (said.voice.from, said.voice.aerial);
                    self.call(seat, from, purse);
                    seeking.counting.push(said.voice.from);
                }
                // Somebody looks for cover for as long as anybody has something to say.
                if calling.is_some() || seeking.asked > 0 {
                    let took = self.seek_cover(seat, tick, seeking, purse)?;
                    if let Some(took) = took {
                        played.cover = played.cover.max(took);
                    }
                }
            }
            state.board.extend(calls);
            let speaking = lap(&mut last);
            for (seat, purse) in (0..).zip(&purses) {
                self.listen(seat, tick, &mut state, purse, &mut hands)?;
                let seeking = state.seeking.get_mut(seat);
                self.count(seat, seeking.ok_or(Error::Overflow("a seat"))?, purse);
            }
            let listening = lap(&mut last);
            std::hint::black_box(announce_together(&mut state.tables.seats, &mut new)?);
            let announcing = lap(&mut last);
            state.tables.units.encode(&mut enc)?;
            state.tables.groups.encode(&mut enc)?;
            state.tables.seats.encode(&mut enc)?;
            for word in 0..HASHED_WORDS {
                enc.u32(word);
            }
            std::hint::black_box(enc.finish());
            let hash = lap(&mut last);
            let spent = purses.iter().map(|purse| purse.spent.get()).sum();
            each([news, speaking, listening, announcing, hash], spent);
            played.most = played.most.max(spent);
            played.whole += u64::from(spent);
            for purse in &purses {
                let past = purse
                    .spent
                    .get()
                    .checked_sub(TICK_WORK.div_euclid(seats.get()));
                if let Some(past) = past {
                    played.past = played.past.max(past);
                }
                played.line = played.line.max(purse.line.get());
            }
            let next = state.ears.iter().flatten().map(|ear| ear.next).min();
            let next = next.ok_or(Error::Overflow("nobody listens"))?;
            played.board = played.board.max(state.board.len() - next);
            let counting = state.seeking.iter().any(|seat| !seat.counting.is_empty());
            // A round more, so that every turn has come since the last voice.
            if n > self.when.calls() + ROUND_TICKS && next == state.board.len() && !counting {
                played.quiet = n;
                let waits = hands.waits;
                played.longest = waits.longest;
                played.asked = waits.asked;
                played.mean_wait_tenths = (waits.sum * 10).div_euclid(waits.asked);
                return Ok(played);
            }
        }
        Err(Error::Layout("a burst that never ends".to_owned()))
    }
    /// Ask `ear`, of `seat`, of every voice on `board` it has not been asked of, until the
    /// share is spent. What it hears is left in `hands`.
    fn ask(
        &self,
        (seat, ear): (usize, &mut Ear),
        board: &[Said],
        tick: usize,
        purse: &Purse,
        hands: &mut Hands,
    ) -> Result<(), Error> {
        let clear = |from: End, to: End| purse.clear(&self.ground, from, to);
        let mut rose: Option<Rose> = None;
        while let Some(said) = board.get(ear.next) {
            if purse.is_spent() {
                return Ok(());
            }
            let voice = &said.voice;
            let number = u32::try_from(ear.next).map_err(|_| Error::Overflow("the board"))?;
            ear.next += 1;
            if said.murmur && !ear.stays {
                continue;
            }
            hands.waits.note(tick - said.tick, ear.stays);
            purse.spend(PAIR_WORK);
            let from = (voice.from, voice.aerial);
            let heard = heard_over(voice.loudness, from, (ear.at, ear.aerial), &clear);
            let own = (voice.square, voice.tick);
            if let Some(strength) = heard.filter(|_| !hands.own.contains(&own)) {
                if rose.is_none() {
                    rose = Rose::of(self.scene.grid, ear.at.x, ear.at.y, None);
                }
                let Some(rose) = &rose else {
                    return Err(Error::Layout("an ear off the map".to_owned()));
                };
                purse.spend(ROW_WORK);
                hands.rows.push(Row {
                    number,
                    source: voice.square,
                    made_by: 3,
                    sounds_like: 3,
                    patch: rose.patch(voice.square, strength),
                    looked: Patch::EMPTY,
                    strength,
                    first: voice.tick,
                    last: voice.tick,
                    told: voice.tick,
                    handed: false,
                    announced: false,
                    by_radio: false,
                });
                // A report of the seat's own, every one of an asset it had no look at.
                if !said.murmur && said.seat == seat && strength != Strength::Faint {
                    for (item, _) in (0..).zip(0..ITEMS) {
                        purse.spend(ROW_WORK);
                        let asset = REPORTED + number * 8 + item;
                        hands.looks.push(look(asset, voice.tick));
                    }
                }
            }
        }
        Ok(())
    }
}

/// The lowest asset of those reported: past every one a list begins with.
const REPORTED: u32 = 100_000;

/// Play each of `loads`, timed.
///
/// # Errors
///
/// When the map cannot be generated, a load cannot stand on it, or its burst never ends.
pub fn bursts(root: &Path, loads: &[Burst], runs: usize) -> Result<Vec<Played>, Error> {
    loads
        .iter()
        .map(|burst| played(root, *burst, runs))
        .collect()
}

/// `burst` played `runs` times, the fastest of each tick kept, and the dearest tick of
/// those.
fn played(root: &Path, burst: Burst, runs: usize) -> Result<Played, Error> {
    let stage = stage(root, burst)?;
    let mut heard_guns = Rows::new(STAKES + UNITS)?;
    // The same tick's guns, untimed, so a voice finds the caches as a real tick leaves
    // them.
    let mut guns = |tick: usize| {
        let ears = stage.scene.gun_turns.get(tick.rem_euclid(ROUND_TICKS));
        listen(
            &|x, y| stage.ground.surface_at(x, y),
            stage.scene.grid,
            ears.ok_or(Error::Overflow("a turn"))?.iter().copied(),
            &stage.scene.fires,
            |ear, square, heard, _| {
                if let Some((_, patch)) = heard {
                    heard_guns.cross(ear.holder, square, patch);
                }
            },
        )
    };
    let mut best: Vec<[u128; 5]> = Vec::new();
    let mut found = Played::default();
    for _ in 0..runs {
        let mut at = 0;
        found = stage.play(&mut guns, &mut |parts, _| {
            match best.get_mut(at) {
                Some(best) if parts.iter().sum::<u128>() < best.iter().sum() => *best = parts,
                Some(_) => {}
                None => best.push(parts),
            }
            at += 1;
        })?;
    }
    let dearest = best.iter().max_by_key(|parts| parts.iter().sum::<u128>());
    found.parts_ns = *dearest.ok_or_else(|| Error::Empty("no tick".to_owned()))?;
    Ok(found)
}

/// One burst's cost and waits in a line.
#[must_use]
pub fn played_line(burst: &Burst, of: &Played) -> String {
    let [news, speaking, listening, announcing, hash] = of.parts_ns.map(micros);
    let [any, stays] = of.longest;
    format!(
        "{:#x} {:?} from {:?}, dishes {:?}, {:?}, {:?}, {:?}: the dearest tick {} against 2000 (news {news}, \
         speaking {speaking}, listening {listening}, announcing {announcing}, hash {hash}); at \
         most {} counted a tick of {TICK_WORK}, a seat {} past its share, the dearest line {}; the \
         longest wait {any} ticks, a Mast's or a Stake's {stays}, the mean {}.{}; at most {} voices \
         on the board; quiet after {} ticks, of a beat's {BEAT}; a place for cover {} ticks; {} \
         counted in all",
        burst.seed,
        burst.field,
        burst.at,
        burst.dishes,
        burst.dealt,
        burst.crowd,
        burst.when,
        micros(of.dearest_ns()),
        of.most,
        of.past,
        of.line,
        of.mean_wait_tenths.div_euclid(10),
        of.mean_wait_tenths.rem_euclid(10),
        of.board,
        of.quiet,
        of.cover,
        of.whole,
    )
}
