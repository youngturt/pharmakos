// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The match's sounds, made from code (the watch pass's W3, decisions-log item 282): no sound
//! file is fetched or shipped, so no licence question arises (section 2.7, item 3 named
//! synthesiser output, `sfxr`'s and `ChipTone`'s, among its sources; a recorded CC0 or CC-BY sound
//! may replace any of them later).
//!
//! **Whole numbers only.** Every wave is made with integer arithmetic: a sine from a rational
//! approximation, noise from a seeded xorshift, envelopes and filters in fixed point. So a
//! sound is the same bytes on every system, and `tests` pins each one by its digest: a change
//! to a recipe is a change someone meant. A wave is 16-bit signed mono, little-endian, at
//! [`RATE`] samples a second, the layout Godot's `AudioStreamWAV` plays as `FORMAT_16_BITS`.
//!
//! Each sound is a [`Recipe`]: a list of [`Voice`]s mixed together, each a tone or a noise with
//! a pitch sweep, an rise, a decay and a start, and the sound scaled so its loudest sample is
//! its recipe's `peak`, so how loud the sounds are against each other is written in the recipes.
//! A square is built from its odd harmonics below the highest pitch the rate can carry, so it
//! does not fold back as a false tone. The recipes are data ([`BANK`]); one outside the
//! [`Limits`] is refused with a [`SynthError`], never clamped.

/// Samples a second.
pub const RATE: u32 = 44_100;

/// Full scale of a 16-bit sample.
const FULL: i64 = 32_767;

/// A phase turn: 2^16 steps.
const TURN: u32 = 1 << 16;

/// Half a phase turn.
const HALF_TURN: u32 = 1 << 15;

/// The most odd harmonics a square is built from.
const MAX_HARMONICS: i64 = 15;

/// What every recipe stays within, so its arithmetic stays far inside an `i64`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Limits {
    /// The longest a voice lasts, start, rise and decay together, in milliseconds.
    pub longest_ms: u32,
    /// The highest pitch, in hertz.
    pub highest_hz: u32,
}

/// What every recipe stays within.
pub const LIMITS: Limits = Limits {
    longest_ms: 5_000,
    highest_hz: 12_000,
};

/// What a voice sounds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// A sine.
    Sine,
    /// A square, for a buzz or a metallic ring, from its odd harmonics.
    Square,
    /// Noise, smoothed twice by a one-pole low-pass whose weight is `smooth` in 1/65536ths (a
    /// small weight is a dull rumble, a large one a hiss).
    Noise {
        /// The low-pass weight, in 1/65536ths of the way to each new sample.
        smooth: u16,
    },
}

/// One voice of a sound.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Voice {
    /// What it sounds.
    pub source: Source,
    /// Its pitch at its start, in hertz; a noise ignores it.
    pub from_hz: u32,
    /// Its pitch at its end, in hertz; a noise ignores it.
    pub to_hz: u32,
    /// When it starts, in milliseconds from the sound's start.
    pub start_ms: u32,
    /// How long it rises to its loudest, in milliseconds: at least one.
    pub rise_ms: u32,
    /// How long it lasts after its rise, falling to silence, in milliseconds: at least one.
    pub decay_ms: u32,
    /// Its loudness at its loudest against the sound's other voices, in 1/1000ths.
    pub level: u32,
}

/// A sound: its name, its voices and how loud it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Recipe {
    /// The name the cues and the client use: how it sounds, never a word of the game.
    pub name: &'static str,
    /// Its loudest sample, in 1/1000ths of full scale.
    pub peak: u32,
    /// Its voices, mixed.
    pub voices: &'static [Voice],
    /// The noise's seed, so two sounds' noises differ.
    pub seed: u32,
}

/// A tone voice.
const fn tone(
    source: Source,
    from_hz: u32,
    to_hz: u32,
    start_ms: u32,
    rise_ms: u32,
    decay_ms: u32,
    level: u32,
) -> Voice {
    Voice {
        source,
        from_hz,
        to_hz,
        start_ms,
        rise_ms,
        decay_ms,
        level,
    }
}

