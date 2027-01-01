// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The link's 256 words as typed data (M8's `link0`; `docs/design/signals.md`,
//! appendix A; `docs/design/m8-plan-link.md`, section 4).
//!
//! # A byte and its meaning
//!
//! [`Word::of`] gives every byte one meaning: one of 192 words, one of 62 places held
//! for later, or one of two voids. It has no catch-all arm, so a byte nobody placed
//! does not compile. [`Word::byte`] is the way back.
//!
//! # A sentence
//!
//! A [`Sentence`] is one word, the operand it calls for and at most one thing in front.
//! [`Sentence::of`] is the one way to make one, and [`Sentence::read`] goes through it, so
//! nothing holds a sentence the list does not allow. The longest is an age, its count, a
//! word and a square: four bytes.
//!
//! # A square's byte is not its number
//!
//! On the link a square's first digit is its column from the west and its second its
//! row **from the north**, as it is named on screen. [`Square::raw`] counts rows first,
//! and from the south: `C6` is square 156, not 198. [`square_byte`] and [`square_of`]
//! go between them. The gateway's `square_name` makes the same turn for the screen,
//! until `link5` has it read [`square_byte`].
//!
//! Every byte names a square, `00` and `FF` too. So an operand spoiled in a blind notch
//! reads as a real square, which is M9's to answer if anything then spoils one.
//!
//! # Three words still asked about
//!
//! `02`, `08` and `15` are built as the plan recommends, and the owner has yet to rule
//! on them (the plan, section 14.1). Each is an arm or a variant marked `question 1`,
//! `2` or `3` below.
//!
//! Pure functions over whole numbers: nothing here is state. The words are in English
//! here for the golden and the errors. What a player reads is the gateway's.

use core::fmt;
use core::num::NonZeroU8;

use crate::air::{Aim, Square};
use crate::encoding::{Enc, StreamingDigest};
use crate::voice::Beat;

/// The most bytes a sentence has.
pub const LONGEST: usize = 4;

/// What one byte of the link means.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reading {
    /// A word, whether or not it may be said yet ([`Word::waits_for_m9`]).
    Heard(Word),
    /// No word: its place is held.
    Held(Row),
    /// No word: what a spoiled notch reads as.
    Void,
}

/// What a byte with no word is held for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    /// `09` to `0F`: relays.
    Relays,
    /// `78` to `7F`: S5's warnings.
    Warnings,
    /// `D0` to `DF`: S5's roster and captivity.
    Roster,
    /// `E0` to `EF`: later relays, satellite passes and beams.
    Beams,
    /// `F0` to `FE`: nothing yet, and not without the owner's word.
    Nothing,
}

/// One word of the link.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Word {
    /// `01`: where the speaker is.
    At,
    /// `02`: what the last sentence told of is still there.
    StillThere,
    /// `03`: how many beats old what follows is ([`Front::Old`]).
    OldBy,
    /// `04`: take the last sentence back.
    Strike,
    /// `05`: the last sentence said few, and there are many.
    AndMore,
    /// `06`: nothing is waiting.
    AllTold,
    /// `07`: how many words went unsaid.
    Unsaid,
    /// `08`: which Stake what follows is about ([`Front::FromMyStake`]).
    FromMyStake,
    /// `10` to `1F`: how the speaker is.
    IAm(State),
    /// `20` to `2F`: machines at a square.
    Machines {
        /// Which machines.
        class: Class,
        /// Four or more, or a Keybearer with an escort.
        many: bool,
        /// Whose they are.
        whose: Whose,
    },
    /// `30` to `3F`: a work at a square.
    Works {
        /// Which work.
        work: Work,
        /// Whose it is.
        whose: Whose,
    },
    /// `40` to `4F`: a work gone from a square.
    Gone {
        /// Which work.
        work: Work,
        /// Whose it was.
        whose: Whose,
    },
    /// `50` to `5F`: what sealed orders waited for.
    Go(Letter),
    /// `60` to `6F`: not yet.
    NotYet(Letter),
    /// `70`: the last radio report is true, by its check number ([`check`]).
    True,
    /// `71`: the speaker said nothing by radio on this beat.
    NotMine,
    /// `72`: believe nothing by radio in the speaker's name.
    BelieveNothing,
    /// `73`: voices crossed at a square.
    Voices,
    /// `74`: guns heard at a square.
    Guns,
    /// `75`: a voice with a Keybearer's signature crossed at a square.
    KeybearersVoice,
    /// `76`: static's source crossed at a square.
    Static,
    /// `77`: the air is clear again.
    AirClear,
    /// `80` to `BF`: strangers in the speaker's own sight, that way from it.
    Strangers {
        /// Which machines.
        class: Class,
        /// Four or more, or a Keybearer with an escort.
        many: bool,
        /// Which way from the middle of the speaker's square.
        bearing: Aim,
    },
    /// `C0` to `CF`: the check-in.
    CheckIn(LastFour),
}

