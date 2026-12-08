// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Easy's traffic rule (M3's `site`; S4's plan, section 8.5; decisions-log
//! item 308), the owner's rule of item 287 (3): Easy places, turns and keeps
//! no gun that may fire on its own units where its traffic walks now or will
//! walk this round.
//!
//! # The traffic
//!
//! The ways the seat's own units walk that Easy can name, read column by
//! column ([`crate::sentry`]'s ways): from the core to each of its other
//! beacons, to each structure of the seat's, to the site of every goal the
//! round weighs and toward the middle of the map, and from each own beacon to
//! each live seam inside its sphere, with the seam's disc.
//!
//! # Which gun, and what Easy does
//!
//! * **The Sentry** fires on an arc, and Easy faces it only where its arc
//!   holds none of the ways, turns it when its quarter stops being clear and
//!   recycles it when no quarter is clear ([`crate::sentry`]); it is the rear
//!   guard the owner kept (item 245 (12)).
//! * **A gun with no arc** (the core's gun, an autocannon, a mortar) fires all
//!   the way round, out to its reach and, where its shell bursts, its blast:
//!   the danger area the view tells the seat on each of its guns
//!   (`ViewEntity.reach_voxels` and `blast_voxels`, decisions-log item 307).
//!   The rote the doctrine names for it at the grade in force is installed
//!   when it spares the seat's own units at that grade (the vocabulary's
//!   `spares`, the Ledger's own reading, decisions-log item 280), or when no
//!   gun of its kind at the core holds a way's column in its danger area.
//!   A gun's traffic is every way but the way to its own column, which is
//!   the drones' while it goes up and nobody's once it stands. The ways from
//!   the core start at its column, where the seat's units muster, so the
//!   core's own gun is always over its traffic: Easy never leaves it on a
//!   rote that may fire on the seat's own units. (Every rote the library
//!   ships for the core's gun spares them, so with the shipped library this
//!   never stands it down.)
//!   Otherwise Easy stands that kind down at the core (its `<machine>.stand_down`
//!   rote, installed by hand, decisions-log item 290 (3)) until a rote that
//!   spares them may run, and the step that does so goes first in the route,
//!   so the gun holds its fire from the commander's first visit. Once its
//!   guns read clear again, the card's rote is installed again, the basic
//!   one included ([`crate::guns`]). A gun whose danger area the view does
//!   not tell, or a gun the core's list raises that has not risen where the
//!   view shows it, is read as over the traffic, and said.
//! * **The Ledger has the last word.** When the seal of the round's last
//!   steps carries an arc warning naming a gun Easy left on a rote that may
//!   fire (its map reference is the gun's voxel), Easy seals once more with
//!   that kind stood down ([`crate::easy`]).
//!
//! Easy raises no gun with no arc itself: the guns it arms are those its
//! core's Build list raises, which a scenario or a player's rung writes.

use crate::sentry::Walked;

/// Whether any column of `ways` lies within `radius` columns of `centre`, by
/// squared distance over whole columns, as the Ledger reads a gun with no
/// arc (`crates/verifier/src/arc.rs`); `None` when a distance does not fit
/// the arithmetic, which no map holds.
pub(crate) fn over_traffic<'a>(
    centre: [i32; 2],
    radius: i64,
    ways: impl IntoIterator<Item = &'a Walked>,
) -> Option<bool> {
    let reach = radius.checked_mul(radius)?;
    for way in ways {
        for [x, y] in way.columns() {
            let dx = i64::from(*x).checked_sub(i64::from(centre[0]))?;
            let dy = i64::from(*y).checked_sub(i64::from(centre[1]))?;
            if dx.checked_mul(dx)?.checked_add(dy.checked_mul(dy)?)? <= reach {
                return Some(true);
            }
        }
    }
    Some(false)
}

#[cfg(test)]
mod tests {
    use super::over_traffic;
    use crate::sentry::Walked;

    /// A column at the reach is inside it, one past it is not, by squared
    /// distance; no way is no traffic.
    #[test]
    fn a_way_is_traffic_inside_the_reach_and_not_past_it() {
        let way = |columns: &[[i32; 2]]| Walked::of(columns.to_vec());
        assert_eq!(over_traffic([0, 0], 5, &[way(&[[3, 4]])]), Some(true));
        assert_eq!(over_traffic([0, 0], 5, &[way(&[[4, 4]])]), Some(false));
        assert_eq!(
            over_traffic([10, 10], 2, &[way(&[[0, 0]]), way(&[[11, 9]])]),
            Some(true)
        );
        assert_eq!(over_traffic([0, 0], 5, &[]), Some(false));
        // A distance past the arithmetic is said, never read as clear.
        assert_eq!(
            over_traffic([i32::MAX, 0], 5, &[way(&[[i32::MIN, 0]])]),
            None
        );
    }
}
