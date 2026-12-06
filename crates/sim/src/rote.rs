// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Rotes: a machine's program, as a short numbered list of cards
//! (`docs/design/holdfast.md`, sections 2 and 12; S4's plan, step 2;
//! decisions-log items 237 and 239).
//!
//! A machine reads its rote from the top on every beat, and the first card
//! whose reading is true acts. Everything the machine does is on a card: a
//! machine with no true card rests, and a Sentry at rest holds its fire.
//!
//! S4's slice 1 has one kind of machine, the Sentry, one reading
//! ([`Reading::MotionInArc`]) and one action ([`Act::Fire`]); slice 2 adds the
//! challenge's two readings ([`Reading::Answered`],
//! [`Reading::UnansweredInArc`]) and [`Act::HoldFire`]. A card needs the grade
//! of holdfast its words need ([`Card::needs`]): below it the card is skipped
//! (`holdfast.md`, section 3, rule 3; [`crate::holdfast`]). A rote is data:
//! two small ids a card, stored at the beacon whose commander installed it
//! ([`RoteTable`]). The rote's name and its cards' labels are the player's and
//! stay in the sealed playbook; the tick never reads a string.
//!
//! # Which rote a machine runs
//!
//! The one last installed at its beacon for its kind, otherwise its kind's
//! basic rote ([`basic`]). "Its beacon" is the beacon whose Build target
//! raised it, the structure's home, however another beacon's sphere grows
//! over it.
//!
//! # The arc
//!
//! A Sentry's sensor covers a quarter-circle in front of it, out to its gun's
//! range ([`in_quarter`] is the quarter; the range is the gun's own
//! squared-distance test). It reads motion only (the owner's ruling,
//! decisions-log item 237 (2) (d)): a contact is a unit that is in the arc and
//! whose place changed since the beat before, and one that stands still is
//! unseen.

use crate::math::fixed::Fx;
use crate::reserved::Reserved;
use crate::tables::BeaconId;
use crate::tables::{QuarterTurns, StructureKind};

/// The most cards one rote holds. A technical bound: the table that stores
/// rotes is reserved once, so that an install inside a tick allocates
/// nothing, and a rote is read whole on every beat by every machine that
/// runs it.
///
/// PLACEHOLDER: the most cards a rote holds, 8 — owner, at the three towers' close.
pub const MAX_ROTE_CARDS: usize = 8;

/// What a card reads. Additive only: an id is never reused or renumbered.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Reading {
    /// Something moved inside the machine's arc on this beat.
    MotionInArc,
    /// A contact the machine is challenging has answered (needs Vouched).
    Answered,
    /// Something moved inside the arc on this beat and has run its
    /// challenge's time without answering (needs Vouched).
    UnansweredInArc,
    /// A contact a machine of the seat's network marked lies inside the
    /// machine's reach, in any direction (needs Commissioned; S4's slice 3).
    MarkedInRange,
}

impl Reading {
    /// The id the state hash and the snapshot write.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Reading::MotionInArc => 1,
            Reading::Answered => 2,
            Reading::UnansweredInArc => 3,
            Reading::MarkedInRange => 4,
        }
    }

    /// The grade of holdfast the reading needs at the machine's Stake.
    #[must_use]
    pub const fn needs(self) -> crate::holdfast::Grade {
        match self {
            Reading::MotionInArc => crate::holdfast::Grade::Unkeyed,
            Reading::Answered | Reading::UnansweredInArc => crate::holdfast::Grade::Vouched,
            Reading::MarkedInRange => crate::holdfast::Grade::Commissioned,
        }
    }

    /// Whether the reading reads a challenge, which a machine puts only while
    /// its rote holds such a card.
    #[must_use]
    pub const fn challenges(self) -> bool {
        matches!(self, Reading::Answered | Reading::UnansweredInArc)
    }

    /// The reading an id names, or `None` for one this build does not define.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<Reading> {
        match id {
            1 => Some(Reading::MotionInArc),
            2 => Some(Reading::Answered),
            3 => Some(Reading::UnansweredInArc),
            4 => Some(Reading::MarkedInRange),
            _ => None,
        }
    }
}

