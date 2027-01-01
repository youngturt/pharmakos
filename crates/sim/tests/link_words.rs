// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The link's 256 words (M8's `link0`; `docs/design/m8-plan-link.md`, section 4).
//!
//! This file also **produces** `<target>/golden/link/words/actual.words.txt`, which
//! `cargo xtask ci`'s `golden` step compares with the committed
//! `tests/golden/link/words/expected.words.txt`. It is laid out as
//! `docs/design/signals.md`'s appendix A is, to be held beside it.

#![allow(
    clippy::expect_used,
    reason = "clippy.toml sets allow-expect-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A panic is this file's failure report: a panic lint, not a determinism lint (AGENTS.md section 5)."
)]

use core::fmt::Write as _;
use core::num::NonZeroU8;
use std::collections::BTreeSet;
use std::path::PathBuf;

use pharmakos_sim::air::{Aim, Grid, Square};
use pharmakos_sim::encoding::{Enc, digest};
use pharmakos_sim::link::words::{
    CallsFor, Class, End, Family, Front, LONGEST, LastFour, Letter, NotchesSpent, Operand,
    PairingNumber, Reading, Refused, Row, Sentence, Speakers, State, Whose, Word, Work, check,
    square_byte, square_of,
};
use pharmakos_sim::math::quantity::Tick;
use pharmakos_sim::voice::{BEAT_TICKS, Beat, BeatTicks};

fn words() -> impl Iterator<Item = (u8, Word)> {
    (0..=u8::MAX).filter_map(|byte| match Word::of(byte) {
        Reading::Heard(word) => Some((byte, word)),
        Reading::Held(_) | Reading::Void => None,
    })
}

fn word(byte: u8) -> Word {
    match Word::of(byte) {
        Reading::Heard(word) => word,
        other => panic!("{byte:02X} is no word: {other:?}"),
    }
}

fn n(count: u8) -> NonZeroU8 {
    NonZeroU8::new(count).expect("a count of some")
}

/// An operand `word` calls for, where it calls for one.
fn fitting(word: Word) -> Option<Operand> {
    word.calls_for().map(|kind| match kind {
        CallsFor::Square => Operand::Square(square_of(0xC6)),
        CallsFor::Count => Operand::Count(n(3)),
        CallsFor::Check => Operand::Check(201),
    })
}

fn read(bytes: &[u8]) -> Sentence {
    Sentence::read(bytes).unwrap_or_else(|why| panic!("{bytes:02X?}: {why}"))
}

// ---------------------------------------------------------------------------
// The list
// ---------------------------------------------------------------------------

#[test]
fn the_list_is_192_62_and_2() {
    let count =
        |wanted: fn(Reading) -> bool| (0..=u8::MAX).filter(|byte| wanted(Word::of(*byte))).count();
    assert_eq!(count(|read| matches!(read, Reading::Heard(_))), 192);
    assert_eq!(count(|read| matches!(read, Reading::Held(_))), 62);
    assert_eq!(count(|read| matches!(read, Reading::Void)), 2);
}

/// Every word is said by one byte alone, and that byte says it.
#[test]
fn every_byte_reads_back_as_itself() {
    for (byte, word) in words() {
        assert_eq!(word.byte(), byte, "{byte:02X} ({word}) has another byte");
        assert!(
            words().all(|(other, same)| other == byte || same != word),
            "two bytes say {word}"
        );
    }
}