/// A noise voice.
const fn noise(smooth: u16, start_ms: u32, rise_ms: u32, decay_ms: u32, level: u32) -> Voice {
    tone(
        Source::Noise { smooth },
        0,
        0,
        start_ms,
        rise_ms,
        decay_ms,
        level,
    )
}

/// The sounds, loudest first: a kill, a blast, a shot, a hit.
///
/// PLACEHOLDER: the sounds' recipes and loudness — OWNER, at the watch pass's demo.
pub const BANK: &[Recipe] = &[
    // A gun firing: a sharp crack, a body and a falling thump.
    Recipe {
        name: "shot",
        peak: 800,
        seed: 0x5107_0001,
        voices: &[
            noise(30_000, 0, 2, 70, 700),
            tone(Source::Sine, 340, 150, 0, 2, 90, 600),
            tone(Source::Sine, 190, 55, 0, 3, 140, 500),
        ],
    },
    // Something struck: a short metallic ring over a click.
    Recipe {
        name: "hit",
        peak: 560,
        seed: 0x5107_0002,
        voices: &[
            tone(Source::Square, 1_180, 860, 0, 2, 70, 400),
            noise(42_000, 0, 1, 30, 700),
        ],
    },
    // A shell or a charge going off: a rumbling burst with a body.
    Recipe {
        name: "blast",
        peak: 900,
        seed: 0x5107_0003,
        voices: &[
            noise(9_000, 0, 6, 650, 1_000),
            noise(30_000, 0, 2, 90, 500),
            tone(Source::Sine, 180, 80, 0, 8, 420, 600),
            tone(Source::Sine, 72, 34, 0, 8, 600, 500),
        ],
    },
    // A unit, a structure or a beacon destroyed: a heavier, longer burst.
    Recipe {
        name: "kill",
        peak: 1_000,
        seed: 0x5107_0004,
        voices: &[
            noise(6_000, 0, 10, 1_000, 1_000),
            noise(24_000, 0, 2, 140, 600),
            tone(Source::Sine, 150, 70, 0, 10, 700, 650),
            tone(Source::Sine, 60, 26, 0, 12, 900, 500),
        ],
    },
    // A structure going up: three soft hammer taps.
    Recipe {
        name: "hammer",
        peak: 520,
        seed: 0x5107_0005,
        voices: &[
            tone(Source::Sine, 520, 480, 0, 2, 60, 600),
            noise(36_000, 0, 1, 20, 400),
            tone(Source::Sine, 540, 500, 140, 2, 60, 560),
            noise(36_000, 140, 1, 20, 380),
            tone(Source::Sine, 560, 520, 280, 2, 60, 520),
            noise(36_000, 280, 1, 20, 360),
        ],
    },
    // A structure finished: a two-note chime.
    Recipe {
        name: "chime",
        peak: 480,
        seed: 0x5107_0006,
        voices: &[
            tone(Source::Sine, 660, 660, 0, 8, 320, 600),
            tone(Source::Sine, 990, 990, 140, 8, 420, 560),
        ],
    },
    // A beacon placed: a low thunk and a tone.
    Recipe {
        name: "thunk",
        peak: 620,
        seed: 0x5107_0007,
        voices: &[
            tone(Source::Sine, 220, 120, 0, 3, 140, 700),
            tone(Source::Sine, 140, 90, 0, 3, 160, 500),
            tone(Source::Sine, 440, 440, 40, 10, 260, 400),
        ],
    },
    // A cable laid or cut: an electric zap.
    Recipe {
        name: "zap",
        peak: 500,
        seed: 0x5107_0008,
        voices: &[
            tone(Source::Square, 1_300, 280, 0, 2, 240, 600),
            noise(52_000, 0, 2, 200, 500),
        ],
    },
    // News brought home: a low two-note knock.
    Recipe {
        name: "knock",
        peak: 560,
        seed: 0x5107_0009,
        voices: &[
            tone(Source::Sine, 196, 174, 0, 3, 150, 700),
            noise(12_000, 0, 2, 30, 300),
            tone(Source::Sine, 147, 131, 210, 3, 220, 800),
            noise(12_000, 210, 2, 30, 300),
        ],
    },
    // A Sensor Spire's pulse: a low tone that swells and climbs, and its fifth after it.
    Recipe {
        name: "swell",
        peak: 420,
        seed: 0x5107_000a,
        voices: &[
            tone(Source::Sine, 131, 262, 0, 240, 900, 800),
            tone(Source::Sine, 196, 392, 120, 240, 780, 450),
            noise(6_000, 0, 200, 500, 200),
        ],
    },
    // Gunfire heard far off (M8's `ears5`): a dull thud with no crack to it, and its rumble.
    // PLACEHOLDER: the thud's sound and level — OWNER, at S4's stage demo.
    Recipe {
        name: "thud",
        peak: 340,
        seed: 0x5107_000b,
        voices: &[
            tone(Source::Sine, 96, 48, 0, 14, 260, 1_000),
            tone(Source::Sine, 61, 38, 30, 30, 520, 500),
            noise(1_800, 0, 20, 480, 900),
        ],
    },
];