/// How the speaker is: row 1, in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// `10`.
    Quiet,
    /// `11`.
    UnderAttack,
    /// `12`: a wall of its own is down.
    Breached,
    /// `13`.
    Hurt,
    /// `14`.
    Failing,
    /// `15`: power runs short, and it would be the first to go dark.
    // question 3: as ruled it reads "going dark: my heat is failing", and is never sent in M8
    MayGoDark,
    /// `16`.
    LitAgain,
    /// `17`: its cable is cut.
    Cut,
    /// `18`: its cable is mended.
    Whole,
    /// `19`.
    Drowned,
    /// `1A`.
    InDoubt,
    /// `1B`.
    Scanned,
    /// `1C`.
    Hunted,
    /// `1D`.
    ShutIn,
    /// `1E`.
    Safe,
    /// `1F`: only the notches kept back for go-codes are left.
    NearlySpent,
}

/// The machines a word tells apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    /// Walking or flying.
    Scouts,
    /// Raiders.
    Raiders,
    /// Drones of any trade.
    Drones,
    /// A commander, alone or escorted.
    Keybearer,
}

/// The works a word tells apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Work {
    /// A Stake.
    Stake,
    /// A gun.
    Gun,
    /// A mortar.
    Mortar,
    /// A Radio Mast.
    Mast,
    /// A Spire.
    Spire,
    /// A Link spar.
    Spar,
    /// A Static Mast.
    StaticMast,
    /// A tap, a House, a post.
    Other,
}

/// Which of the other seats, as the speaker's seat counts them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Whose {
    /// The other seat with the lower number.
    First,
    /// The one with the higher, which a match of two seats does not have.
    Second,
}

/// One of the sixteen go-codes, A to P.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Letter(u8);

/// The last four bits of a count of words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LastFour(u8);

/// What a word calls for after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CallsFor {
    /// A square.
    Square,
    /// How many, from 1.
    Count,
    /// A check number.
    Check,
}

/// The byte a word called for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Operand {
    /// A square.
    Square(Square),
    /// How many: 255 reads 255 or more.
    Count(NonZeroU8),
    /// A check number ([`check`]).
    Check(u8),
}

/// What stands in front of a word.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Front {
    /// `03`: how many beats old the news is.
    Old(NonZeroU8),
    /// `08`: the news is about the Stake in this square, and home passes it on.
    FromMyStake(Square),
}

/// The seven rows of the say list, in its first order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Family {
    /// *Go* and *Not yet*.
    GoCodes,
    /// The check-in.
    CheckIn,
    /// *I am*.
    IAm,
    /// *True*, and *not mine*.
    Vouching,
    /// Strangers in sight, by bearing or by square.
    Strangers,
    /// Works, and works gone.
    Works,
    /// Voices and guns heard.
    Heard,
}

/// One end of the link.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    /// A forward Stake's.
    Forward,
    /// The home spar's.
    Home,
    /// The commander's key.
    Key,
}

/// Which ends may say something.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Speakers {
    forward: bool,
    home: bool,
    key: bool,
}

/// Why bytes are no sentence, or parts make none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    /// No byte at all.
    Empty,
    /// More than [`LONGEST`] bytes.
    TooLong,
    /// A byte that is held.
    Held(Row),
    /// A void byte.
    Void,
    /// A word that M9 brings.
    NotBeforeM9(Word),
    /// A word that calls for an operand, without one.
    NoOperand(Word),
    /// Something after a word that calls for nothing more.
    Needless(Word),
    /// An operand of another kind than the word calls for.
    WrongOperand(Word),
    /// A count of none.
    CountOfNone(Word),
    /// `03` or `08` and its operand, and no word behind.
    NothingBehind(Word),
    /// `03` or `08` where the word belongs.
    OnlyInFront(Word),
    /// A word that has no age, behind one.
    NeverOld(Word),
    /// A word that is not passed on as a Stake's, behind `08`.
    NotPassedOn(Word),
}