/// One byte of each group, in the appendix's own numbers: that a byte comes back as
/// itself does not say that it means the right thing.
#[test]
fn each_group_lies_as_appendix_a_has_it() {
    let machines = |class, many, whose| Word::Machines { class, many, whose };
    let strangers = |class, many, bearing| Word::Strangers {
        class,
        many,
        bearing,
    };
    let (first, second) = (Whose::First, Whose::Second);
    let wanted = [
        (0x21, machines(Class::Scouts, false, second)),
        (0x26, machines(Class::Raiders, true, first)),
        (0x28, machines(Class::Drones, false, first)),
        (0x2F, machines(Class::Keybearer, true, second)),
        (
            0x31,
            Word::Works {
                work: Work::Stake,
                whose: second,
            },
        ),
        (
            0x32,
            Word::Works {
                work: Work::Gun,
                whose: first,
            },
        ),
        (
            0x34,
            Word::Works {
                work: Work::Mortar,
                whose: first,
            },
        ),
        (
            0x3A,
            Word::Works {
                work: Work::Spar,
                whose: first,
            },
        ),
        (
            0x3D,
            Word::Works {
                work: Work::StaticMast,
                whose: second,
            },
        ),
        (
            0x46,
            Word::Gone {
                work: Work::Mast,
                whose: first,
            },
        ),
        (
            0x49,
            Word::Gone {
                work: Work::Spire,
                whose: second,
            },
        ),
        (
            0x4E,
            Word::Gone {
                work: Work::Other,
                whose: first,
            },
        ),
        (
            0x50,
            Word::Go(Letter::of_number(1).expect("the first code")),
        ),
        (
            0x6F,
            Word::NotYet(Letter::of_number(16).expect("the last code")),
        ),
        (0x81, strangers(Class::Scouts, false, Aim::NorthEast)),
        (0x8B, strangers(Class::Scouts, true, Aim::SouthEast)),
        (0x90, strangers(Class::Raiders, false, Aim::North)),
        (0x9A, strangers(Class::Raiders, true, Aim::East)),
        (0xA4, strangers(Class::Drones, false, Aim::South)),
        (0xAF, strangers(Class::Drones, true, Aim::NorthWest)),
        (0xB5, strangers(Class::Keybearer, false, Aim::SouthWest)),
        (0xBE, strangers(Class::Keybearer, true, Aim::West)),
        (0xC5, Word::CheckIn(LastFour::of(5 + 16))),
    ];
    for (byte, meaning) in wanted {
        assert_eq!(Word::of(byte), Reading::Heard(meaning), "{byte:02X}");
        assert_eq!(meaning.byte(), byte);
    }
}

#[test]
fn held_and_void_are_not_words() {
    let held = [
        (0x09..=0x0F, Row::Relays),
        (0x78..=0x7F, Row::Warnings),
        (0xD0..=0xDF, Row::Roster),
        (0xE0..=0xEF, Row::Beams),
        (0xF0..=0xFE, Row::Nothing),
    ];
    for (bytes, row) in held {
        for byte in bytes {
            assert_eq!(Word::of(byte), Reading::Held(row), "{byte:02X}");
            assert_eq!(Sentence::read(&[byte]), Err(Refused::Held(row)));
            assert_eq!(Sentence::read(&[0x03, 1, byte]), Err(Refused::Held(row)));
        }
    }
    for byte in [0x00, 0xFF] {
        assert_eq!(Word::of(byte), Reading::Void, "{byte:02X}");
        for bytes in [&[byte][..], &[byte, 0x11], &[0x03, 1, byte]] {
            assert_eq!(Sentence::read(bytes), Err(Refused::Void), "{bytes:02X?}");
        }
    }
}

#[test]
fn every_word_has_a_family_or_is_the_lines_own() {
    for (byte, word) in words() {
        let wanted = match byte {
            0x01..=0x08 | 0x1F => None,
            0x10..=0x1E => Some(Family::IAm),
            0x20..=0x2F | 0x80..=0xBF => Some(Family::Strangers),
            0x30..=0x4F => Some(Family::Works),
            0x50..=0x6F => Some(Family::GoCodes),
            0x70..=0x72 => Some(Family::Vouching),
            0x73..=0x77 => Some(Family::Heard),
            0xC0..=0xCF => Some(Family::CheckIn),
            _ => panic!("{byte:02X} is no word"),
        };
        assert_eq!(word.family(), wanted, "{byte:02X} ({word})");
    }
}

/// A word that waits for M9 is said by nobody, and every other by somebody.
#[test]
fn nobody_says_a_word_that_waits() {
    for (byte, word) in words() {
        assert_eq!(
            word.speakers() == Speakers::NOBODY,
            word.waits_for_m9(),
            "{byte:02X} ({word})"
        );
    }
}

