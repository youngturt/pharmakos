// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `cargo xtask rule-files`: the size budgets of the two rule files every
//! agent session loads whole, `AGENTS.md` and `CLAUDE.md`.
//!
//! `CLAUDE.md` includes `AGENTS.md`, so each byte of either is read by every
//! session and every agent it starts, whatever they work on. Detail that binds
//! only under some paths, or only before some action, belongs in the area doc
//! under `docs/agents/` that `AGENTS.md`'s map names for them, with a short
//! pointer left behind. Two slimming passes moved it there; without a budget it
//! grew back by some kilobytes a week.
//!
//! # The rule
//!
//! * **Over its budget, a file fails.** At it, it passes. The answer is to move
//!   detail, never to drop a rule and never to raise the budget.
//! * **The budgets only shrink.** A file more than [`MAX_SPARE`] under its
//!   budget fails too, with the figure to lower the budget to, so what a trim
//!   saves is not free to be filled again. [`FIRST_BUDGETS`], in the tests, holds
//!   each budget at or under the one it began with, so raising one takes an edit
//!   to both, in a contract pull request (AGENTS.md section 5) the owner sees.
//! * **A file that is missing or cannot be read fails.** It is never a skip.
//!
//! The size is the file's length in bytes, as checked out: `.gitattributes`
//! checks text out with LF everywhere, so it is one figure on every system.
//!
//! # The docs-only fast path
//!
//! A pull request that changes only `AGENTS.md` takes the fast path, which skips
//! `cargo xtask ci`; so `.github/workflows/ci.yml` runs this step beside `reuse`
//! there. That is why the two files stay on `scope.rs`'s prose list although
//! this step reads them, and why no test may read them: the tests below write
//! files of their own.

use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

/// The room a budget is set with over its file's size: 2 KiB.
const HEADROOM: u64 = 2_048;

/// The most a file may stand under its budget before the budget has to come
/// down: twice [`HEADROOM`], so an ordinary trim passes and a slimming pass
/// lowers the budget with it.
const MAX_SPARE: u64 = 2 * HEADROOM;

/// One file and the most bytes it may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Budget {
    /// The path from the repository root.
    pub(crate) file: &'static str,
    /// The most bytes it may hold.
    pub(crate) bytes: u64,
    /// Where its detail goes instead.
    pub(crate) detail_goes: &'static str,
}

/// The budgets. Lower one when its file shrinks; never raise one to make room.
pub(crate) const BUDGETS: &[Budget] = &[
    Budget {
        file: "AGENTS.md",
        bytes: 49_000,
        detail_goes: "the area doc under `docs/agents/` that AGENTS.md's map names for those paths \
                      or that action",
    },
    Budget {
        file: "CLAUDE.md",
        bytes: 18_400,
        detail_goes: "the area doc under `docs/agents/` it belongs to, or a path-scoped file under \
                      `.claude/rules/`",
    },
];

/// Why a rule file fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RuleFileError {
    /// There is no such file.
    Missing { budget: Budget },
    /// It is there and is not a file that can be measured.
    Unreadable { budget: Budget, why: String },
    /// It holds more than its budget.
    Over { budget: Budget, size: u64 },
    /// It stands so far under its budget that the budget has to come down.
    Slack { budget: Budget, size: u64 },
}

impl fmt::Display for RuleFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RuleFileError::Missing { budget } => write!(
                f,
                "{} is missing at the repository root: every agent session loads it, and it has a \
                 budget of {} bytes",
                budget.file, budget.bytes
            ),
            RuleFileError::Unreadable { budget, why } => {
                write!(f, "{} cannot be measured: {why}", budget.file)
            }
            RuleFileError::Over { budget, size } => write!(
                f,
                "{} is {size} bytes, {} over its budget of {}: every agent session loads it whole. \
                 Move detail to {}, and leave a short pointer that keeps each must and never; do \
                 not drop a rule, and do not raise the budget (`BUDGETS` in \
                 xtask/src/rule_files.rs), which only shrinks",
                budget.file,
                size.saturating_sub(budget.bytes),
                budget.bytes,
                budget.detail_goes
            ),
            RuleFileError::Slack { budget, size } => write!(
                f,
                "{} is {size} bytes, {} under its budget of {}, and a budget may stand at most \
                 {MAX_SPARE} over its file: lower it to {} in `BUDGETS` (xtask/src/rule_files.rs), \
                 so the room this saved is kept",
                budget.file,
                budget.bytes.saturating_sub(*size),
                budget.bytes,
                size.saturating_add(HEADROOM)
            ),
        }
    }
}

/// Judges one file's size against its budget.
fn judge(budget: Budget, size: u64) -> Result<(), RuleFileError> {
    if size > budget.bytes {
        return Err(RuleFileError::Over { budget, size });
    }
    if budget.bytes - size > MAX_SPARE {
        return Err(RuleFileError::Slack { budget, size });
    }
    Ok(())
}

/// The size in bytes of a budget's file under `root`.
fn measure(root: &Path, budget: Budget) -> Result<u64, RuleFileError> {
    match fs::metadata(root.join(budget.file)) {
        Ok(found) if found.is_file() => Ok(found.len()),
        Ok(_) => Err(RuleFileError::Unreadable {
            budget,
            why: "it is not a file".to_owned(),
        }),
        Err(error) if error.kind() == ErrorKind::NotFound => Err(RuleFileError::Missing { budget }),
        Err(error) => Err(RuleFileError::Unreadable {
            budget,
            why: error.to_string(),
        }),
    }
}

