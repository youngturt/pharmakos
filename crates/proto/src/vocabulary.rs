// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Typed readers of `gp.api.v1.VocabularyEntry` fields whose shape the
//! schema cannot state alone (M3's `gun2`; decisions-log item 299 (12)).
//!
//! `spares` is a list of `gp.api.v1.ViewEntity.Grade`s, rising, each grade at
//! most once, with no `GRADE_UNSPECIFIED`: the grades of holdfast in force
//! at which a rote spares the seat's own units. Every reader goes through
//! [`spares`], which refuses any other list with a typed fault rather than
//! sorting or dropping what it was sent.

use crate::gp::api::v1::VocabularyEntry;
use crate::gp::api::v1::view_entity::Grade;

/// How many grades there are: `Unkeyed`, `Vouched` and `Commissioned`, so a
/// list that rises holds at most this many.
pub const GRADES: usize = 3;

/// Why an entry's `spares` is not a list of grades rising.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SparesFault {
    /// A value at this index is `GRADE_UNSPECIFIED`, which is no grade.
    Unset(usize),
    /// A value at this index names no grade this build knows.
    Unknown(usize),
    /// The grade at this index is the one before it again.
    Repeated(usize),
    /// The grade at this index is lower than the one before it.
    OutOfOrder(usize),
}

/// The grades of `entry.spares`, rising, or the first fault in it.
///
/// # Errors
///
/// [`SparesFault`]: the first value that is unset or unknown, or that does
/// not rise above the one before it.
pub fn spares(entry: &VocabularyEntry) -> Result<Vec<Grade>, SparesFault> {
    // Room for the grades there are, not for the list sent: a fourth value
    // repeats, falls or names no grade, so a long list fails by index 3.
    let mut grades: Vec<Grade> = Vec::with_capacity(GRADES);
    for (index, value) in entry.spares.iter().enumerate() {
        let grade = Grade::try_from(*value).map_err(|_| SparesFault::Unknown(index))?;
        if grade == Grade::Unspecified {
            return Err(SparesFault::Unset(index));
        }
        match grades.last() {
            Some(last) if *last == grade => return Err(SparesFault::Repeated(index)),
            Some(last) if *last > grade => return Err(SparesFault::OutOfOrder(index)),
            Some(_) | None => grades.push(grade),
        }
    }
    Ok(grades)
}

#[cfg(test)]
mod tests {
    use super::{Grade, SparesFault, VocabularyEntry, spares};

    fn entry(values: &[i32]) -> VocabularyEntry {
        VocabularyEntry {
            spares: values.to_vec(),
            ..VocabularyEntry::default()
        }
    }

    /// A rising list reads whole, an empty one as none, and every other
    /// list is refused at its first fault.
    #[test]
    fn spares_reads_a_rising_list_and_refuses_any_other() {
        let (unkeyed, vouched, commissioned) = (
            i32::from(Grade::Unkeyed),
            i32::from(Grade::Vouched),
            i32::from(Grade::Commissioned),
        );
        assert_eq!(spares(&entry(&[])), Ok(Vec::new()));
        assert_eq!(
            spares(&entry(&[unkeyed, vouched, commissioned])),
            Ok(vec![Grade::Unkeyed, Grade::Vouched, Grade::Commissioned])
        );
        assert_eq!(
            spares(&entry(&[vouched, commissioned])),
            Ok(vec![Grade::Vouched, Grade::Commissioned])
        );
        assert_eq!(
            spares(&entry(&[unkeyed, i32::from(Grade::Unspecified)])),
            Err(SparesFault::Unset(1))
        );
        assert_eq!(spares(&entry(&[vouched, 99])), Err(SparesFault::Unknown(1)));
        assert_eq!(
            spares(&entry(&[vouched, vouched])),
            Err(SparesFault::Repeated(1))
        );
        assert_eq!(
            spares(&entry(&[commissioned, unkeyed])),
            Err(SparesFault::OutOfOrder(1))
        );
    }
}
