// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The names a library file may carry (decisions-log item 263): a rote's id
//! and a doctrine's (S4's plan, section 8.4) are one grammar, which every
//! reader of a library file holds a name to, so a name the operator takes is
//! one the library can hold and the other way round.
//!
//! A name is 1 to [`MAX_ID_BYTES`] of `a`-`z`, `0`-`9`, `.`, `_` and `-`,
//! starting with a letter or a digit, not ending in `.`, and not a Win32
//! device name: a file stem on all three systems, the same answer on each.

/// The longest name, in bytes (each byte one character, the grammar being
/// ASCII).
pub const MAX_ID_BYTES: usize = 48;

/// The names Windows keeps for its devices, which no file may take there,
/// whatever follows a `.`.
pub const DEVICE_NAMES: [&str; 24] = [
    "con", "prn", "aux", "nul", "com0", "com1", "com2", "com3", "com4", "com5", "com6", "com7",
    "com8", "com9", "lpt0", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Why a text is not a library name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IdFault {
    /// Empty, or past [`MAX_ID_BYTES`].
    Length,
    /// A character outside `a`-`z`, `0`-`9`, `.`, `_` and `-`.
    Letters,
    /// It does not start with a letter or a digit, or it ends in `.`.
    Ends,
    /// Its stem (what comes before the first `.`) names a Windows device.
    Device,
}

/// Why `id` is not a library name, or `None` when it is one.
#[must_use]
pub fn id_fault(id: &str) -> Option<IdFault> {
    if id.is_empty() || id.len() > MAX_ID_BYTES {
        return Some(IdFault::Length);
    }
    let allowed = |byte: u8| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'_' | b'-')
    };
    if !id.bytes().all(allowed) {
        return Some(IdFault::Letters);
    }
    let starts_well = id
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
    if !starts_well || id.ends_with('.') {
        return Some(IdFault::Ends);
    }
    let stem = match id.split_once('.') {
        Some((stem, _)) => stem,
        None => id,
    };
    if DEVICE_NAMES
        .iter()
        .any(|device| stem.eq_ignore_ascii_case(device))
    {
        return Some(IdFault::Device);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_held_to_one_grammar() {
        for good in ["easy", "sentry.kin", "a-b_c.d", "0x", "a..b"] {
            assert_eq!(id_fault(good), None, "{good}");
        }
        let long = "a".repeat(MAX_ID_BYTES + 1);
        for (bad, fault) in [
            ("", IdFault::Length),
            (long.as_str(), IdFault::Length),
            ("Easy", IdFault::Letters),
            ("a/b", IdFault::Letters),
            ("-x", IdFault::Ends),
            ("_x", IdFault::Ends),
            ("x.", IdFault::Ends),
            ("con", IdFault::Device),
            ("aux.kin", IdFault::Device),
        ] {
            assert_eq!(id_fault(bad), Some(fault), "{bad}");
        }
        assert_eq!(id_fault(&"a".repeat(MAX_ID_BYTES)), None);
    }
}
