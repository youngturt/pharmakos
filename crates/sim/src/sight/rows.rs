// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! M7's sensing rows, typed at load (`docs/design/sensing.md`; M7's
//! `sense0`, decisions-log item 352): each kind's eye and top heights, which a
//! line of sight runs between ([`super::line`]), and the `sensing` block's
//! rooms and times. Nothing in the tick reads them yet: the `sense1` lanes do,
//! each from the row its proto comment names.

use core::num::{NonZeroU16, NonZeroU32};

use pharmakos_proto::gp;

use crate::ears::ROUND_TICKS;
use crate::rules::RulesError;

/// One height a line of sight is drawn at, in whole voxels above the top
/// surface of the column a thing stands on ([`super::line::End`]'s scale):
/// at least 1, so nothing stands flush with the ground it is on, and no more
/// than the map's height, past which a height says nothing more, nor than an
/// end of a line can hold over the map's tallest ground (`rules.rs`'s
/// `height_room_of`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Height(i16);

impl Height {
    /// A bare place's height: a voxel's top face, as a unit's (every unit
    /// kind stands 1 high today). What a line is drawn to when only a place
    /// is known: a sighting's place, a wall's top voxel, a feed line's place.
    pub const PLACE: Height = Height(1);

    /// The rules row `field` as a height, at most `most` voxels.
    ///
    /// # Errors
    ///
    /// [`RulesError::OutOfRange`] for nought, or for more than `most`.
    pub fn read(field: &str, voxels: u32, most: i16) -> Result<Height, RulesError> {
        match i16::try_from(voxels) {
            Ok(height) if height >= 1 && height <= most => Ok(Height(height)),
            Ok(_) | Err(_) => Err(RulesError::OutOfRange {
                field: field.to_owned(),
                value: format!(
                    "{voxels}; a height is at least 1 voxel, or a thing would stand flush with \
                     its ground, and at most {most}, the map's height and what a line of sight \
                     can hold over its tallest ground"
                ),
            }),
        }
    }

    /// In whole voxels.
    #[must_use]
    pub const fn voxels(self) -> i16 {
        self.0
    }
}

/// A kind's two heights: where its eye stands, and how high it stands to be
/// seen (`eye_height_voxels`, `top_height_voxels`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Heights {
    /// Its eye's height.
    pub eye: Height,
    /// Its top's height.
    pub top: Height,
}

impl Heights {
    /// The two rows of the kind at `path` (`units.raider`, `commander`).
    ///
    /// # Errors
    ///
    /// As [`Height::read`], naming the row.
    pub fn read(path: &str, eye: u32, top: u32, most: i16) -> Result<Heights, RulesError> {
        Ok(Heights {
            eye: Height::read(&format!("{path}.eye_height_voxels"), eye, most)?,
            top: Height::read(&format!("{path}.top_height_voxels"), top, most)?,
        })
    }
}

/// The `sensing` block (`rules.proto`'s `Sensing`), typed at load: every
/// room at least 1, and every time a positive whole number of ticks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SensingRows {
    /// `group_room_per_stake`: the rows of a cabled group other than the
    /// core's, for each Stake in it; the core's group holds the full room.
    pub group_room_per_stake: NonZeroU32,
    /// `unit_room`: a unit's rows away from its Stakes.
    pub unit_room: NonZeroU32,
    /// `unit_strike_off_ms`, in ticks: how old a look of a unit must be before
    /// a machine that sees its place empty strikes it off (the owner's
    /// answer, item 351 (6); the age of the look, and not a count of ticks
    /// the place was watched, is the main session's reading).
    pub unit_strike_off_ticks: NonZeroU32,
    /// `ground_clusters_per_tick`: clusters of ground mended a tick, between
    /// all the seats.
    pub ground_clusters_per_tick: NonZeroU32,
    /// `surprise_searches_per_tick`: searches for a way round a tick, across
    /// all units.
    pub surprise_searches_per_tick: NonZeroU32,
    /// `shut_in_wait_ms`, in ticks.
    pub shut_in_wait_ticks: NonZeroU32,
    /// `news_room`: untold news lines a unit or a group carries.
    pub news_room: NonZeroU32,
    /// `unit_ground_room`: the columns a unit learns.
    pub unit_ground_room: NonZeroU32,
    /// `group_ground_room`: the columns a cut-off group keeps.
    pub group_ground_room: NonZeroU32,
    /// `gunfire_reach_voxels`: how far off gunfire is heard faintly, over open
    /// ground and in quiet air ([`crate::air::Loudness::reaching`]).
    pub gunfire_reach_voxels: NonZeroU16,
    /// `gunfire_silence_ms`, in ticks: how long a square is silent before firing
    /// from it is a new noise.
    pub gunfire_silence_ticks: NonZeroU32,
    /// `gunfire_anew_ms`, in ticks: how long a square fires before its firing is a
    /// new noise.
    pub gunfire_anew_ticks: NonZeroU32,
    /// `ear_memory_ms`, in ticks: how long a hearing is kept after the last shot
    /// heard.
    pub ear_memory_ticks: NonZeroU32,
    /// `unit_ear_room`: the hearings a unit keeps.
    pub unit_ear_room: NonZeroU32,
    /// `group_ear_room`: the hearings a group cut off from the core keeps.
    pub group_ear_room: NonZeroU32,
    /// `seat_ear_room`: the hearings a seat keeps.
    pub seat_ear_room: NonZeroU32,
    /// `ear_tight_squares`: a patch of at most so many squares is a place.
    pub ear_tight_squares: NonZeroU32,
}