impl Word {
    /// What `byte` means.
    #[must_use]
    pub const fn of(byte: u8) -> Reading {
        let (b5, b4) = (bit(byte, 5), bit(byte, 4));
        let (b3, b2, b1, b0) = (bit(byte, 3), bit(byte, 2), bit(byte, 1), bit(byte, 0));
        Reading::Heard(match byte {
            0x00 | 0xFF => return Reading::Void,
            0x01 => Word::At,
            // question 2
            0x02 => Word::StillThere,
            0x03 => Word::OldBy,
            0x04 => Word::Strike,
            0x05 => Word::AndMore,
            0x06 => Word::AllTold,
            0x07 => Word::Unsaid,
            // question 1: held, `0x08..=0x0F`, without it
            0x08 => Word::FromMyStake,
            0x09..=0x0F => return Reading::Held(Row::Relays),
            0x10 => Word::IAm(State::Quiet),
            0x11 => Word::IAm(State::UnderAttack),
            0x12 => Word::IAm(State::Breached),
            0x13 => Word::IAm(State::Hurt),
            0x14 => Word::IAm(State::Failing),
            0x15 => Word::IAm(State::MayGoDark),
            0x16 => Word::IAm(State::LitAgain),
            0x17 => Word::IAm(State::Cut),
            0x18 => Word::IAm(State::Whole),
            0x19 => Word::IAm(State::Drowned),
            0x1A => Word::IAm(State::InDoubt),
            0x1B => Word::IAm(State::Scanned),
            0x1C => Word::IAm(State::Hunted),
            0x1D => Word::IAm(State::ShutIn),
            0x1E => Word::IAm(State::Safe),
            0x1F => Word::IAm(State::NearlySpent),
            0x20..=0x2F => Word::Machines {
                class: Class::of(b3, b2),
                many: b1,
                whose: Whose::of(b0),
            },
            0x30..=0x3F => Word::Works {
                work: Work::of(b3, b2, b1),
                whose: Whose::of(b0),
            },
            0x40..=0x4F => Word::Gone {
                work: Work::of(b3, b2, b1),
                whose: Whose::of(b0),
            },
            0x50..=0x5F => Word::Go(Letter(byte & 15)),
            0x60..=0x6F => Word::NotYet(Letter(byte & 15)),
            0x70 => Word::True,
            0x71 => Word::NotMine,
            0x72 => Word::BelieveNothing,
            0x73 => Word::Voices,
            0x74 => Word::Guns,
            0x75 => Word::KeybearersVoice,
            0x76 => Word::Static,
            0x77 => Word::AirClear,
            0x78..=0x7F => return Reading::Held(Row::Warnings),
            0x80..=0xBF => Word::Strangers {
                class: Class::of(b5, b4),
                many: b3,
                bearing: bearing(b2, b1, b0),
            },
            0xC0..=0xCF => Word::CheckIn(LastFour(byte & 15)),
            0xD0..=0xDF => return Reading::Held(Row::Roster),
            0xE0..=0xEF => return Reading::Held(Row::Beams),
            0xF0..=0xFE => return Reading::Held(Row::Nothing),
        })
    }

    /// Its byte.
    #[must_use]
    pub fn byte(self) -> u8 {
        match self {
            Word::At => 0x01,
            Word::StillThere => 0x02,
            Word::OldBy => 0x03,
            Word::Strike => 0x04,
            Word::AndMore => 0x05,
            Word::AllTold => 0x06,
            Word::Unsaid => 0x07,
            Word::FromMyStake => 0x08,
            Word::IAm(state) => 0x10 | state.place(),
            Word::Machines { class, many, whose } => {
                0x20 | class.place() << 2 | u8::from(many) << 1 | whose.place()
            }
            Word::Works { work, whose } => 0x30 | work.place() << 1 | whose.place(),
            Word::Gone { work, whose } => 0x40 | work.place() << 1 | whose.place(),
            Word::Go(letter) => 0x50 | letter.0,
            Word::NotYet(letter) => 0x60 | letter.0,
            Word::True => 0x70,
            Word::NotMine => 0x71,
            Word::BelieveNothing => 0x72,
            Word::Voices => 0x73,
            Word::Guns => 0x74,
            Word::KeybearersVoice => 0x75,
            Word::Static => 0x76,
            Word::AirClear => 0x77,
            Word::Strangers {
                class,
                many,
                bearing,
            } => 0x80 | class.place() << 4 | u8::from(many) << 3 | clockwise(bearing),
            Word::CheckIn(count) => 0xC0 | count.0,
        }
    }

    /// Whether nothing can cause it before M9, so that no sentence may hold it yet.
    #[must_use]
    pub const fn waits_for_m9(self) -> bool {
        matches!(
            self,
            Word::IAm(State::Drowned)
                | Word::Works {
                    work: Work::StaticMast,
                    ..
                }
                | Word::Gone {
                    work: Work::StaticMast,
                    ..
                }
                | Word::NotMine
                | Word::BelieveNothing
                | Word::Static
                | Word::AirClear
                | Word::CheckIn(_)
        )
    }