/// A code's number is one more than its place, and no number outside 1 to 16 is one.
#[test]
fn a_code_has_a_number_from_1_to_16() {
    let numbers: Vec<u8> = Letter::all().map(Letter::number).collect();
    assert_eq!(numbers, (1..=16).collect::<Vec<u8>>());
    for number in 0..=u8::MAX {
        assert_eq!(
            Letter::of_number(number).map(Letter::number),
            (1..=16).contains(&number).then_some(number)
        );
    }
    assert_eq!(LastFour::of(0x1234_567B).raw(), 0xB);
}

/// `C6` is column C from the west, row 6 from the north. The map's `y` runs north.
#[test]
fn a_squares_byte_reads_as_it_is_named_on_screen() {
    let grid = Grid::of(512, 512).expect("a map of whole squares");
    let at = |x, y| grid.square_at(x, y).map(square_byte);
    assert_eq!(at(0, 511), Some(0x00), "the north-west corner");
    assert_eq!(at(511, 511), Some(0xF0), "the north-east corner");
    assert_eq!(at(0, 0), Some(0x0F), "the south-west corner");
    assert_eq!(at(511, 0), Some(0xFF), "the south-east corner");
    assert_eq!(square_of(0xC6), Square::from_raw(156));
    for byte in 0..=u8::MAX {
        assert_eq!(square_byte(square_of(byte)), byte);
    }
}

// ---------------------------------------------------------------------------
// Sentences
// ---------------------------------------------------------------------------

#[test]
fn a_word_that_calls_for_a_square_is_refused_without_one() {
    let mut called = 0;
    for (byte, word) in words().filter(|(_, word)| !word.waits_for_m9() && !word.is_a_front()) {
        let Some(kind) = word.calls_for() else {
            assert!(Sentence::of(None, word, None).is_ok(), "{word}");
            assert_eq!(
                Sentence::of(None, word, Some(Operand::Check(1))),
                Err(Refused::Needless(word))
            );
            assert_eq!(Sentence::read(&[byte, 1]), Err(Refused::Needless(word)));
            continue;
        };
        called += usize::from(kind == CallsFor::Square);
        assert_eq!(
            Sentence::of(None, word, None),
            Err(Refused::NoOperand(word))
        );
        assert_eq!(Sentence::read(&[byte]), Err(Refused::NoOperand(word)));
        assert_eq!(Sentence::read(&[byte, 1, 1]), Err(Refused::Needless(word)));
        for operand in [
            Operand::Square(Square::FIRST),
            Operand::Count(n(1)),
            Operand::Check(1),
        ] {
            let made = Sentence::of(None, word, Some(operand));
            if operand.kind() == kind {
                assert!(made.is_ok(), "{word}: {made:?}");
            } else {
                assert_eq!(made, Err(Refused::WrongOperand(word)));
            }
        }
    }
    // `01`, rows 2, 3 and 4 less the Static Mast's four, and `73` to `75`.
    assert_eq!(called, 1 + 48 - 4 + 3);
}