impl SensingRows {
    /// Read the block.
    ///
    /// # Errors
    ///
    /// [`RulesError::MissingBlock`] for a table with no `sensing` block, and
    /// [`RulesError::OutOfRange`] for a room of nought or a time that is
    /// nought, past a tick counter or no whole number of ticks.
    pub fn read(message: &gp::v1::RulesTable) -> Result<SensingRows, RulesError> {
        let sensing = message
            .sensing
            .as_ref()
            .ok_or(RulesError::MissingBlock("sensing"))?;
        let room = |field: &str, value: u32| {
            NonZeroU32::new(value).ok_or_else(|| RulesError::OutOfRange {
                field: format!("sensing.{field}"),
                value: "0; a room of nought holds nothing, so nothing would be known".to_owned(),
            })
        };
        let ticks = |field: &str, ms: u32| {
            let path = format!("sensing.{field}");
            u32::try_from(crate::study::whole_ticks(&path, ms)?)
                .ok()
                .and_then(NonZeroU32::new)
                .ok_or_else(|| RulesError::OutOfRange {
                    field: path,
                    value: format!("{ms}; a wait is a positive time"),
                })
        };
        // Every machine has its turn to listen in a round, so a noise lasts one.
        let round = |field: &str, ms: u32| {
            let read = ticks(field, ms)?;
            if read.get() < ROUND_TICKS {
                return Err(RulesError::OutOfRange {
                    field: format!("sensing.{field}"),
                    value: format!(
                        "{ms}; not every machine listens in less than {ROUND_TICKS} ticks"
                    ),
                });
            }
            Ok(read)
        };
        Ok(SensingRows {
            group_room_per_stake: room("group_room_per_stake", sensing.group_room_per_stake)?,
            unit_room: room("unit_room", sensing.unit_room)?,
            unit_strike_off_ticks: ticks("unit_strike_off_ms", sensing.unit_strike_off_ms)?,
            ground_clusters_per_tick: room(
                "ground_clusters_per_tick",
                sensing.ground_clusters_per_tick,
            )?,
            surprise_searches_per_tick: room(
                "surprise_searches_per_tick",
                sensing.surprise_searches_per_tick,
            )?,
            shut_in_wait_ticks: ticks("shut_in_wait_ms", sensing.shut_in_wait_ms)?,
            news_room: room("news_room", sensing.news_room)?,
            unit_ground_room: room("unit_ground_room", sensing.unit_ground_room)?,
            group_ground_room: room("group_ground_room", sensing.group_ground_room)?,
            gunfire_reach_voxels: u16::try_from(sensing.gunfire_reach_voxels)
                .ok()
                .and_then(NonZeroU16::new)
                .ok_or_else(|| RulesError::OutOfRange {
                    field: "sensing.gunfire_reach_voxels".to_owned(),
                    value: format!(
                        "{}; gunfire is heard from 1 to {} voxels off",
                        sensing.gunfire_reach_voxels,
                        u16::MAX
                    ),
                })?,
            gunfire_silence_ticks: round("gunfire_silence_ms", sensing.gunfire_silence_ms)?,
            gunfire_anew_ticks: round("gunfire_anew_ms", sensing.gunfire_anew_ms)?,
            ear_memory_ticks: round("ear_memory_ms", sensing.ear_memory_ms)?,
            unit_ear_room: room("unit_ear_room", sensing.unit_ear_room)?,
            group_ear_room: room("group_ear_room", sensing.group_ear_room)?,
            seat_ear_room: room("seat_ear_room", sensing.seat_ear_room)?,
            ear_tight_squares: room("ear_tight_squares", sensing.ear_tight_squares)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn committed() -> gp::v1::RulesTable {
        let path = crate::default_rules_path()
            .unwrap_or_else(|| std::path::PathBuf::from("../../rules/rules.v1.json"));
        crate::rules::RulesTable::load(&path)
            .unwrap_or_else(|error| panic!("the committed table: {error}"))
            .message()
            .clone()
    }

    /// The committed rows load as `sensing.md` and the owner's answer state
    /// them; each kind's heights are equal, so what sees is seen.
    #[test]
    fn the_committed_rows_load_as_sensing_md_states_them() {
        let table = crate::rules::RulesTable::from_message(&committed())
            .unwrap_or_else(|error| panic!("{error:?}"));
        let rows = table.sensing();
        let n = |value: u32| NonZeroU32::new(value).unwrap_or_else(|| panic!("{value}"));
        assert_eq!(
            *rows,
            SensingRows {
                group_room_per_stake: n(160),
                unit_room: n(32),
                unit_strike_off_ticks: n(1_200),
                ground_clusters_per_tick: n(2),
                surprise_searches_per_tick: n(1),
                shut_in_wait_ticks: n(200),
                news_room: n(8),
                unit_ground_room: n(64),
                group_ground_room: n(256),
                gunfire_reach_voxels: NonZeroU16::new(96).unwrap_or_else(|| panic!("96")),
                gunfire_silence_ticks: n(200),
                gunfire_anew_ticks: n(1_200),
                ear_memory_ticks: n(3_600),
                unit_ear_room: n(16),
                group_ear_room: n(64),
                seat_ear_room: n(128),
                ear_tight_squares: n(6),
            }
        );
        let gun = table
            .structure(crate::tables::StructureKind::Sentry)
            .unwrap_or_else(|| panic!("the Sentry's row"));
        assert_eq!((gun.heights.eye.voxels(), gun.heights.top.voxels()), (3, 3));
        let scout = table.unit(crate::tables::UnitKind::Scout);
        assert_eq!(scout.heights.eye, scout.heights.top);
    }

    /// Every room of nought, and every time of nought or off the tick, is
    /// refused naming its row; a missing block is refused.
    #[test]
    fn the_rules_door_refuses_an_empty_room_or_a_time_of_nought() {
        type Damage = fn(&mut gp::v1::rules_table::Sensing);
        let damages: [(Damage, &str); 24] = [
            (
                |s| s.group_room_per_stake = 0,
                "sensing.group_room_per_stake",
            ),
            (|s| s.unit_room = 0, "sensing.unit_room"),
            (|s| s.unit_strike_off_ms = 0, "sensing.unit_strike_off_ms"),
            (|s| s.unit_strike_off_ms = 30, "sensing.unit_strike_off_ms"),
            (
                |s| s.ground_clusters_per_tick = 0,
                "sensing.ground_clusters_per_tick",
            ),
            (
                |s| s.surprise_searches_per_tick = 0,
                "sensing.surprise_searches_per_tick",
            ),
            (|s| s.shut_in_wait_ms = 0, "sensing.shut_in_wait_ms"),
            (|s| s.shut_in_wait_ms = 70, "sensing.shut_in_wait_ms"),
            (|s| s.news_room = 0, "sensing.news_room"),
            (|s| s.unit_ground_room = 0, "sensing.unit_ground_room"),
            (|s| s.group_ground_room = 0, "sensing.group_ground_room"),
            (
                |s| s.gunfire_reach_voxels = 0,
                "sensing.gunfire_reach_voxels",
            ),
            (
                |s| s.gunfire_reach_voxels = 65_536,
                "sensing.gunfire_reach_voxels",
            ),
            (|s| s.gunfire_silence_ms = 0, "sensing.gunfire_silence_ms"),
            (|s| s.gunfire_silence_ms = 70, "sensing.gunfire_silence_ms"),
            (|s| s.gunfire_silence_ms = 450, "sensing.gunfire_silence_ms"),
            (|s| s.gunfire_anew_ms = 0, "sensing.gunfire_anew_ms"),
            (|s| s.gunfire_anew_ms = 450, "sensing.gunfire_anew_ms"),
            (|s| s.ear_memory_ms = 0, "sensing.ear_memory_ms"),
            (|s| s.ear_memory_ms = 450, "sensing.ear_memory_ms"),
            (|s| s.unit_ear_room = 0, "sensing.unit_ear_room"),
            (|s| s.group_ear_room = 0, "sensing.group_ear_room"),
            (|s| s.seat_ear_room = 0, "sensing.seat_ear_room"),
            (|s| s.ear_tight_squares = 0, "sensing.ear_tight_squares"),
        ];
        for (damage, named) in damages {
            let mut message = committed();
            damage(message.sensing.get_or_insert_with(Default::default));
            match SensingRows::read(&message) {
                Err(RulesError::OutOfRange { field, .. }) => assert_eq!(field, named),
                other => panic!("{named}: {other:?}"),
            }
        }
        let mut message = committed();
        message.sensing = None;
        assert_eq!(
            SensingRows::read(&message),
            Err(RulesError::MissingBlock("sensing"))
        );
    }

    /// A gun's eye, or a Stake's, at or below the lowest wall is refused at
    /// load naming the row; one voxel above it loads; an unarmed structure's
    /// may stand lower; and a height of nought is refused on any kind.
    #[test]
    fn a_guns_eye_at_or_below_the_lowest_wall_is_refused() {
        type Row =
            fn(&mut gp::v1::rules_table::Structures) -> &mut gp::v1::rules_table::StructureKind;
        let rows: [(Row, &str); 4] = [
            (
                |s| s.beacon.get_or_insert_with(Default::default),
                "structures.beacon",
            ),
            (
                |s| s.autocannon.get_or_insert_with(Default::default),
                "structures.autocannon",
            ),
            (
                |s| s.mortar.get_or_insert_with(Default::default),
                "structures.mortar",
            ),
            (
                |s| s.sentry.get_or_insert_with(Default::default),
                "structures.sentry",
            ),
        ];
        for (row, named) in rows {
            for (eye, loads) in [(2, false), (3, true)] {
                let mut message = committed();
                let structures = message.structures.get_or_insert_with(Default::default);
                row(structures).eye_height_voxels = eye;
                match crate::rules::RulesTable::from_message(&message) {
                    Ok(_) => assert!(loads, "{named} at {eye}"),
                    Err(RulesError::GunBelowWall {
                        gun,
                        eye: said,
                        wall,
                    }) => {
                        assert!(!loads, "{named} at {eye}");
                        assert_eq!((gun, i32::from(said), wall), (named, 2, 2));
                    }
                    Err(other) => panic!("{named} at {eye}: {other:?}"),
                }
            }
        }
        let mut message = committed();
        let structures = message.structures.get_or_insert_with(Default::default);
        structures
            .generator
            .get_or_insert_with(Default::default)
            .eye_height_voxels = 2;
        assert!(crate::rules::RulesTable::from_message(&message).is_ok());
        let mut message = committed();
        message
            .units
            .get_or_insert_with(Default::default)
            .raider
            .get_or_insert_with(Default::default)
            .eye_height_voxels = 65;
        match crate::rules::RulesTable::from_message(&message) {
            Err(RulesError::OutOfRange { field, .. }) => {
                assert_eq!(field, "units.raider.eye_height_voxels");
            }
            other => panic!("{other:?}"),
        }
        let mut message = committed();
        message
            .commander
            .get_or_insert_with(Default::default)
            .top_height_voxels = 0;
        match crate::rules::RulesTable::from_message(&message) {
            Err(RulesError::OutOfRange { field, .. }) => {
                assert_eq!(field, "commander.top_height_voxels");
            }
            other => panic!("{other:?}"),
        }
    }

    /// A height is refused at nought and past the map, and taken between.
    #[test]
    fn a_height_is_at_least_one_and_at_most_the_map() {
        assert!(Height::read("h", 0, 64).is_err());
        assert_eq!(Height::read("h", 1, 64).map(Height::voxels), Ok(1));
        assert_eq!(Height::read("h", 64, 64).map(Height::voxels), Ok(64));
        assert!(Height::read("h", 65, 64).is_err());
        assert!(Height::read("h", u32::MAX, 64).is_err());
    }

    /// On a map so tall that a line's end over its tallest ground would pass
    /// an `i16` at the map's own height, a height is bounded by that room
    /// instead: the most that loads is the room, and one more is refused.
    #[test]
    fn a_height_is_bounded_by_what_a_lines_end_can_hold() {
        let room = u32::try_from(i16::MAX - 20_000).unwrap_or_else(|_| panic!("a room"));
        let load = |eye: u32| {
            let mut message = committed();
            message.map.get_or_insert_with(Default::default).size_z = 20_000;
            message
                .units
                .get_or_insert_with(Default::default)
                .raider
                .get_or_insert_with(Default::default)
                .eye_height_voxels = eye;
            crate::rules::RulesTable::from_message(&message).map(|_| ())
        };
        match load(room + 1) {
            Err(RulesError::OutOfRange { field, .. }) => {
                assert_eq!(field, "units.raider.eye_height_voxels");
            }
            other => panic!("{other:?}"),
        }
        // The room itself gets past the height check, whatever a map that
        // tall then meets in the rest of the load.
        if let Err(RulesError::OutOfRange { field, .. }) = load(room) {
            assert_ne!(
                field, "units.raider.eye_height_voxels",
                "the room itself loads"
            );
        }
    }
}
