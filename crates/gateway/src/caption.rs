// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! **Captions**: a feed line written to be read over the vista (the watch
//! pass's W4, decisions-log item 286).
//!
//! A caption is a narrator's line beside an event's `text`, which stays as it
//! is (the built-in operator reads `text`). Its facts are kept on the line
//! when it is published ([`Caption`]), and its words are written when the
//! line is read, for the seat that reads it ([`crate::strings::caption`]):
//! "Your raider is down." to its owner, "Easy's raider is down." to the seat
//! that watched it fall. A caption tells nothing its line does not already
//! carry to that seat: a line's audience is unchanged, and every fact a
//! caption names is one the line's reader had in sight (its own asset, or one
//! in its sight at the tick and the place it fell). A killing shot's caption
//! follows its line ([`crate::strings::killing_shot_line`]): where the line
//! cannot name the firer or the victim, or names no victim because another
//! seat's fell out of the firer's sight, there is no caption.
//!
//! Captions go to the lobby's human seat, through its own client's token, and
//! to nobody else: not a built-in seat, not an advisor, not the external seat
//! ([`crate::surface`]'s feed read). They are not saved: a line of the last
//! Push that a resume restores carries none, as a caption is for watching the
//! Push live.

use pharmakos_sim::events::{Event, EventKind, KillingShot};
use pharmakos_sim::knowledge::AssetId;
use pharmakos_sim::tables::{SeatId, StructureKind, UnitKind};

use crate::strings::{ShotSight, Title};

/// What a caption says happened, with the facts its words need.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Caption {
    /// `owner`'s asset was destroyed, or its commander fell.
    Lost {
        /// Whose it was.
        owner: SeatId,
        /// What it was.
        what: Thing,
        /// The seat whose own killing shot's caption already tells this death
        /// ([`Caption::Downed`]): that seat reads no second caption of it.
        told_by: Option<SeatId>,
    },
    /// `owner`'s structure was finished.
    Finished {
        /// Whose it is.
        owner: SeatId,
        /// Its blueprint's name.
        what: &'static str,
    },
    /// `seat` was defeated.
    Out {
        /// The seat.
        seat: SeatId,
    },
    /// The match ended, won by `winner` when one seat won.
    Ended {
        /// The winner, or `None` for a shared win or none.
        winner: Option<SeatId>,
    },
    /// The reading seat's own asset's shot destroyed `victim` of
    /// `victim_seat`: the reader is always the firer's seat, the line being
    /// private to it.
    Downed {
        /// The firer's name, `None` when its row had gone as the shot landed.
        firer: Option<&'static str>,
        /// Whose the victim was.
        victim_seat: SeatId,
        /// What it was.
        victim: Thing,
    },
    /// `owner`'s Attack beacon launched its force.
    Launched {
        /// Whose force.
        owner: SeatId,
        /// More than one raider.
        many: bool,
    },
    /// `owner`'s demolition charge cut a breach.
    Breach {
        /// Whose charge.
        owner: SeatId,
    },
    /// News came home to a Stake of the reading seat's: the first of the lines
    /// told there on one tick carries it for all of them ([`crate::surface`]).
    Homecoming {
        /// The Stake's own name, its ordinal.
        stake: u32,
    },
}