/// What a card does. Additive only: an id is never reused or renumbered.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Act {
    /// Fire the machine's weapon at the nearest contact the reading found.
    Fire,
    /// Hold the machine's fire on this beat, reading no card below.
    HoldFire,
    /// Post the contact the reading found as a mark on the seat's network
    /// (S4's slice 3): a signal, which settles nothing about the gun, so the
    /// first true signal card and the first true fire card each act on one
    /// beat ([`Act::signals`]).
    Mark,
}

impl Act {
    /// The id the state hash and the snapshot write.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Act::Fire => 1,
            Act::HoldFire => 2,
            Act::Mark => 3,
        }
    }

    /// The grade of holdfast the action needs: firing and holding fire are
    /// a raw machine's own; a mark needs Commissioned (S4's slice 3).
    #[must_use]
    pub const fn needs(self) -> crate::holdfast::Grade {
        match self {
            Act::Fire | Act::HoldFire => crate::holdfast::Grade::Unkeyed,
            Act::Mark => crate::holdfast::Grade::Commissioned,
        }
    }

    /// Whether the action is a signal rather than a matter for the gun: the
    /// first true card of each kind acts on a beat (`holdfast.md`, section
    /// 12).
    #[must_use]
    pub const fn signals(self) -> bool {
        matches!(self, Act::Mark)
    }

    /// The action an id names, or `None` for one this build does not define.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<Act> {
        match id {
            1 => Some(Act::Fire),
            2 => Some(Act::HoldFire),
            3 => Some(Act::Mark),
            _ => None,
        }
    }
}

/// One card: "when this reading, do that".
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Card {
    /// The reading that makes the card act.
    pub when: Reading,
    /// What the machine does when the reading is true.
    pub act: Act,
}

impl Card {
    /// The grade of holdfast the card needs: the higher of its reading's and
    /// its action's (`holdfast.md`, section 2: "a card may use only the words
    /// that the grade in force at its Stake allows").
    #[must_use]
    pub fn needs(self) -> crate::holdfast::Grade {
        self.when.needs().max(self.act.needs())
    }
}

/// The Sentry's basic rote, `sentry.basic`: one card, "when something moves
/// in the arc, fire" (`holdfast.md`, section 12). The simple behaviour, in
/// plain sight: no hidden default ever hands "fire" back.
pub const SENTRY_BASIC: [Card; 1] = [Card {
    when: Reading::MotionInArc,
    act: Act::Fire,
}];

/// The basic rote of a kind of machine: what one runs where nothing was
/// installed. Empty for a kind that runs no rote.
#[must_use]
pub const fn basic(kind: StructureKind) -> &'static [Card] {
    match kind {
        StructureKind::Sentry => &SENTRY_BASIC,
        StructureKind::Generator
        | StructureKind::Autocannon
        | StructureKind::Mortar
        | StructureKind::SurveyPost
        | StructureKind::ResonanceSpire
        | StructureKind::Wall
        | StructureKind::Cable => &[],
    }
}

/// Whether a kind of structure runs a rote: the Sentry alone, until every gun
/// moves onto cards (S4's second half).
#[must_use]
pub const fn runs_a_rote(kind: StructureKind) -> bool {
    !basic(kind).is_empty()
}

/// Whether a machine of `kind` senses through an arc: a quarter in front of
/// it, which its readings of the arc read (`gp.v1.MotionInArc`), and never
/// its whole reach (`gp.v1.MotionInReach`, refused on it; decisions-log item
/// 299). The Sentry alone.
#[must_use]
pub const fn has_arc(kind: StructureKind) -> bool {
    matches!(kind, StructureKind::Sentry)
}

/// The `gp.v1.Reading` arms, by their JSON names, that a machine of `kind`
/// does not read: a machine with an arc reads its arc and never its whole
/// reach, and a gun with no arc the other way round (decisions-log item
/// 299). The one rule the compile ([`off_the_sensor`]), the verifier
/// (`E0522`) and the editor's reading chip read.
#[must_use]
pub const fn unread_readings(kind: StructureKind) -> [&'static str; 2] {
    if has_arc(kind) {
        ["motion_in_reach", "unanswered_in_reach"]
    } else {
        ["motion_in_arc", "unanswered_in_arc"]
    }
}