    /// What it calls for after it.
    #[must_use]
    pub const fn calls_for(self) -> Option<CallsFor> {
        match self {
            Word::At
            | Word::FromMyStake
            | Word::Machines { .. }
            | Word::Works { .. }
            | Word::Gone { .. }
            | Word::Voices
            | Word::Guns
            | Word::KeybearersVoice
            | Word::Static => Some(CallsFor::Square),
            Word::OldBy | Word::Unsaid => Some(CallsFor::Count),
            Word::True => Some(CallsFor::Check),
            Word::StillThere
            | Word::Strike
            | Word::AndMore
            | Word::AllTold
            | Word::IAm(_)
            | Word::Go(_)
            | Word::NotYet(_)
            | Word::NotMine
            | Word::BelieveNothing
            | Word::AirClear
            | Word::Strangers { .. }
            | Word::CheckIn(_) => None,
        }
    }

    /// Its row of the say list, or `None` for the line's own words, which no row
    /// switches. `1F` is one of them: like `06`, it has a switch of its own.
    #[must_use]
    pub const fn family(self) -> Option<Family> {
        match self {
            Word::At
            | Word::StillThere
            | Word::OldBy
            | Word::Strike
            | Word::AndMore
            | Word::AllTold
            | Word::Unsaid
            | Word::FromMyStake
            | Word::IAm(State::NearlySpent) => None,
            Word::IAm(_) => Some(Family::IAm),
            Word::Machines { .. } | Word::Strangers { .. } => Some(Family::Strangers),
            Word::Works { .. } | Word::Gone { .. } => Some(Family::Works),
            Word::Go(_) | Word::NotYet(_) => Some(Family::GoCodes),
            Word::True | Word::NotMine | Word::BelieveNothing => Some(Family::Vouching),
            Word::Voices | Word::Guns | Word::KeybearersVoice | Word::Static | Word::AirClear => {
                Some(Family::Heard)
            }
            Word::CheckIn(_) => Some(Family::CheckIn),
        }
    }

    /// Which ends may say it with nothing in front, or an age. Nobody yet, for a word
    /// that waits for M9.
    #[must_use]
    pub const fn speakers(self) -> Speakers {
        match self {
            Word::IAm(State::Drowned)
            | Word::Works {
                work: Work::StaticMast,
                ..
            }
            | Word::Gone {
                work: Work::StaticMast,
                ..
            }
            | Word::NotMine
            | Word::BelieveNothing
            | Word::Static
            | Word::AirClear
            | Word::CheckIn(_) => Speakers::NOBODY,
            Word::At | Word::IAm(State::Hunted | State::ShutIn) => Speakers::KEY,
            Word::FromMyStake => Speakers::HOME,
            Word::IAm(State::Quiet) => Speakers::NOT_HOME,
            Word::IAm(State::Breached | State::InDoubt | State::Scanned) => Speakers::STAKES,
            Word::IAm(State::MayGoDark | State::LitAgain | State::Cut | State::Whole)
            | Word::True => Speakers::FORWARD,
            // Home says one only to pass it on.
            Word::Go(_) | Word::NotYet(_) => Speakers::NOT_FORWARD,
            Word::StillThere
            | Word::OldBy
            | Word::Strike
            | Word::AndMore
            | Word::AllTold
            | Word::Unsaid
            | Word::IAm(
                State::UnderAttack
                | State::Hurt
                | State::Failing
                | State::Safe
                | State::NearlySpent,
            )
            | Word::Machines { .. }
            | Word::Works { .. }
            | Word::Gone { .. }
            | Word::Voices
            | Word::Guns
            | Word::KeybearersVoice
            | Word::Strangers { .. } => Speakers::ALL,
        }
    }

    /// Whether it stands only in front of another word.
    #[must_use]
    pub const fn is_a_front(self) -> bool {
        matches!(self, Word::OldBy | Word::FromMyStake)
    }

    /// Whether an age may stand in front: it tells of a thing that was so at a time.
    ///
    /// Not the line's own words, which are about the line as they are said or lean on
    /// the last sentence, and not [`Word::True`], whose number holds its beat.
    #[must_use]
    pub const fn can_be_old(self) -> bool {
        !matches!(self, Word::True) && self.family().is_some()
    }