/// An asset a caption names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Thing {
    /// A unit other than the commander, by its kind's name.
    Unit(&'static str),
    /// A structure, by its blueprint's name.
    Structure(&'static str),
    /// A beacon.
    Beacon,
    /// A commander.
    Commander,
}

impl Caption {
    /// The caption of `event`, `shot` being what a killing shot's firer saw;
    /// `None` for a kind that has none, for an event with no seat to name,
    /// and for a value this build cannot read, which the line's `text` says
    /// in its own words ([`crate::strings::event_text`]).
    #[must_use]
    pub fn of(event: &Event, shot: ShotSight) -> Option<Caption> {
        let seat = event.seat;
        match event.kind {
            EventKind::UnitDestroyed => Some(Caption::Lost {
                owner: seat?,
                what: Thing::Unit(unit_name(event.value)?),
                told_by: None,
            }),
            EventKind::StructureDestroyed => Some(Caption::Lost {
                owner: seat?,
                what: Thing::Structure(structure_name(event.value)?),
                told_by: None,
            }),
            EventKind::BeaconDestroyed => Some(Caption::Lost {
                owner: seat?,
                what: Thing::Beacon,
                told_by: None,
            }),
            EventKind::CommanderDied => Some(Caption::Lost {
                owner: seat?,
                what: Thing::Commander,
                told_by: None,
            }),
            EventKind::StructureCompleted => Some(Caption::Finished {
                owner: seat?,
                what: structure_name(event.value)?,
            }),
            EventKind::SeatEliminated => Some(Caption::Out { seat: seat? }),
            EventKind::MatchEnded => Some(Caption::Ended { winner: seat }),
            EventKind::KillingShot => downed(event, shot),
            EventKind::AttackLaunched => Some(Caption::Launched {
                owner: seat?,
                many: event.value > 1,
            }),
            EventKind::ChargeDetonated => Some(Caption::Breach { owner: seat? }),
            _ => None,
        }
    }

    /// Whether `viewer` reads this caption: every seat its line goes to does,
    /// except the seat whose own killing shot's caption already tells the same
    /// death, so one death is one caption.
    #[must_use]
    pub fn for_reader(self, viewer: SeatId) -> bool {
        !matches!(self, Caption::Lost { told_by: Some(seat), .. } if seat == viewer)
    }
}

/// The captions of one tick's batch of events, in order, `shots[i]` being
/// what `events[i]`'s firer saw: each event's own ([`Caption::of`]), a death
/// marked with the seat whose captioned killing shot in the same batch tells
/// it ([`Caption::for_reader`]).
#[must_use]
pub fn of_batch(events: &[Event], shots: &[ShotSight]) -> Vec<Option<Caption>> {
    // The deaths a seat's own killing shot's caption tells: the victim and the
    // firer's seat.
    let told: Vec<(AssetId, SeatId)> = events
        .iter()
        .zip(shots)
        .filter_map(|(event, shot)| match Caption::of(event, *shot)? {
            Caption::Downed { .. } => {
                Some((KillingShot::of_value(event.value)?.victim, event.seat?))
            }
            _ => None,
        })
        .collect();
    events
        .iter()
        .zip(shots)
        .map(|(event, shot)| {
            let caption = Caption::of(event, *shot)?;
            Some(match caption {
                Caption::Lost { owner, what, .. } => Caption::Lost {
                    owner,
                    what,
                    told_by: told
                        .iter()
                        .find(|(victim, _)| Some(*victim) == event.subject)
                        .map(|(_, firer)| *firer),
                },
                other => other,
            })
        })
        .collect()
}

/// A killing shot's caption: the firer's seat is the reader; a victim of
/// another seat's is named only where the firer's seat saw it fall.
fn downed(event: &Event, shot: ShotSight) -> Option<Caption> {
    let firer_seat = event.seat?;
    let killing = KillingShot::of_value(event.value)?;
    // The firer as its line names it: by its kind, as its seat alone when its
    // row had gone, and with no caption where the line cannot read it.
    let firer = match crate::strings::asset_title(event.subject, killing.firer_kind) {
        Title::Named(_) => Some(shot_name(thing_of(event.subject?, killing.firer_kind)?)),
        Title::NoKind => None,
        Title::Unreadable => return None,
    };
    let Title::Named(_) = crate::strings::asset_title(Some(killing.victim), killing.victim_kind)
    else {
        return None;
    };
    if killing.victim_seat != firer_seat && shot == ShotSight::Unseen {
        return None;
    }
    Some(Caption::Downed {
        firer,
        victim_seat: killing.victim_seat,
        victim: thing_of(killing.victim, killing.victim_kind)?,
    })
}

/// A firer's name in a caption.
const fn shot_name(thing: Thing) -> &'static str {
    match thing {
        Thing::Unit(name) | Thing::Structure(name) => name,
        Thing::Beacon => crate::strings::CAPTION_BEACON,
        Thing::Commander => crate::strings::CAPTION_COMMANDER,
    }
}

