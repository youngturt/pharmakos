// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What has been taken once in a Push: a feed read again from its start sends the same rows, and
//! what they made happen must not happen twice.

use std::collections::{BTreeSet, VecDeque};

/// The most it holds; past it the oldest is forgotten. A Push's feed is far shorter.
const ROOM: usize = 8_192;

/// What has been taken since it was last cleared.
#[derive(Clone, Debug)]
pub(crate) struct Once<K> {
    order: VecDeque<K>,
    held: BTreeSet<K>,
}

impl<K> Default for Once<K> {
    fn default() -> Self {
        Self {
            order: VecDeque::new(),
            held: BTreeSet::new(),
        }
    }
}

impl<K: Ord + Clone> Once<K> {
    /// Takes `key`; `false` when it already was taken.
    pub(crate) fn take(&mut self, key: K) -> bool {
        if self.held.contains(&key) {
            return false;
        }
        if self.order.len() >= ROOM
            && let Some(oldest) = self.order.pop_front()
        {
            self.held.remove(&oldest);
        }
        self.held.insert(key.clone());
        self.order.push_back(key);
        true
    }

    /// Forgets everything taken.
    pub(crate) fn clear(&mut self) {
        self.order.clear();
        self.held.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::{Once, ROOM};

    #[test]
    fn a_thing_is_taken_once_until_it_is_forgotten() {
        let mut once = Once::default();
        assert!(once.take(0));
        assert!(!once.take(0));
        for more in 1..ROOM {
            assert!(once.take(more));
        }
        assert!(!once.take(0), "the room is not past");
        assert!(once.take(ROOM));
        assert!(once.take(0), "the oldest was forgotten for room");
        once.clear();
        assert!(once.take(ROOM));
    }
}