    /// Whether home may pass it on as a Stake's, behind [`Front::FromMyStake`]: what
    /// only makes sense of its speaker. What has a square is passed on as it is, and
    /// *in doubt* never is, since it comes from an end in doubt.
    #[must_use]
    pub const fn can_be_a_stakes(self) -> bool {
        matches!(
            self,
            Word::IAm(
                State::UnderAttack
                    | State::Breached
                    | State::Hurt
                    | State::Failing
                    | State::MayGoDark
                    | State::LitAgain
                    | State::Cut
                    | State::Whole
                    | State::Scanned
                    | State::Safe
            ) | Word::Strangers { .. }
        )
    }
}

/// One sentence of the link, from one to [`LONGEST`] bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sentence {
    front: Option<Front>,
    word: Word,
    operand: Option<Operand>,
}

impl Sentence {
    /// The sentence of these parts: the one way to make one.
    ///
    /// # Errors
    ///
    /// [`Refused`], by what is wrong.
    pub fn of(
        front: Option<Front>,
        word: Word,
        operand: Option<Operand>,
    ) -> Result<Sentence, Refused> {
        if word.waits_for_m9() {
            return Err(Refused::NotBeforeM9(word));
        }
        if word.is_a_front() {
            return Err(Refused::OnlyInFront(word));
        }
        match (word.calls_for(), operand.map(Operand::kind)) {
            (None, None) => {}
            (Some(_), None) => return Err(Refused::NoOperand(word)),
            (None, Some(_)) => return Err(Refused::Needless(word)),
            (Some(wanted), Some(given)) => {
                if wanted != given {
                    return Err(Refused::WrongOperand(word));
                }
            }
        }
        match front {
            Some(Front::Old(_)) if !word.can_be_old() => return Err(Refused::NeverOld(word)),
            Some(Front::FromMyStake(_)) if !word.can_be_a_stakes() => {
                return Err(Refused::NotPassedOn(word));
            }
            Some(_) | None => {}
        }
        Ok(Sentence {
            front,
            word,
            operand,
        })
    }

    /// The one sentence these bytes are, all of them.
    ///
    /// # Errors
    ///
    /// [`Refused`], by the first thing wrong.
    pub fn read(bytes: &[u8]) -> Result<Sentence, Refused> {
        if bytes.len() > LONGEST {
            return Err(Refused::TooLong);
        }
        let (first, rest) = heard(bytes)?.ok_or(Refused::Empty)?;
        let (front, word, rest) = if first.is_a_front() {
            let (operand, rest) = called_for(first, rest)?;
            let front = match operand.ok_or(Refused::NoOperand(first))? {
                Operand::Count(beats) => Front::Old(beats),
                Operand::Square(square) => Front::FromMyStake(square),
                Operand::Check(_) => return Err(Refused::WrongOperand(first)),
            };
            let (word, rest) = heard(rest)?.ok_or(Refused::NothingBehind(first))?;
            (Some(front), word, rest)
        } else {
            (None, first, rest)
        };
        let (operand, rest) = called_for(word, rest)?;
        let sentence = Sentence::of(front, word, operand)?;
        if rest.is_empty() {
            Ok(sentence)
        } else {
            Err(Refused::Needless(word))
        }
    }

    /// Its bytes, in the order they are said, as [`Sentence::read`] takes them.
    pub fn bytes(self) -> impl Iterator<Item = u8> {
        let front = self.front.map(|front| match front {
            Front::Old(beats) => [Word::OldBy.byte(), beats.get()],
            Front::FromMyStake(square) => [Word::FromMyStake.byte(), square_byte(square)],
        });
        front
            .into_iter()
            .flatten()
            .chain([self.word.byte()])
            .chain(self.operand.map(Operand::byte))
    }

    /// What stands in front.
    #[must_use]
    pub const fn front(self) -> Option<Front> {
        self.front
    }

    /// Its word.
    #[must_use]
    pub const fn word(self) -> Word {
        self.word
    }

    /// What its word called for.
    #[must_use]
    pub const fn operand(self) -> Option<Operand> {
        self.operand
    }

    /// Which ends may say it. Home alone says a Stake's news for it.
    #[must_use]
    pub const fn speakers(self) -> Speakers {
        match self.front {
            Some(Front::FromMyStake(_)) => Word::FromMyStake.speakers(),
            Some(Front::Old(_)) | None => self.word.speakers(),
        }
    }
}

/// The word `bytes` begin with and what follows, or `None` of no bytes.
fn heard(bytes: &[u8]) -> Result<Option<(Word, &[u8])>, Refused> {
    let Some((byte, rest)) = bytes.split_first() else {
        return Ok(None);
    };
    match Word::of(*byte) {
        Reading::Heard(word) => Ok(Some((word, rest))),
        Reading::Held(row) => Err(Refused::Held(row)),
        Reading::Void => Err(Refused::Void),
    }
}