/// Why a recipe made no wave. The bank's own recipes make none of them (`tests`); the bridge
/// logs a refusal and offers no such sound.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SynthError {
    /// A voice outside [`LIMITS`] or with no rise or decay, a level or a peak above a
    /// thousand, or no voice at all: `why` says which.
    OutOfBounds {
        /// The recipe's name.
        name: &'static str,
        /// Which bound.
        why: &'static str,
    },
    /// A sample count this machine cannot index; within [`LIMITS`] none is.
    TooLong {
        /// The recipe's name.
        name: &'static str,
    },
    /// A sample left the 16-bit range after the scaling, which the scaling rules out.
    OutOfRange {
        /// The recipe's name.
        name: &'static str,
    },
}

impl std::fmt::Display for SynthError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OutOfBounds { name, why } => {
                write!(formatter, "the sound `{name}` is out of bounds: {why}")
            }
            Self::TooLong { name } => write!(formatter, "the sound `{name}` is too long"),
            Self::OutOfRange { name } => {
                write!(formatter, "the sound `{name}` left the 16-bit range")
            }
        }
    }
}

impl std::error::Error for SynthError {}

/// Whether `recipe` stays within [`LIMITS`], has a voice, an rise and a decay to each voice,
/// and levels and a peak of at most a thousand.
///
/// # Errors
///
/// [`SynthError::OutOfBounds`], naming the bound.
pub fn check(recipe: &Recipe) -> Result<(), SynthError> {
    let name = recipe.name;
    let refuse = |why| Err(SynthError::OutOfBounds { name, why });
    if recipe.voices.is_empty() {
        return refuse("no voice");
    }
    if recipe.peak == 0 || recipe.peak > 1_000 {
        return refuse("a peak of none, or above a thousand");
    }
    for voice in recipe.voices {
        if voice.rise_ms == 0 || voice.decay_ms == 0 {
            return refuse("a voice with no rise or no decay");
        }
        let total =
            u64::from(voice.start_ms) + u64::from(voice.rise_ms) + u64::from(voice.decay_ms);
        if total > u64::from(LIMITS.longest_ms) {
            return refuse("a voice longer than the longest");
        }
        if voice.from_hz > LIMITS.highest_hz || voice.to_hz > LIMITS.highest_hz {
            return refuse("a pitch above the highest");
        }
        if voice.level > 1_000 {
            return refuse("a level above a thousand");
        }
    }
    Ok(())
}