/// A reading a machine's sensor does not read, by its JSON name, and its
/// twin, the reading of the other sensor that says the same thing: an arc's
/// reading and a reach's pair one to one (decisions-log item 299).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unread {
    /// The reading the card wrote.
    pub reading: &'static str,
    /// What the machine's own sensor reads in its place: `E0522`'s fix.
    pub twin: &'static str,
}

/// The reading a machine of `kind` does not read, with its twin
/// ([`unread_readings`]), or `None` when it reads it.
#[must_use]
pub fn off_the_sensor(
    kind: StructureKind,
    reading: pharmakos_proto::gp::v1::reading::Reading,
) -> Option<Unread> {
    use pharmakos_proto::gp::v1::reading::Reading as Wire;
    let (reading, twin) = match reading {
        Wire::MotionInArc(_) => ("motion_in_arc", "motion_in_reach"),
        Wire::UnansweredInArc(_) => ("unanswered_in_arc", "unanswered_in_reach"),
        Wire::MotionInReach(_) => ("motion_in_reach", "motion_in_arc"),
        Wire::UnansweredInReach(_) => ("unanswered_in_reach", "unanswered_in_arc"),
        // Read by every machine's sensor: a challenge answered, a mark.
        Wire::Answered(_) | Wire::MarkedInRange(_) => return None,
    };
    unread_readings(kind)
        .contains(&reading)
        .then_some(Unread { reading, twin })
}

/// Why a playbook's card has no card of the sim's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CardFault {
    /// No `when` block.
    NoWhen,
    /// A `when` block with no reading set.
    NoReading,
    /// No `act` block.
    NoAct,
    /// An `act` block with no action set.
    NoAction,
    /// A reading no machine that runs a rote reads yet, by its JSON name: the
    /// readings of a gun with no arc, until M3's sim lane (`gun1`) makes those
    /// guns run rotes and maps them here (decisions-log item 299).
    ReadByNone(&'static str),
}

/// The sim's card for a playbook's card: the one mapping the compile, the
/// verifier and the editor's prose all read, so the three never disagree on
/// what a card says or the grade it needs (decisions-log item 299).
/// `card_of_maps_exactly_the_readings_a_machine_reads` fails the day a
/// machine that runs a rote reads a reading this does not map.
///
/// # Errors
///
/// A [`CardFault`] naming the block that is missing or unset, or the reading
/// no machine reads yet.
pub fn card_of(card: &pharmakos_proto::gp::v1::Card) -> Result<Card, CardFault> {
    use pharmakos_proto::gp::v1::card_action::Action as WireAct;
    use pharmakos_proto::gp::v1::reading::Reading as Wire;
    let reading = card
        .when
        .as_ref()
        .ok_or(CardFault::NoWhen)?
        .reading
        .as_ref()
        .ok_or(CardFault::NoReading)?;
    let when = match reading {
        Wire::MotionInArc(_) => Reading::MotionInArc,
        Wire::Answered(_) => Reading::Answered,
        Wire::UnansweredInArc(_) => Reading::UnansweredInArc,
        Wire::MarkedInRange(_) => Reading::MarkedInRange,
        Wire::MotionInReach(_) => return Err(CardFault::ReadByNone("motion_in_reach")),
        Wire::UnansweredInReach(_) => return Err(CardFault::ReadByNone("unanswered_in_reach")),
    };
    let act = match card
        .act
        .as_ref()
        .ok_or(CardFault::NoAct)?
        .action
        .as_ref()
        .ok_or(CardFault::NoAction)?
    {
        WireAct::Fire(_) => Act::Fire,
        WireAct::HoldFire(_) => Act::HoldFire,
        WireAct::Mark(_) => Act::Mark,
    };
    Ok(Card { when, act })
}

/// One stored card: the beacon and the kind of machine its rote is for, and
/// the card.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct RoteRow {
    /// The beacon the rote was installed at.
    pub beacon: BeaconId,
    /// The kind of machine it is for, by [`StructureKind::id`].
    pub kind: u8,
    /// The card.
    pub card: Card,
}