/// Every two bytes, and every three and four behind a front, are refused or come back
/// as they went in; and five never pass. How many pass is the plan's own count.
#[test]
fn no_sentence_is_longer_than_four_bytes() {
    let mut longest = 0;
    let mut look = |bytes: &[u8]| {
        let mut taken = 0_u32;
        if let Ok(sentence) = Sentence::read(bytes) {
            let back: Vec<u8> = sentence.bytes().collect();
            assert_eq!(back, bytes, "{sentence:?}");
            assert_eq!(
                Sentence::of(sentence.front(), sentence.word(), sentence.operand()),
                Ok(sentence)
            );
            longest = longest.max(back.len());
            taken = 1;
        }
        taken
    };
    let (mut one, mut two, mut three, mut four) = (0, 0, 0, 0);
    for a in 0..=u8::MAX {
        one += look(&[a]);
        for b in 0..=u8::MAX {
            two += look(&[a, b]);
            for front in [0x03, 0x08] {
                three += look(&[front, a, b]);
                look(&[front, a, b, 0xC6]);
            }
            four += look(&[0x03, 1, a, b]);
        }
    }
    // Row 1 less `19`, both rows of codes, the bearings, and `02`, `04`, `05` and `06`.
    assert_eq!(one, 15 + 32 + 64 + 4);
    // A word and its square (`01`, 44 of rows 2 to 4, `73` to `75`); `07` and a count of
    // some; `70` and any number.
    assert_eq!(two, 48 * 256 + 255 + 256);
    // An age of some before row 1 less `19` and `1F`, a code or a bearing; any square
    // before one of the ten a Stake's news has, or a bearing.
    assert_eq!(three, (14 + 32 + 64) * 255 + (10 + 64) * 256);
    // One age before a word and its square, `01` apart.
    assert_eq!(four, 47 * 256);
    assert_eq!(longest, LONGEST);
    assert_eq!(longest, 4);
    for byte in 0..=u8::MAX {
        assert_eq!(
            Sentence::read(&[0x03, 8, byte, 0x4B, 0x4B]),
            Err(Refused::TooLong)
        );
    }
    assert_eq!(Sentence::read(&[]), Err(Refused::Empty));
    // No parts make a longer one than bytes do.
    for (_, word) in words() {
        for front in [
            None,
            Some(Front::Old(n(255))),
            Some(Front::FromMyStake(Square::FIRST)),
        ] {
            if let Ok(sentence) = Sentence::of(front, word, fitting(word)) {
                let bytes: Vec<u8> = sentence.bytes().collect();
                assert_eq!(Sentence::read(&bytes), Ok(sentence));
            }
        }
    }
}

/// `08` and `03` are never together, and what may stand behind `08` is what makes sense
/// of its speaker alone.
#[test]
fn from_my_stake_takes_no_age() {
    let from = word(0x08);
    assert_eq!(
        Sentence::read(&[0x03, 1, 0x08, 0xC6]),
        Err(Refused::OnlyInFront(from))
    );
    assert_eq!(
        Sentence::read(&[0x08, 0xC6, 0x03, 1]),
        Err(Refused::OnlyInFront(word(0x03)))
    );
    assert_eq!(
        Sentence::read(&[0x03, 1, 0x08, 0xC6, 0x11]),
        Err(Refused::TooLong)
    );
    assert_eq!(Sentence::read(&[0x08]), Err(Refused::NoOperand(from)));
    assert_eq!(
        Sentence::read(&[0x08, 0xC6]),
        Err(Refused::NothingBehind(from))
    );
    let stake = Some(Front::FromMyStake(square_of(0xC6)));
    for (byte, word) in words().filter(|(_, word)| !word.waits_for_m9() && !word.is_a_front()) {
        let made = Sentence::of(stake, word, fitting(word));
        if matches!(byte, 0x11..=0x18 | 0x1B | 0x1E | 0x80..=0xBF) {
            let sentence = made.unwrap_or_else(|why| panic!("{why}"));
            assert_eq!(sentence.speakers(), Speakers::HOME, "home alone passes on");
            assert_eq!(sentence.bytes().count(), 3);
        } else {
            assert_eq!(made, Err(Refused::NotPassedOn(word)), "{byte:02X}");
        }
    }
}

/// An age stands before news, and not before the line's own words or a check number.
#[test]
fn an_age_stands_only_before_news() {
    assert_eq!(
        Sentence::read(&[0x03, 1]),
        Err(Refused::NothingBehind(word(0x03)))
    );
    for byte in [0x03, 0x07] {
        assert_eq!(
            Sentence::read(&[byte, 0]),
            Err(Refused::CountOfNone(word(byte)))
        );
    }
    for (byte, word) in words().filter(|(_, word)| !word.waits_for_m9() && !word.is_a_front()) {
        let made = Sentence::of(Some(Front::Old(n(2))), word, fitting(word));
        if matches!(byte, 0x01..=0x07 | 0x1F | 0x70) {
            assert_eq!(made, Err(Refused::NeverOld(word)), "{byte:02X}");
        } else {
            let sentence = made.unwrap_or_else(|why| panic!("{why}"));
            assert_eq!(
                sentence.speakers(),
                word.speakers(),
                "an age changes nobody's right"
            );
        }
    }
}