/// Checks every budget's file under `root`: each file with its size, or every
/// failure, so one run names them all.
pub(crate) fn check(
    root: &Path,
    budgets: &[Budget],
) -> Result<Vec<(Budget, u64)>, Vec<RuleFileError>> {
    let mut sizes = Vec::new();
    let mut errors = Vec::new();
    for budget in budgets {
        let judged =
            measure(root, *budget).and_then(|size| judge(*budget, size).map(|()| (*budget, size)));
        match judged {
            Ok(entry) => sizes.push(entry),
            Err(error) => errors.push(error),
        }
    }
    if errors.is_empty() {
        Ok(sizes)
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    /// The budgets the check began with. Lower the figures in [`BUDGETS`], not
    /// these: they are the ceiling no later change may pass.
    const FIRST_BUDGETS: &[(&str, u64)] = &[("AGENTS.md", 49_000), ("CLAUDE.md", 18_400)];

    const SAMPLE: Budget = Budget {
        file: "RULES.md",
        bytes: 10_000,
        detail_goes: "the area doc",
    };

    /// Checks a folder whose `RULES.md` holds `size` bytes.
    fn check_size(name: &str, size: usize) -> Result<Vec<(Budget, u64)>, Vec<RuleFileError>> {
        let folder = Scratch::new("rule-files", name);
        fs::write(folder.join(SAMPLE.file), "x".repeat(size)).expect("the file is written");
        check(&folder, &[SAMPLE])
    }

    #[test]
    fn a_file_at_its_budget_passes() {
        assert_eq!(check_size("at", 10_000), Ok(vec![(SAMPLE, 10_000)]));
    }

    #[test]
    fn a_file_one_byte_over_its_budget_fails_and_says_what_to_do() {
        let errors = check_size("over", 10_001).expect_err("one byte over");
        assert_eq!(
            errors,
            vec![RuleFileError::Over {
                budget: SAMPLE,
                size: 10_001
            }]
        );
        let message = errors.first().expect("one failure").to_string();
        for part in [
            "RULES.md",
            "10001 bytes",
            "1 over",
            "budget of 10000",
            "Move detail to the area doc",
        ] {
            assert!(message.contains(part), "`{part}` is not in: {message}");
        }
    }

    #[test]
    fn the_size_is_bytes_and_not_characters() {
        let folder = Scratch::new("rule-files", "bytes");
        // 5 001 em dashes are 15 003 bytes: over a budget of 10 000.
        fs::write(folder.join(SAMPLE.file), "\u{2014}".repeat(5_001)).expect("written");
        assert_eq!(
            check(&folder, &[SAMPLE]),
            Err(vec![RuleFileError::Over {
                budget: SAMPLE,
                size: 15_003
            }])
        );
    }

    #[test]
    fn a_file_far_under_its_budget_makes_the_budget_come_down() {
        // The most spare room passes; one byte more is slack.
        assert_eq!(judge(SAMPLE, SAMPLE.bytes - MAX_SPARE), Ok(()));
        let size = SAMPLE.bytes - MAX_SPARE - 1;
        let error = judge(SAMPLE, size).expect_err("too much room");
        assert_eq!(
            error,
            RuleFileError::Slack {
                budget: SAMPLE,
                size
            }
        );
        let message = error.to_string();
        let lowered = size + HEADROOM;
        assert!(
            message.contains(&format!("lower it to {lowered}")),
            "{message}"
        );
        // The figure it gives passes.
        let budget = Budget {
            bytes: lowered,
            ..SAMPLE
        };
        assert_eq!(judge(budget, size), Ok(()));
    }

    #[test]
    fn a_missing_file_fails_and_every_failure_is_named() {
        let folder = Scratch::new("rule-files", "missing");
        let other = Budget {
            file: "FOLDER.md",
            ..SAMPLE
        };
        fs::create_dir(folder.join(other.file)).expect("a folder in a file's place");
        let errors = check(&folder, &[SAMPLE, other]).expect_err("neither is a file");
        assert_eq!(
            errors,
            vec![
                RuleFileError::Missing { budget: SAMPLE },
                RuleFileError::Unreadable {
                    budget: other,
                    why: "it is not a file".to_owned()
                },
            ]
        );
        let message = errors.first().expect("the first").to_string();
        assert!(message.contains("RULES.md is missing"), "{message}");
    }

    #[test]
    fn the_budgets_are_the_two_files_and_never_rise() {
        let files: Vec<&str> = BUDGETS.iter().map(|budget| budget.file).collect();
        let first: Vec<&str> = FIRST_BUDGETS.iter().map(|(file, _)| *file).collect();
        assert_eq!(files, first);
        for (budget, (file, ceiling)) in BUDGETS.iter().zip(FIRST_BUDGETS) {
            assert!(
                budget.bytes <= *ceiling,
                "{file}'s budget rose to {} from {ceiling}: move detail instead",
                budget.bytes
            );
        }
    }
}