/// Why an install was not stored.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RoteRefusal {
    /// The rote has no card, or more than [`MAX_ROTE_CARDS`].
    CardCount,
    /// The table has no room left, which its reservation rules out.
    NoRoom,
}

/// Every installed rote, card by card, grouped by `(beacon, kind)` in
/// ascending order with each group's cards in the order they are read.
///
/// Hashed state: an install changes what a machine does. Reserved once for
/// every beacon a match may hold, so an install inside a tick allocates
/// nothing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RoteTable {
    rows: Reserved<RoteRow>,
    room: usize,
}

impl RoteTable {
    /// An empty table with room for one rote of each rote-running kind at
    /// each of `beacons` beacons.
    #[must_use]
    pub fn with_room(beacons: usize) -> RoteTable {
        let room = beacons.saturating_mul(MAX_ROTE_CARDS);
        RoteTable {
            rows: Reserved::with_capacity(room),
            room,
        }
    }

    /// Every stored card, in the table's order.
    #[must_use]
    pub fn rows(&self) -> &[RoteRow] {
        &self.rows
    }

    /// Whether nothing is installed anywhere.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The cards installed at `beacon` for `kind`, in the order they are
    /// read: empty when nothing was installed there for it.
    pub fn installed(
        &self,
        beacon: BeaconId,
        kind: StructureKind,
    ) -> impl Iterator<Item = Card> + '_ {
        let kind = kind.id();
        let from = self
            .rows
            .partition_point(move |row| (row.beacon.raw(), row.kind) < (beacon.raw(), kind));
        self.rows
            .iter()
            .skip(from)
            .take_while(move |row| row.beacon == beacon && row.kind == kind)
            .map(|row| row.card)
    }

    /// The card at `index` (from 0) of the rote a machine of `kind` homed to
    /// `beacon` runs: the installed one's, otherwise its kind's basic rote's.
    #[must_use]
    pub fn card(&self, beacon: BeaconId, kind: StructureKind, index: usize) -> Option<Card> {
        let mut installed = self.installed(beacon, kind).peekable();
        if installed.peek().is_some() {
            installed.nth(index)
        } else {
            basic(kind).get(index).copied()
        }
    }

    /// The most cards the table holds.
    #[must_use]
    pub const fn room(&self) -> usize {
        self.room
    }

    /// Install `cards` at `beacon` for `kind`, replacing whatever was there:
    /// nothing merges.
    ///
    /// # Errors
    ///
    /// [`RoteRefusal`], changing nothing.
    pub fn install(
        &mut self,
        beacon: BeaconId,
        kind: StructureKind,
        cards: &[Card],
    ) -> Result<(), RoteRefusal> {
        if cards.is_empty() || cards.len() > MAX_ROTE_CARDS {
            return Err(RoteRefusal::CardCount);
        }
        let id = kind.id();
        let held = self
            .rows
            .iter()
            .filter(|row| row.beacon == beacon && row.kind == id)
            .count();
        let after = self
            .rows
            .len()
            .saturating_sub(held)
            .saturating_add(cards.len());
        if after > self.room {
            return Err(RoteRefusal::NoRoom);
        }
        self.rows
            .retain(|row| !(row.beacon == beacon && row.kind == id));
        let mut at = self
            .rows
            .partition_point(|row| (row.beacon.raw(), row.kind) < (beacon.raw(), id));
        for card in cards {
            self.rows.insert(
                at,
                RoteRow {
                    beacon,
                    kind: id,
                    card: *card,
                },
            );
            at = at.saturating_add(1);
        }
        Ok(())
    }

    /// Drop every rote installed at `beacon`: a beacon that is gone.
    pub fn forget(&mut self, beacon: BeaconId) {
        self.rows.retain(|row| row.beacon != beacon);
    }

    /// Replace the table from a restored snapshot. `false`, changing nothing,
    /// when the rows are not grouped in ascending `(beacon, kind)` order, a
    /// group holds more than [`MAX_ROTE_CARDS`] cards, a kind runs no rote,
    /// or the rows do not fit the table's room.
    pub fn restore(&mut self, rows: &[RoteRow]) -> bool {
        if rows.len() > self.room {
            return false;
        }
        let mut run: usize = 0;
        let mut before: Option<(u32, u8)> = None;
        for row in rows {
            let key = (row.beacon.raw(), row.kind);
            let runs = StructureKind::from_id(row.kind).is_some_and(runs_a_rote);
            if !runs || before.is_some_and(|before| key < before) {
                return false;
            }
            run = if before == Some(key) {
                run.saturating_add(1)
            } else {
                1
            };
            if run > MAX_ROTE_CARDS {
                return false;
            }
            before = Some(key);
        }
        self.rows.clear();
        self.rows.extend_from_slice(rows);
        true
    }
}