#[test]
fn m9s_words_are_refused_by_name() {
    let waiting: BTreeSet<u8> = words()
        .filter(|(_, word)| word.waits_for_m9())
        .map(|(byte, _)| byte)
        .collect();
    let wanted: BTreeSet<u8> = [
        0x19, 0x3C, 0x3D, 0x4C, 0x4D, 0x71, 0x72, 0x76, 0x77, 0xC0, 0xC1, 0xC2, 0xC3, 0xC4, 0xC5,
        0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xCB, 0xCC, 0xCD, 0xCE, 0xCF,
    ]
    .into();
    assert_eq!(waiting, wanted);
    for byte in waiting {
        let word = word(byte);
        let refused = Err(Refused::NotBeforeM9(word));
        assert_eq!(Sentence::of(None, word, fitting(word)), refused);
        // Whatever else is wrong, the word is named.
        for bytes in [&[byte][..], &[byte, 0xC6], &[0x03, 1, byte], &[8, 0, byte]] {
            assert_eq!(Sentence::read(bytes), refused, "{bytes:02X?}");
        }
    }
    assert_eq!(
        Refused::NotBeforeM9(word(0x77)).to_string(),
        "the word 77 (the air is clear again) waits for M9"
    );
}

/// `signals.md`'s eleven worked rows.
#[test]
fn the_worked_sentences_read_as_written() {
    let bare = |word| Sentence::of(None, word, None).expect("a word alone");
    let under_attack = Word::IAm(State::UnderAttack);
    let raiders_east = Word::Strangers {
        class: Class::Raiders,
        many: true,
        bearing: Aim::East,
    };
    // 1 and 2
    assert_eq!(read(&[0x11]), bare(under_attack));
    assert_eq!(read(&[0x9A]), bare(raiders_east));
    // 3: three sentences
    assert_eq!(
        [0x11, 0x9A, 0x1F].map(|byte| read(&[byte])),
        [under_attack, raiders_east, Word::IAm(State::NearlySpent)].map(bare)
    );
    assert_eq!(
        Sentence::read(&[0x11, 0x9A, 0x1F]),
        Err(Refused::Needless(under_attack)),
        "one reading takes one sentence"
    );
    // 4
    assert_eq!(
        Ok(read(&[0x70, 0xC9])),
        Sentence::of(None, Word::True, Some(Operand::Check(201)))
    );
    // 5: M9's
    assert_eq!(
        Sentence::read(&[0x71]),
        Err(Refused::NotBeforeM9(Word::NotMine))
    );
    // 6: column A from the west, row 7 from the north
    let a7 = Square::from_raw((15 - 7) * 16 + 10);
    assert_eq!(
        Ok(read(&[0x01, 0xA7])),
        Sentence::of(None, Word::At, Some(Operand::Square(a7)))
    );
    assert_eq!(
        read(&[0xB5]),
        bare(Word::Strangers {
            class: Class::Keybearer,
            many: false,
            bearing: Aim::SouthWest,
        })
    );
    // 7: M9's
    let static_mast = Word::Works {
        work: Work::StaticMast,
        whose: Whose::Second,
    };
    assert_eq!(
        Sentence::read(&[0x3D, 0xC6]),
        Err(Refused::NotBeforeM9(static_mast))
    );
    // 8: column 4, row B from the north
    let raiders = Word::Machines {
        class: Class::Raiders,
        many: true,
        whose: Whose::First,
    };
    let square = Square::from_raw((15 - 11) * 16 + 4);
    assert_eq!(
        Ok(read(&[0x03, 0x08, 0x26, 0x4B])),
        Sentence::of(
            Some(Front::Old(n(8))),
            raiders,
            Some(Operand::Square(square))
        )
    );
    // 9
    let four = Letter::of_number(4).expect("the fourth code");
    assert_eq!(read(&[0x53]), bare(Word::Go(four)));
    // 10: M9's
    assert_eq!(
        Sentence::read(&[0xC5]),
        Err(Refused::NotBeforeM9(Word::CheckIn(LastFour::of(5))))
    );
    // 11
    assert_eq!(
        Ok(read(&[0x07, 0x03])),
        Sentence::of(None, Word::Unsaid, Some(Operand::Count(n(3))))
    );
    // The plan's own, for question 1: B4 is under attack, passed on by home.
    assert_eq!(
        Ok(read(&[0x08, 0xC6, 0x11])),
        Sentence::of(
            Some(Front::FromMyStake(square_of(0xC6))),
            under_attack,
            None
        )
    );
}