/// What `word` calls for, read from the front of `bytes`, and what follows. `None`
/// where it calls for nothing or nothing is there.
fn called_for(word: Word, bytes: &[u8]) -> Result<(Option<Operand>, &[u8]), Refused> {
    let (Some(kind), Some((byte, rest))) = (word.calls_for(), bytes.split_first()) else {
        return Ok((None, bytes));
    };
    let operand = match kind {
        CallsFor::Square => Operand::Square(square_of(*byte)),
        CallsFor::Count => Operand::Count(NonZeroU8::new(*byte).ok_or(Refused::CountOfNone(word))?),
        CallsFor::Check => Operand::Check(*byte),
    };
    Ok((Some(operand), rest))
}

impl Operand {
    /// What it answers.
    #[must_use]
    pub const fn kind(self) -> CallsFor {
        match self {
            Operand::Square(_) => CallsFor::Square,
            Operand::Count(_) => CallsFor::Count,
            Operand::Check(_) => CallsFor::Check,
        }
    }

    /// Its byte.
    #[must_use]
    pub const fn byte(self) -> u8 {
        match self {
            Operand::Square(square) => square_byte(square),
            Operand::Count(count) => count.get(),
            Operand::Check(number) => number,
        }
    }
}

/// A square's byte on the link: its column from the west, then its row from the north.
#[must_use]
pub const fn square_byte(square: Square) -> u8 {
    // A square's number is its row from the south, then its column.
    let raw = square.raw();
    raw << 4 | (15 - (raw >> 4))
}

/// The square a byte of the link names: every byte names one.
#[must_use]
pub const fn square_of(byte: u8) -> Square {
    Square::from_raw((15 - (byte & 15)) << 4 | byte >> 4)
}

/// A pairing's number, counted for each seat.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct PairingNumber(pub u32);

/// How many notches the two ends of a pairing have spent.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct NotchesSpent(pub u32);

/// The first byte of what [`check`] sums. It parts the sum from a canonical encoding's,
/// which begins with its version, and from a fingerprint's, which begins with text.
const CHECK_FIRST_BYTE: u8 = 0xC4;

/// The check number of a radio report: the byte [`Word::True`] calls for.
///
/// `report` is the report as the canonical encoding writes it. Home works the number out
/// again from what it heard, so the encoding holds **only what a listener hears**, the
/// claimed sender included, and nothing the speaker alone knows. `beat` is the beat it was
/// said on, and `spent` the count of `pairing` **when it was made**.
///
/// A listener knows no such count, so nobody can steer a false report to a number. One
/// still fits by chance, once in 256.
///
/// It is the low byte of the project's one hash, over the first byte, the report and the
/// three numbers. They are last and of fixed width, so no two of its inputs run into each
/// other. It allocates nothing.
#[must_use]
pub fn check(report: &Enc, beat: Beat, pairing: PairingNumber, spent: NotchesSpent) -> u8 {
    let mut digest = StreamingDigest::new();
    digest.update(&[CHECK_FIRST_BYTE]);
    digest.update(report.as_bytes());
    for number in [beat.raw(), pairing.0, spent.0] {
        digest.update(&number.to_le_bytes());
    }
    let [low, ..] = digest.finish().to_le_bytes();
    low
}

const fn bit(byte: u8, place: u8) -> bool {
    byte >> place & 1 == 1
}

/// The bearing three bits name, clockwise from north.
const fn bearing(b2: bool, b1: bool, b0: bool) -> Aim {
    match (b2, b1, b0) {
        (false, false, false) => Aim::North,
        (false, false, true) => Aim::NorthEast,
        (false, true, false) => Aim::East,
        (false, true, true) => Aim::SouthEast,
        (true, false, false) => Aim::South,
        (true, false, true) => Aim::SouthWest,
        (true, true, false) => Aim::West,
        (true, true, true) => Aim::NorthWest,
    }
}

/// The eighths of a turn from north to `bearing`, clockwise.
const fn clockwise(bearing: Aim) -> u8 {
    match bearing {
        Aim::North => 0,
        Aim::NorthEast => 1,
        Aim::East => 2,
        Aim::SouthEast => 3,
        Aim::South => 4,
        Aim::SouthWest => 5,
        Aim::West => 6,
        Aim::NorthWest => 7,
    }
}

impl State {
    /// Its place in row 1.
    const fn place(self) -> u8 {
        match self {
            State::Quiet => 0x0,
            State::UnderAttack => 0x1,
            State::Breached => 0x2,
            State::Hurt => 0x3,
            State::Failing => 0x4,
            State::MayGoDark => 0x5,
            State::LitAgain => 0x6,
            State::Cut => 0x7,
            State::Whole => 0x8,
            State::Drowned => 0x9,
            State::InDoubt => 0xA,
            State::Scanned => 0xB,
            State::Hunted => 0xC,
            State::ShutIn => 0xD,
            State::Safe => 0xE,
            State::NearlySpent => 0xF,
        }
    }
}