/// A recipe's wave: 16-bit signed mono samples, little-endian, at [`RATE`]: its voices mixed,
/// and the mix scaled so its loudest sample is the recipe's peak.
///
/// # Errors
///
/// [`SynthError`] for a recipe [`check`] refuses; none of the bank's is.
pub fn wave(recipe: &Recipe) -> Result<Vec<u8>, SynthError> {
    check(recipe)?;
    let name = recipe.name;
    let index = |count: i64| usize::try_from(count).map_err(|_| SynthError::TooLong { name });
    let mut length: i64 = 0;
    for voice in recipe.voices {
        length =
            length.max(samples(voice.start_ms) + samples(voice.rise_ms) + samples(voice.decay_ms));
    }
    let mut mix = vec![0_i64; index(length)?];
    let mut noise = Xorshift(recipe.seed | 1);
    for voice in recipe.voices {
        let start = index(samples(voice.start_ms))?;
        add_voice(mix.iter_mut().skip(start), voice, &mut noise);
    }
    let loudest = mix
        .iter()
        .fold(1, |loudest, sample| loudest.max(sample.abs()));
    let target = (i64::from(recipe.peak) * FULL).div_euclid(1_000);
    let mut bytes = Vec::with_capacity(mix.len().saturating_mul(2));
    for sample in mix {
        let fitted = i16::try_from((sample * target).div_euclid(loudest))
            .map_err(|_| SynthError::OutOfRange { name })?;
        bytes.extend_from_slice(&fitted.to_le_bytes());
    }
    Ok(bytes)
}

/// The recipe named `name`.
#[must_use]
pub fn recipe(name: &str) -> Option<&'static Recipe> {
    BANK.iter().find(|recipe| recipe.name == name)
}

/// How many samples `ms` milliseconds of a wave is, rounded down, and at least one for a
/// length of at least a millisecond.
fn samples(ms: u32) -> i64 {
    (i64::from(ms) * i64::from(RATE)).div_euclid(1_000)
}

/// Mixes `voice`, which [`check`] passed, into the samples `mix` yields from its start.
fn add_voice<'a>(mix: impl Iterator<Item = &'a mut i64>, voice: &Voice, noise: &mut Xorshift) {
    let rise = samples(voice.rise_ms);
    let decay = samples(voice.decay_ms);
    let length = rise + decay;
    let level = (i64::from(voice.level) * FULL).div_euclid(1_000);
    let from = i64::from(voice.from_hz) * 1_000;
    let to = i64::from(voice.to_hz) * 1_000;
    let mut phase: i64 = 0;
    let mut first: i64 = 0;
    let mut second: i64 = 0;
    for (slot, step) in mix.zip(0..length) {
        // The pitch, swept straight from its start to its end, in thousandths of a hertz:
        // never below the lower of the two, so never negative.
        let pitch = from + ((to - from) * step).div_euclid(length);
        let raw = match voice.source {
            Source::Sine => sine(phase),
            Source::Square => square(phase, pitch),
            Source::Noise { smooth } => {
                let weight = i64::from(smooth);
                let white = i64::from(noise.next_i16());
                first += ((white - first) * weight).div_euclid(i64::from(TURN));
                second += ((first - second) * weight).div_euclid(i64::from(TURN));
                second
            }
        };
        // Phase steps of a 2^16 turn per sample: hertz / RATE of a turn.
        let advance = (pitch * i64::from(TURN)).div_euclid(i64::from(RATE) * 1_000);
        phase = (phase + advance).rem_euclid(i64::from(TURN));
        // The envelope: a straight rise from silence, then a fall to silence along a square
        // curve, which sounds like a natural decay; it starts and ends at nothing, so no voice
        // clicks.
        let envelope = if step < rise {
            (FULL * step).div_euclid(rise)
        } else {
            let left = length - step - 1;
            (FULL * left * left).div_euclid(decay * decay)
        };
        *slot += ((raw * level).div_euclid(FULL) * envelope).div_euclid(FULL);
    }
}