/// An asset as a caption names it, by its id's table and kind.
fn thing_of(asset: AssetId, kind: Option<core::num::NonZeroU8>) -> Option<Thing> {
    match (asset.tag(), kind) {
        (AssetId::TAG_BEACON, _) => Some(Thing::Beacon),
        (AssetId::TAG_UNIT, Some(kind)) => match UnitKind::from_id(kind.get())? {
            UnitKind::Commander => Some(Thing::Commander),
            other => Some(Thing::Unit(crate::strings::unit_noun(other))),
        },
        (AssetId::TAG_STRUCTURE, Some(kind)) => Some(Thing::Structure(
            pharmakos_plan_core::vocabulary::blueprint_title(StructureKind::from_id(kind.get())?),
        )),
        _ => None,
    }
}

/// A unit kind's name from an event's value; `None` for a value that names no
/// kind, whose line's `text` the string table writes for itself.
fn unit_name(value: i64) -> Option<&'static str> {
    match u8::try_from(value) {
        Ok(id) => UnitKind::from_id(id).map(crate::strings::unit_noun),
        Err(_) => None,
    }
}

/// A structure kind's name from an event's value; `None` for a value that
/// names no kind.
fn structure_name(value: i64) -> Option<&'static str> {
    match u8::try_from(value) {
        Ok(id) => StructureKind::from_id(id).map(pharmakos_plan_core::vocabulary::blueprint_title),
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Caption, Thing};
    use crate::strings::ShotSight;
    use pharmakos_sim::events::{Event, EventKind};
    use pharmakos_sim::math::quantity::Tick;
    use pharmakos_sim::tables::{SeatId, StructureKind, UnitKind};

    fn event(kind: EventKind, seat: Option<u8>, value: i64) -> Event {
        Event {
            tick: Tick::new(1),
            seq: 0,
            kind,
            seat: seat.map(SeatId::new),
            subject: None,
            at: None,
            value,
            told_at: None,
            knower: None,
        }
    }

    /// Each captioned kind reads its facts from the event; a kind with no
    /// caption, an event with no seat to name and a value this build cannot
    /// read have none.
    #[test]
    fn a_caption_reads_its_facts_from_the_event() {
        let seen = ShotSight::Seen;
        let raider = i64::from(UnitKind::Raider.id());
        assert_eq!(
            Caption::of(&event(EventKind::UnitDestroyed, Some(1), raider), seen),
            Some(Caption::Lost {
                owner: SeatId::new(1),
                what: Thing::Unit("raider"),
                told_by: None,
            })
        );
        let sentry = i64::from(StructureKind::Sentry.id());
        assert_eq!(
            Caption::of(&event(EventKind::StructureCompleted, Some(0), sentry), seen),
            Some(Caption::Finished {
                owner: SeatId::new(0),
                what: pharmakos_plan_core::vocabulary::blueprint_title(StructureKind::Sentry),
            })
        );
        assert_eq!(
            Caption::of(&event(EventKind::MatchEnded, None, 0), seen),
            Some(Caption::Ended { winner: None })
        );
        assert_eq!(
            Caption::of(&event(EventKind::AttackLaunched, Some(0), 3), seen),
            Some(Caption::Launched {
                owner: SeatId::new(0),
                many: true,
            })
        );
        assert_eq!(
            Caption::of(&event(EventKind::UnitDestroyed, None, raider), seen),
            None
        );
        assert_eq!(
            Caption::of(&event(EventKind::UnitDestroyed, Some(1), 250), seen),
            None
        );
        assert_eq!(
            Caption::of(&event(EventKind::StructureDestroyed, None, sentry), seen),
            None
        );
        assert_eq!(
            Caption::of(&event(EventKind::PushStarted, None, 1_000), seen),
            None
        );
    }

    /// A killing shot's caption follows its line: the firer by its kind, by its
    /// seat alone when its row had gone ("Your fire"), a beacon as a beacon,
    /// and no caption where the line cannot read the firer or the victim, or
    /// where another seat's victim fell out of sight.
    #[test]
    fn a_killing_shots_caption_follows_its_line() {
        use core::num::NonZeroU8;
        use pharmakos_sim::events::KillingShot;
        use pharmakos_sim::knowledge::AssetId;
        use pharmakos_sim::tables::{BeaconId, StructureId, UnitId};
        let sentry = AssetId::of_structure(StructureId::new(4)).expect("an id");
        let stake = AssetId::of_beacon(BeaconId::new(2)).expect("an id");
        let raider = AssetId::of_unit(UnitId::new(9)).expect("an id");
        let raider_kind = NonZeroU8::new(UnitKind::Raider.id());
        let sentry_kind = NonZeroU8::new(StructureKind::Sentry.id());
        let shot = |firer: Option<AssetId>,
                    firer_kind: Option<NonZeroU8>,
                    victim_kind: Option<NonZeroU8>,
                    sight: ShotSight| {
            let mut told = event(
                EventKind::KillingShot,
                Some(0),
                KillingShot {
                    victim: raider,
                    victim_seat: SeatId::new(1),
                    victim_kind,
                    firer_kind,
                    victim_pursuing: false,
                    victim_attacking: false,
                }
                .value(),
            );
            told.subject = firer;
            Caption::of(&told, sight)
        };
        let downed = |firer: Option<&'static str>| {
            Some(Caption::Downed {
                firer,
                victim_seat: SeatId::new(1),
                victim: Thing::Unit("raider"),
            })
        };
        let seen = ShotSight::Seen;
        assert_eq!(
            shot(Some(sentry), sentry_kind, raider_kind, seen),
            downed(Some(pharmakos_plan_core::vocabulary::blueprint_title(
                StructureKind::Sentry
            )))
        );
        assert_eq!(
            shot(Some(sentry), None, raider_kind, seen),
            downed(None),
            "its row had gone"
        );
        assert_eq!(
            shot(Some(stake), None, raider_kind, seen),
            downed(Some(crate::strings::CAPTION_BEACON)),
            "a beacon fires as a beacon"
        );
        assert_eq!(
            shot(None, sentry_kind, raider_kind, seen),
            None,
            "no firer to read"
        );
        assert_eq!(
            shot(Some(stake), sentry_kind, raider_kind, seen),
            None,
            "a beacon has no kind"
        );
        assert_eq!(
            shot(Some(sentry), NonZeroU8::new(250), raider_kind, seen),
            None,
            "a kind this build has no name for"
        );
        assert_eq!(
            shot(Some(sentry), sentry_kind, None, seen),
            None,
            "a victim with no kind"
        );
        assert_eq!(
            shot(Some(sentry), sentry_kind, raider_kind, ShotSight::Unseen),
            None,
            "out of sight"
        );
    }

    /// One death, one caption: the seat whose killing shot is captioned reads
    /// no second caption of the death it caused; the victim's own seat and a
    /// witness still read the death, and a shot out of sight tells nothing.
    #[test]
    fn a_death_told_by_its_killing_shot_is_not_captioned_again_for_the_firer() {
        use super::of_batch;
        use core::num::NonZeroU8;
        use pharmakos_sim::events::KillingShot;
        use pharmakos_sim::knowledge::AssetId;
        use pharmakos_sim::tables::{StructureId, UnitId};
        let raider = AssetId::of_unit(UnitId::new(9)).expect("an id");
        let mut died = event(
            EventKind::UnitDestroyed,
            Some(1),
            i64::from(UnitKind::Raider.id()),
        );
        died.subject = Some(raider);
        let mut killed = event(
            EventKind::KillingShot,
            Some(0),
            KillingShot {
                victim: raider,
                victim_seat: SeatId::new(1),
                victim_kind: NonZeroU8::new(UnitKind::Raider.id()),
                firer_kind: NonZeroU8::new(StructureKind::Sentry.id()),
                victim_pursuing: false,
                victim_attacking: false,
            }
            .value(),
        );
        killed.subject = Some(AssetId::of_structure(StructureId::new(4)).expect("an id"));
        let batch = [died, killed];
        let seen = of_batch(&batch, &[ShotSight::Seen, ShotSight::Seen]);
        let Some(Some(death)) = seen.first().copied() else {
            panic!("the death has a caption: {seen:?}");
        };
        assert!(
            !death.for_reader(SeatId::new(0)),
            "the firer's seat reads the shot"
        );
        assert!(death.for_reader(SeatId::new(1)), "the victim's seat");
        assert!(death.for_reader(SeatId::new(2)), "a witness");
        let unseen = of_batch(&batch, &[ShotSight::Seen, ShotSight::Unseen]);
        let Some(Some(death)) = unseen.first().copied() else {
            panic!("the death has a caption: {unseen:?}");
        };
        assert!(death.for_reader(SeatId::new(0)), "the shot named no victim");
    }
}