/// Whether `to` lies in the quarter of the plane in front of a machine at
/// `from` that faces `facing`: quarter turns clockwise from north, seen from
/// above (0 north, +y; 1 east, +x; 2 south; 3 west), as
/// `BuildTarget.rotation_quarter_turns` reads on a `sentry` target.
///
/// The quarter is the points no further to either side than they are ahead:
/// its two edges, the diagonals, are inside, so the four facings together
/// cover the plane and a point on a diagonal is in two of them. The machine's
/// own column is in none: nothing is ahead of where it stands. Height is not
/// read here; the gun's range, which is, bounds the arc.
#[must_use]
pub fn in_quarter(facing: QuarterTurns, from: [Fx; 3], to: [Fx; 3]) -> bool {
    let [fx, fy, _] = from;
    let [tx, ty, _] = to;
    let dx = i64::from(tx.raw()).saturating_sub(i64::from(fx.raw()));
    let dy = i64::from(ty.raw()).saturating_sub(i64::from(fy.raw()));
    let (ahead, aside) = match facing.raw() {
        0 => (dy, dx),
        1 => (dx, dy),
        2 => (dy.saturating_neg(), dx),
        _ => (dx.saturating_neg(), dy),
    };
    ahead > 0 && aside.saturating_abs() <= ahead
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `card_of` maps a reading exactly when some machine that runs a rote
    /// reads it: a machine that starts to run a rote and reads a reading
    /// `card_of` refuses fails here, so the compile, the verifier and the
    /// editor's prose, which all read `card_of`, move together
    /// (decisions-log item 299).
    #[test]
    fn card_of_maps_exactly_the_readings_a_machine_reads() {
        use pharmakos_proto::gp::v1 as gp;
        use pharmakos_proto::gp::v1::reading::Reading as Wire;
        let readings = [
            Wire::MotionInArc(gp::MotionInArc {}),
            Wire::Answered(gp::Answered {}),
            Wire::UnansweredInArc(gp::UnansweredInArc {}),
            Wire::MarkedInRange(gp::MarkedInRange {}),
            Wire::MotionInReach(gp::MotionInReach {}),
            Wire::UnansweredInReach(gp::UnansweredInReach {}),
        ];
        for reading in readings {
            let read = StructureKind::ALL
                .iter()
                .any(|&kind| runs_a_rote(kind) && off_the_sensor(kind, reading).is_none());
            let card = gp::Card {
                when: Some(gp::Reading {
                    reading: Some(reading),
                }),
                act: Some(gp::CardAction {
                    action: Some(gp::card_action::Action::Fire(gp::Fire {})),
                }),
                ..gp::Card::default()
            };
            assert_eq!(card_of(&card).is_ok(), read, "{reading:?}");
        }
        let empty = gp::Card::default();
        assert_eq!(card_of(&empty), Err(CardFault::NoWhen));
    }

    /// A Sentry reads its arc and never its reach, a gun with no arc its
    /// reach and never an arc, and every machine a challenge answered and a
    /// mark (decisions-log item 299).
    #[test]
    fn each_machine_reads_only_what_its_sensor_sees() {
        use pharmakos_proto::gp::v1 as gp;
        use pharmakos_proto::gp::v1::reading::Reading as Wire;
        let readings = [
            (Wire::MotionInArc(gp::MotionInArc {}), "motion_in_arc", true),
            (
                Wire::UnansweredInArc(gp::UnansweredInArc {}),
                "unanswered_in_arc",
                true,
            ),
            (
                Wire::MotionInReach(gp::MotionInReach {}),
                "motion_in_reach",
                false,
            ),
            (
                Wire::UnansweredInReach(gp::UnansweredInReach {}),
                "unanswered_in_reach",
                false,
            ),
        ];
        for kind in [
            StructureKind::Sentry,
            StructureKind::Autocannon,
            StructureKind::Mortar,
        ] {
            let arc = has_arc(kind);
            assert_eq!(arc, kind == StructureKind::Sentry, "{kind:?}");
            for (reading, name, of_the_arc) in &readings {
                let refused = off_the_sensor(kind, *reading);
                if *of_the_arc == arc {
                    assert_eq!(refused, None, "{kind:?} reads {name}");
                } else {
                    let Some(unread) = refused else {
                        panic!("{kind:?} refuses {name}, the other sensor's reading");
                    };
                    assert_eq!(unread.reading, *name, "{kind:?} does not read {name}");
                    assert!(unread_readings(kind).contains(name));
                    // The twin is a reading this machine reads.
                    let Some((twin, _, _)) =
                        readings.iter().find(|(_, other, _)| *other == unread.twin)
                    else {
                        panic!("{name}'s twin {} is a reading", unread.twin);
                    };
                    assert_eq!(off_the_sensor(kind, *twin), None, "{kind:?} reads its twin");
                }
            }
            for shared in [
                Wire::Answered(gp::Answered {}),
                Wire::MarkedInRange(gp::MarkedInRange {}),
            ] {
                assert_eq!(off_the_sensor(kind, shared), None, "{kind:?}");
            }
        }
    }

    fn at(x: i16, y: i16) -> [Fx; 3] {
        [Fx::from_voxels(x), Fx::from_voxels(y), Fx::from_voxels(0)]
    }

    fn turns(n: u32) -> QuarterTurns {
        QuarterTurns::new(n).unwrap_or_else(|| panic!("{n} is no quarter turn"))
    }

    /// A facing, then a column straight ahead, on each diagonal and just
    /// outside one.
    type Case = (u32, [i16; 2], [i16; 2], [i16; 2], [i16; 2]);

    #[test]
    fn each_facing_covers_its_own_quarter_edges_included() {
        let here = at(10, 10);
        let cases: [Case; 4] = [
            (0, [10, 14], [6, 14], [14, 14], [15, 14]),
            (1, [14, 10], [14, 14], [14, 6], [14, 15]),
            (2, [10, 6], [14, 6], [6, 6], [5, 6]),
            (3, [6, 10], [6, 6], [6, 14], [6, 15]),
        ];
        for (facing, ahead, left, right, outside) in cases {
            let facing = turns(facing);
            assert!(in_quarter(facing, here, at(ahead[0], ahead[1])));
            assert!(in_quarter(facing, here, at(left[0], left[1])));
            assert!(in_quarter(facing, here, at(right[0], right[1])));
            assert!(!in_quarter(facing, here, at(outside[0], outside[1])));
        }
    }

    #[test]
    fn nothing_behind_or_on_the_machines_own_column_is_in_the_quarter() {
        let here = at(10, 10);
        for facing in 0..4 {
            let facing = turns(facing);
            assert!(!in_quarter(facing, here, here));
        }
        assert!(!in_quarter(turns(0), here, at(10, 6)));
        assert!(!in_quarter(turns(1), here, at(6, 10)));
        assert!(!in_quarter(turns(2), here, at(10, 14)));
        assert!(!in_quarter(turns(3), here, at(14, 10)));
    }

    #[test]
    fn the_four_quarters_cover_every_point_but_the_machines_own() {
        let here = at(0, 0);
        for x in -6_i16..=6 {
            for y in -6_i16..=6 {
                let covered = (0..4)
                    .filter(|facing| in_quarter(turns(*facing), here, at(x, y)))
                    .count();
                let expected = if x == 0 && y == 0 {
                    0
                } else if x.abs() == y.abs() {
                    2
                } else {
                    1
                };
                assert_eq!(covered, expected, "({x}, {y})");
            }
        }
    }

    fn beacon(n: u32) -> BeaconId {
        BeaconId::new(n)
    }

    #[test]
    fn a_machine_runs_the_installed_rote_or_its_kinds_basic_one() {
        let mut table = RoteTable::with_room(4);
        let sentry = StructureKind::Sentry;
        assert_eq!(table.card(beacon(1), sentry, 0), Some(SENTRY_BASIC[0]));
        assert_eq!(table.card(beacon(1), sentry, 1), None);
        assert_eq!(table.card(beacon(1), StructureKind::Autocannon, 0), None);
        let two = [SENTRY_BASIC[0], SENTRY_BASIC[0]];
        table
            .install(beacon(1), sentry, &two)
            .unwrap_or_else(|refusal| panic!("the table has room: {refusal:?}"));
        assert_eq!(table.card(beacon(1), sentry, 1), Some(two[1]));
        assert_eq!(table.card(beacon(1), sentry, 2), None);
        // Another beacon's machines still run the basic rote.
        assert_eq!(table.card(beacon(2), sentry, 1), None);
    }

    #[test]
    fn an_install_replaces_and_the_table_stays_grouped_in_order() {
        let mut table = RoteTable::with_room(4);
        let sentry = StructureKind::Sentry;
        let one = [SENTRY_BASIC[0]];
        let three = [SENTRY_BASIC[0]; 3];
        table
            .install(beacon(3), sentry, &three)
            .unwrap_or_else(|refusal| panic!("the table has room: {refusal:?}"));
        table
            .install(beacon(1), sentry, &one)
            .unwrap_or_else(|refusal| panic!("the table has room: {refusal:?}"));
        table
            .install(beacon(3), sentry, &one)
            .unwrap_or_else(|refusal| panic!("the table has room: {refusal:?}"));
        let keys: Vec<u32> = table.rows().iter().map(|row| row.beacon.raw()).collect();
        assert_eq!(keys, vec![1, 3]);
        table.forget(beacon(1));
        assert_eq!(table.rows().len(), 1);
        let kept = table.rows().to_vec();
        let mut other = RoteTable::with_room(4);
        assert!(other.restore(&kept));
        assert_eq!(other, table);
    }

    #[test]
    fn an_install_with_no_card_or_too_many_is_refused_and_changes_nothing() {
        let mut table = RoteTable::with_room(1);
        let sentry = StructureKind::Sentry;
        assert_eq!(
            table.install(beacon(1), sentry, &[]),
            Err(RoteRefusal::CardCount)
        );
        let many = [SENTRY_BASIC[0]; MAX_ROTE_CARDS + 1];
        assert_eq!(
            table.install(beacon(1), sentry, &many),
            Err(RoteRefusal::CardCount)
        );
        let full = [SENTRY_BASIC[0]; MAX_ROTE_CARDS];
        table
            .install(beacon(1), sentry, &full)
            .unwrap_or_else(|refusal| panic!("the table has room: {refusal:?}"));
        assert_eq!(
            table.install(beacon(2), sentry, &[SENTRY_BASIC[0]]),
            Err(RoteRefusal::NoRoom)
        );
        assert_eq!(table.rows().len(), MAX_ROTE_CARDS);
    }

    #[test]
    fn a_restore_refuses_rows_out_of_order_or_past_a_rotes_length() {
        let sentry = StructureKind::Sentry.id();
        let row = |b: u32, kind: u8| RoteRow {
            beacon: beacon(b),
            kind,
            card: SENTRY_BASIC[0],
        };
        let mut table = RoteTable::with_room(4);
        assert!(!table.restore(&[row(2, sentry), row(1, sentry)]));
        assert!(!table.restore(&[row(1, StructureKind::Autocannon.id())]));
        assert!(!table.restore(&[row(1, 200)]));
        let long = vec![row(1, sentry); MAX_ROTE_CARDS + 1];
        assert!(!table.restore(&long));
        assert!(table.is_empty());
    }
}