/// A square at `phase` whose pitch is `pitch` thousandths of a hertz, from its odd harmonics
/// below the highest pitch the rate carries (at most [`MAX_HARMONICS`] of them): 4/pi of the
/// sum of each harmonic's sine over its number.
fn square(phase: i64, pitch: i64) -> i64 {
    // The highest pitch the rate carries cleanly: nine tenths of half the rate.
    let ceiling = i64::from(RATE) * 450;
    let mut sum: i64 = 0;
    let mut harmonic: i64 = 1;
    while harmonic <= MAX_HARMONICS && pitch * harmonic < ceiling {
        sum += sine(phase * harmonic).div_euclid(harmonic);
        harmonic += 2;
    }
    (sum * 1_273).div_euclid(1_000)
}

/// A sine of `phase` (a 2^16 turn, taken whole turns off) at full scale, by Bhaskara I's
/// rational approximation, within about a sixth of a percent: whole numbers only.
fn sine(phase: i64) -> i64 {
    let span = i64::from(HALF_TURN);
    let turned = phase.rem_euclid(i64::from(TURN));
    let (p, sign) = if turned < span {
        (turned, 1)
    } else {
        (turned - span, -1)
    };
    let product = p * (span - p);
    let numerator = 16 * product;
    let denominator = 5 * span * span - 4 * product;
    sign * (FULL * numerator).div_euclid(denominator)
}

/// A seeded xorshift: the noise, the same on every system.
struct Xorshift(u32);