// ---------------------------------------------------------------------------
// The check number
// ---------------------------------------------------------------------------

fn report(things: &[u32]) -> Enc {
    let mut enc = Enc::default();
    for thing in things {
        enc.u32(*thing);
    }
    enc
}

fn beat(number: u32) -> Beat {
    Beat::at(Tick::new(number * BEAT_TICKS), BeatTicks::MEASURED)
}

/// Each of the four moves the number: over 256 values of one alone, no fewer than 120
/// numbers come (a fair draw gives about 162). And the sum is the one written down, to
/// the byte: both ends work it out, so it may never change within a match.
#[test]
fn the_check_number_moves_with_the_beat_and_the_count() {
    let said = report(&[7, 11]);
    let (pairing, spent) = (PairingNumber(3), NotchesSpent(52));
    let spread = |number: &dyn Fn(u32) -> u8| (0..256).map(number).collect::<BTreeSet<u8>>().len();
    let moved = [
        ("beat", spread(&|i| check(&said, beat(i), pairing, spent))),
        (
            "count",
            spread(&|i| check(&said, beat(9), pairing, NotchesSpent(i))),
        ),
        (
            "pairing",
            spread(&|i| check(&said, beat(9), PairingNumber(i), spent)),
        ),
        (
            "report",
            spread(&|i| check(&report(&[7, i]), beat(9), pairing, spent)),
        ),
    ];
    for (what, numbers) in moved {
        assert!(numbers >= 120, "the {what} gives {numbers} numbers");
    }

    // The first byte, the encoding's version, 7, 11, then beat 9, pairing 3, 52 spent.
    let mut bytes = vec![0xC4, 1];
    for number in [7_u32, 11, 9, 3, 52] {
        bytes.extend_from_slice(&number.to_le_bytes());
    }
    let [low, ..] = digest(&bytes).to_le_bytes();
    assert_eq!(check(&said, beat(9), pairing, spent), low);
    assert_eq!(low, 0x1B, "the pinned number");
}

// ---------------------------------------------------------------------------
// The golden
// ---------------------------------------------------------------------------

fn repo_root() -> PathBuf {
    PathBuf::from("..").join("..")
}

/// The cargo target directory: `<target>/<profile>/deps/<test exe>`.
fn target_dir() -> PathBuf {
    let exe = std::env::current_exe().expect("this test's own path");
    exe.ancestors()
        .nth(3)
        .expect("a test runs from under the target directory")
        .to_path_buf()
}

/// The appendix's heading over `byte`, where one begins.
fn heading(byte: u8) -> Option<&'static str> {
    Some(match byte {
        0x00 => "Row 0: the line itself",
        0x10 => "Row 1: I am",
        0x20 => "Row 2: machines at a square",
        0x30 => "Row 3: works at a square",
        0x40 => "Row 4: the same works, gone from a square",
        0x50 => "Row 5: go",
        0x60 => "Row 6: not yet",
        0x70 => "Row 7: vouching and warning",
        0x80 => "Row 8: scouts in my sight, that way",
        0x90 => "Row 9: raiders in my sight, that way",
        0xA0 => "Row A: drones in my sight, that way",
        0xB0 => "Row B: a Keybearer in my sight, that way",
        0xC0 => "Row C: the check-in",
        0xD0 => "Row D: held",
        0xE0 => "Row E: held",
        0xF0 => "Row F: held, and the other void",
        _ => return None,
    })
}