impl Class {
    const fn of(high: bool, low: bool) -> Class {
        match (high, low) {
            (false, false) => Class::Scouts,
            (false, true) => Class::Raiders,
            (true, false) => Class::Drones,
            (true, true) => Class::Keybearer,
        }
    }

    const fn place(self) -> u8 {
        match self {
            Class::Scouts => 0,
            Class::Raiders => 1,
            Class::Drones => 2,
            Class::Keybearer => 3,
        }
    }
}

impl Work {
    const fn of(b2: bool, b1: bool, b0: bool) -> Work {
        match (b2, b1, b0) {
            (false, false, false) => Work::Stake,
            (false, false, true) => Work::Gun,
            (false, true, false) => Work::Mortar,
            (false, true, true) => Work::Mast,
            (true, false, false) => Work::Spire,
            (true, false, true) => Work::Spar,
            (true, true, false) => Work::StaticMast,
            (true, true, true) => Work::Other,
        }
    }

    const fn place(self) -> u8 {
        match self {
            Work::Stake => 0,
            Work::Gun => 1,
            Work::Mortar => 2,
            Work::Mast => 3,
            Work::Spire => 4,
            Work::Spar => 5,
            Work::StaticMast => 6,
            Work::Other => 7,
        }
    }
}

impl Whose {
    const fn of(second: bool) -> Whose {
        if second { Whose::Second } else { Whose::First }
    }

    const fn place(self) -> u8 {
        match self {
            Whose::First => 0,
            Whose::Second => 1,
        }
    }
}

impl Letter {
    /// Every letter, in order.
    pub fn all() -> impl Iterator<Item = Letter> {
        (0..16).map(Letter)
    }

    /// The code `number`, from 1 to 16, or `None` for any other.
    #[must_use]
    pub const fn of_number(number: u8) -> Option<Letter> {
        match number {
            1..=16 => Some(Letter(number - 1)),
            _ => None,
        }
    }

    /// Its number on screen, from 1 to 16.
    #[must_use]
    pub const fn number(self) -> u8 {
        self.0 + 1
    }
}

impl LastFour {
    /// The last four bits of `words`.
    #[must_use]
    pub const fn of(words: u32) -> LastFour {
        let [low, ..] = words.to_le_bytes();
        LastFour(low & 15)
    }

    /// The bits, 0 to 15.
    #[must_use]
    pub const fn raw(self) -> u8 {
        self.0
    }
}

impl Speakers {
    const fn of(forward: bool, home: bool, key: bool) -> Speakers {
        Speakers { forward, home, key }
    }

    /// No end.
    pub const NOBODY: Speakers = Speakers::of(false, false, false);
    /// Every end.
    pub const ALL: Speakers = Speakers::of(true, true, true);
    /// Forward ends alone.
    pub const FORWARD: Speakers = Speakers::of(true, false, false);
    /// Home alone.
    pub const HOME: Speakers = Speakers::of(false, true, false);
    /// The key alone.
    pub const KEY: Speakers = Speakers::of(false, false, true);
    /// Forward ends and home.
    pub const STAKES: Speakers = Speakers::of(true, true, false);
    /// Forward ends and the key.
    pub const NOT_HOME: Speakers = Speakers::of(true, false, true);
    /// Home and the key.
    pub const NOT_FORWARD: Speakers = Speakers::of(false, true, true);

    /// Whether `end` is one of them.
    #[must_use]
    pub const fn holds(self, end: End) -> bool {
        match end {
            End::Forward => self.forward,
            End::Home => self.home,
            End::Key => self.key,
        }
    }
}