impl Xorshift {
    fn next_i16(&mut self) -> i16 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        let [low, high, _, _] = x.to_le_bytes();
        i16::from_le_bytes([low, high])
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BANK, FULL, RATE, Recipe, Source, SynthError, TURN, Voice, check, recipe, sine, wave,
    };

    /// FNV-1a over 64 bits: a digest to pin each wave's bytes by.
    fn digest(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        })
    }

    /// A wave's samples.
    fn samples_of(recipe: &Recipe) -> Vec<i16> {
        let bytes = wave(recipe).expect("a wave");
        let (pairs, _) = bytes.as_chunks::<2>();
        pairs.iter().map(|pair| i16::from_le_bytes(*pair)).collect()
    }

    /// The loudest 50 ms of a wave, as the mean of its samples' squares.
    fn loudness(recipe: &Recipe) -> i64 {
        let samples = samples_of(recipe);
        let window = usize::try_from(RATE.div_euclid(20)).expect("fits");
        samples
            .windows(window)
            .step_by(window.div_euclid(4))
            .map(|window| {
                let sum: i64 = window
                    .iter()
                    .map(|sample| i64::from(*sample) * i64::from(*sample))
                    .sum();
                sum.div_euclid(i64::try_from(window.len()).expect("fits"))
            })
            .max()
            .expect("a window")
    }

    const PINNED: [(&str, u64); 11] = [
        ("shot", 0x1072_1ac3_6dbe_dda7),
        ("hit", 0x1b11_ceb3_07bc_fbb2),
        ("blast", 0xd61f_6450_6ba0_ce17),
        ("kill", 0xeb5d_eed2_6a64_2db6),
        ("hammer", 0x9e48_f272_5104_1eca),
        ("chime", 0x0310_0f43_4133_f9e8),
        ("thunk", 0x233a_6de2_82c8_3444),
        ("zap", 0x90be_7ceb_59b2_eb91),
        ("knock", 0xe789_9072_fc9f_25f9),
        ("swell", 0xea8f_210b_d704_66d9),
        ("thud", 0x6673_87b8_d523_fda0),
    ];

    /// Each sound's bytes, pinned: the waves are whole-number arithmetic, so they are the same
    /// bytes on every system, and a change to a recipe or to the synthesis moves its digest
    /// here, on purpose.
    #[test]
    fn every_wave_is_the_bytes_it_was() {
        let made: Vec<(&str, u64)> = BANK
            .iter()
            .map(|recipe| (recipe.name, digest(&wave(recipe).expect("a wave"))))
            .collect();
        assert_eq!(made, PINNED, "{made:#x?}");
    }

    #[test]
    fn each_wave_lasts_its_longest_voice_peaks_at_its_peak_and_does_not_click() {
        for recipe in BANK {
            let samples = samples_of(recipe);
            let longest = recipe
                .voices
                .iter()
                .map(|voice| voice.start_ms + voice.rise_ms + voice.decay_ms)
                .max()
                .expect("a voice");
            let expected = (u64::from(longest) * u64::from(RATE)).div_euclid(1_000);
            let got = u64::try_from(samples.len()).expect("fits");
            assert!(
                got.abs_diff(expected) <= 3,
                "{}: {got} of {expected}",
                recipe.name
            );
            let loudest = samples
                .iter()
                .map(|sample| i64::from(sample.unsigned_abs()))
                .max()
                .expect("samples");
            let target = (i64::from(recipe.peak) * FULL).div_euclid(1_000);
            assert!(
                (loudest - target).abs() <= 1,
                "{}: {loudest} of {target}",
                recipe.name
            );
            let edges = [samples.first(), samples.last()];
            for edge in edges.into_iter().flatten() {
                assert!(edge.unsigned_abs() < 400, "{} clicks: {edge}", recipe.name);
            }
        }
        assert!(recipe("none").is_none());
        assert_eq!(BANK.len(), 11);
    }

    /// A kill is louder than a blast, a blast than a shot, and a shot than a hit.
    #[test]
    fn the_loud_sounds_are_louder_than_the_small_ones() {
        let order: Vec<i64> = ["kill", "blast", "shot", "hit"]
            .iter()
            .map(|name| loudness(recipe(name).expect("a recipe")))
            .collect();
        assert!(order.is_sorted_by(|a, b| a > b), "{order:?}");
    }

    #[test]
    fn a_recipe_out_of_bounds_is_refused_by_name() {
        const SILENT: [Voice; 1] = [Voice {
            source: Source::Sine,
            from_hz: 440,
            to_hz: 440,
            start_ms: 0,
            rise_ms: 0,
            decay_ms: 10,
            level: 500,
        }];
        const SHRILL: [Voice; 1] = [Voice {
            source: Source::Square,
            from_hz: 20_000,
            to_hz: 440,
            start_ms: 0,
            rise_ms: 1,
            decay_ms: 10,
            level: 500,
        }];
        let refused = |voices: &'static [Voice], peak| {
            check(&Recipe {
                name: "x",
                peak,
                voices,
                seed: 1,
            })
        };
        assert!(matches!(
            refused(&SILENT, 500),
            Err(SynthError::OutOfBounds { name: "x", .. })
        ));
        assert!(matches!(
            refused(&SHRILL, 500),
            Err(SynthError::OutOfBounds { .. })
        ));
        assert!(refused(&[], 500).is_err());
        assert!(matches!(
            wave(&Recipe {
                name: "x",
                peak: 1_001,
                voices: &SHRILL,
                seed: 1,
            }),
            Err(SynthError::OutOfBounds { .. })
        ));
        for recipe in BANK {
            assert_eq!(check(recipe), Ok(()), "{}", recipe.name);
        }
    }

    #[test]
    fn the_sine_is_within_a_fraction_of_a_percent() {
        let turn = i64::from(TURN);
        assert_eq!(sine(0), 0);
        assert_eq!(sine(turn.div_euclid(4)), FULL);
        assert_eq!(sine(turn.div_euclid(2)), 0);
        assert_eq!(sine((turn * 3).div_euclid(4)), -FULL);
        assert_eq!(sine(turn + 7), sine(7), "whole turns off");
        // sin(pi/6) = 0.5; sin(pi/3) = 0.866.
        let sixth = sine(turn.div_euclid(12));
        let third = sine(turn.div_euclid(6));
        let within = FULL.div_euclid(300);
        assert!((sixth - FULL.div_euclid(2)).abs() < within, "{sixth}");
        assert!(
            (third - (FULL * 866).div_euclid(1000)).abs() < within,
            "{third}"
        );
    }
}