fn family(family: Option<Family>) -> &'static str {
    match family {
        None => "the line's own",
        Some(Family::GoCodes) => "go and not yet",
        Some(Family::CheckIn) => "check-in",
        Some(Family::IAm) => "I am",
        Some(Family::Vouching) => "true, and not mine",
        Some(Family::Strangers) => "strangers in sight",
        Some(Family::Works) => "works, and gone",
        Some(Family::Heard) => "voices and guns",
    }
}

fn speakers(speakers: Speakers) -> String {
    let ends = [
        (End::Forward, "forward"),
        (End::Home, "home"),
        (End::Key, "key"),
    ];
    let named: Vec<&str> = ends
        .into_iter()
        .filter(|(end, _)| speakers.holds(*end))
        .map(|(_, name)| name)
        .collect();
    if named.is_empty() {
        "nobody yet".to_owned()
    } else {
        named.join(", ")
    }
}

fn calls_for(kind: Option<CallsFor>) -> &'static str {
    match kind {
        None => "-",
        Some(CallsFor::Square) => "a square",
        Some(CallsFor::Count) => "a count",
        Some(CallsFor::Check) => "a check number",
    }
}

fn listing() -> String {
    let yes = |may: bool| if may { "yes" } else { "-" };
    let mut out = String::from(
        "# The link's 256 words. tests/golden/link/README.md says how to read this.\n",
    );
    let mut line = |cells: [&str; 8]| {
        let [byte, meaning, calls, family, said, old, stake, taken] = cells;
        writeln!(
            out,
            "{byte:<5} {meaning:<84} {calls:<15} {family:<19} {said:<19} {old:<6} {stake:<9} {taken}"
        )
        .expect("writing to a string");
    };
    for byte in 0..=u8::MAX {
        if let Some(row) = heading(byte) {
            line(["", "", "", "", "", "", "", ""]);
            line(["#", row, "", "", "", "", "", ""]);
            line([
                "# ",
                "meaning",
                "calls for",
                "family",
                "said by",
                "age",
                "by Stake",
                "taken",
            ]);
        }
        let name = format!("{byte:02X}");
        match Word::of(byte) {
            Reading::Heard(word) => {
                let taken = if word.waits_for_m9() {
                    "from M9"
                } else if word.is_a_front() {
                    "in front"
                } else {
                    "now"
                };
                let open = Sentence::of(None, word, fitting(word)).is_ok();
                assert_eq!(open, taken == "now", "{name}");
                line([
                    &name,
                    &word.to_string(),
                    calls_for(word.calls_for()),
                    family(word.family()),
                    &speakers(word.speakers()),
                    yes(open && word.can_be_old()),
                    yes(open && word.can_be_a_stakes()),
                    taken,
                ]);
            }
            Reading::Held(row) => {
                line([&name, &row.to_string(), "-", "-", "-", "-", "-", "never"]);
            }
            Reading::Void => line([&name, "void", "-", "-", "-", "-", "-", "never"]),
        }
    }
    let lines: Vec<&str> = out.lines().map(str::trim_end).collect();
    lines.join("\n") + "\n"
}

#[test]
fn the_word_list_is_the_committed_one() {
    let fresh = listing();
    let dir = target_dir().join("golden").join("link").join("words");
    std::fs::create_dir_all(&dir).expect("the fresh golden's folder");
    std::fs::write(dir.join("actual.words.txt"), &fresh).expect("writing actual.words.txt");
    let path = repo_root()
        .join("tests")
        .join("golden")
        .join("link")
        .join("words")
        .join("expected.words.txt");
    let committed = std::fs::read_to_string(&path).expect("the committed word list");
    assert_eq!(
        committed, fresh,
        "the word list moved. tests/golden/link/README.md says what that means; hold the fresh \
         file beside appendix A before `cargo xtask golden --bless`"
    );
}