impl fmt::Display for Word {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let how_many = |class: Class, many: bool| match (class, many) {
            (Class::Keybearer, false) => "alone",
            (Class::Keybearer, true) => "escorted",
            (_, false) => "few",
            (_, true) => "many",
        };
        f.write_str(match *self {
            Word::At => "I am at",
            Word::StillThere => "what I last told of is still there",
            Word::OldBy => "what follows is old by this many beats",
            Word::Strike => "strike my last sentence",
            Word::AndMore => "and more: where I said few, read many",
            Word::AllTold => "all told: I have nothing waiting",
            Word::Unsaid => "some of my words waited too long and went unsaid",
            Word::FromMyStake => "from my Stake at",
            Word::IAm(state) => return state.fmt(f),
            Word::Machines { class, many, whose } => {
                return write!(f, "{class}, {}, {whose}", how_many(class, many));
            }
            Word::Works { work, whose } => return write!(f, "{work}, {whose}"),
            Word::Gone { work, whose } => return write!(f, "gone: {work}, {whose}"),
            Word::Go(letter) => return write!(f, "go {}", letter.number()),
            Word::NotYet(letter) => return write!(f, "not yet {}", letter.number()),
            Word::True => "true: my last radio report",
            Word::NotMine => "I said nothing by radio on the beat when I queued this",
            Word::BelieveNothing => "believe nothing by radio in my name until a hand comes",
            Word::Voices => "voices crossed at",
            Word::Guns => "guns heard at",
            Word::KeybearersVoice => "a voice with a Keybearer's signature crossed at",
            Word::Static => "static's source crossed at",
            Word::AirClear => "the air is clear again",
            Word::Strangers {
                class,
                many,
                bearing,
            } => {
                let way = match bearing {
                    Aim::North => "north",
                    Aim::NorthEast => "north-east",
                    Aim::East => "east",
                    Aim::SouthEast => "south-east",
                    Aim::South => "south",
                    Aim::SouthWest => "south-west",
                    Aim::West => "west",
                    Aim::NorthWest => "north-west",
                };
                return write!(f, "{class}, {}, to my {way}", how_many(class, many));
            }
            Word::CheckIn(count) => {
                return write!(
                    f,
                    "check-in: the last four bits of my count of words since the last check-in are {:04b}",
                    count.0
                );
            }
        })
    }
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            State::Quiet => "I am quiet: nothing to tell",
            State::UnderAttack => "I am under attack",
            State::Breached => "I am breached: a wall of mine is down",
            State::Hurt => "I am hurt: my core is below half",
            State::Failing => "I am failing: I expect to fall",
            State::MayGoDark => "I may go dark soon",
            State::LitAgain => "I am lit again",
            State::Cut => "I am cut: my cable is cut",
            State::Whole => "I am whole again: my cable is mended",
            State::Drowned => "I am drowned in static",
            State::InDoubt => "I am in doubt: a stranger's hand was seen at my machines",
            State::Scanned => "I am scanned, and clean",
            State::Hunted => "I am hunted: strangers are closing on me",
            State::ShutIn => "I am shut in: I have no way out",
            State::Safe => "I am safe again",
            State::NearlySpent => {
                "I am nearly spent: only the notches kept back for go-codes are left"
            }
        })
    }
}

impl fmt::Display for Class {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Class::Scouts => "scouts",
            Class::Raiders => "raiders",
            Class::Drones => "drones",
            Class::Keybearer => "a Keybearer",
        })
    }
}

impl fmt::Display for Work {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Work::Stake => "a Stake",
            Work::Gun => "a gun",
            Work::Mortar => "a mortar",
            Work::Mast => "a Mast",
            Work::Spire => "a Spire",
            Work::Spar => "a Link spar",
            Work::StaticMast => "a Static Mast",
            Work::Other => "other works: a tap, a House, a post",
        })
    }
}

impl fmt::Display for Whose {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Whose::First => "the first stranger's",
            Whose::Second => "the second stranger's",
        })
    }
}

impl fmt::Display for Row {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Row::Relays => "held for relays",
            Row::Warnings => "held for S5's warnings",
            Row::Roster => "held for S5's roster and captivity",
            Row::Beams => "held for later relays, satellite passes and beams",
            Row::Nothing => "held for nothing yet",
        })
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (word, why) = match *self {
            Refused::Empty => return f.write_str("no byte is no sentence"),
            Refused::TooLong => return write!(f, "a sentence has at most {LONGEST} bytes"),
            Refused::Held(row) => return write!(f, "a byte with no word: it is {row}"),
            Refused::Void => return f.write_str("a void byte is no word"),
            Refused::NotBeforeM9(word) => (word, "waits for M9"),
            Refused::NoOperand(word) => (word, "has not the byte it calls for"),
            Refused::Needless(word) => (word, "has more behind it than it calls for"),
            Refused::WrongOperand(word) => (word, "calls for another kind of byte"),
            Refused::CountOfNone(word) => (word, "counts none"),
            Refused::NothingBehind(word) => (word, "has no word behind it"),
            Refused::OnlyInFront(word) => (word, "stands only in front of another"),
            Refused::NeverOld(word) => (word, "takes no age"),
            Refused::NotPassedOn(word) => (word, "is not passed on as a Stake's"),
        };
        write!(f, "the word {:02X} ({word}) {why}", word.byte())
    }
}

impl std::error::Error for Refused {}
