// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The one place the world's types become the wire's.
//!
//! Every method of the slice answers with `gp.api.v1` shapes over `gp.v1`
//! values, and every one of those conversions is a decision: a fixed-point
//! position becomes a whole voxel by *flooring*, a [`MandateKind`] of the sim
//! becomes the one the verifier's [`KnownBeacon`] carries. Written once here
//! rather than four times in four handlers, because two handlers that round a
//! position differently would show a player a beacon in two places.
//!
//! A beacon's **name** is not here: since S1 it depends on who is asking -- a
//! seat's own beacons are its per-seat `b_NN`, anybody else's an `e_NN` minted
//! per viewer -- so it is [`crate::viewfeed::ViewFeed::beacon_name`]'s, and
//! the spelling is the sim's ([`pharmakos_sim::tables::own_beacon_name`]),
//! the one place the gateway, the verifier and the interpreter agree on it.
//!
//! Nothing here reads a rules row, steps anything or decides who may see what.
//! Fog is [`crate::fog`]'s and the tick is [`crate::time`]'s.

use pharmakos_proto::gp::v1::Voxel;
use pharmakos_proto::gp::v1::beacon_filter::MandateKind as WireMandate;
use pharmakos_proto::said;
use pharmakos_sim::knowledge::Position;
use pharmakos_sim::math::fixed::Fx;
use pharmakos_sim::math::quantity::{Hp, Money};
use pharmakos_sim::seams::MandateKind;
use pharmakos_sim::tables::{SeatId, StructureKind, UnitKind};

use crate::error::Error;

/// A fixed-point position as the whole voxel it stands in.
///
/// **Floors**, on every axis, including below zero -- [`Fx::floor_voxels`] is
/// the sim's own rule and this is the only rounding the wire ever sees. A
/// truncation toward zero would put a unit at `x = -0.5` in voxel 0 and a unit
/// at `x = 0.5` in voxel 0 as well, which is two different places with one
/// name.
#[must_use]
pub fn voxel_of(at: [Fx; 3]) -> Voxel {
    let [x, y, z] = at;
    Voxel {
        x: x.floor_voxels(),
        y: y.floor_voxels(),
        z: z.floor_voxels(),
    }
}

/// Hit points as the wire's whole, unsigned HP (`ViewEntity.hp`,
/// `BeaconSummary.hp` and their `max_hp`).
///
/// By `try_from` and never by a cast or a saturation (S2's plan, E7; the
/// carry of decisions-log item 145 (5)): the sim clamps hit points at zero, so
/// a figure below it is the sim and the gateway disagreeing, and it is said
/// rather than written as a number a reader would take for an answer.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for hit points below zero.
pub fn hp_wire(hp: Hp) -> Result<u32, Error> {
    let raw = hp.raw();
    u32::try_from(raw).map_err(|_| {
        Error::internal(said!(
            "the sim holds {} hit points, below the zero it clamps at, so the wire's whole HP \
             cannot carry them",
            raw
        ))
    })
}

/// A `$` figure as the wire's whole `int32` dollars.
///
/// As [`hp_wire`]: by `try_from`, with a typed refusal naming `what` when the
/// sim's `i64` does not fit, never clamped to the nearest `int32`.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a figure past `int32`.
pub fn dollars_wire(money: Money, what: &str) -> Result<i32, Error> {
    let raw = money.raw();
    i32::try_from(raw).map_err(|_| {
        Error::internal(said!(
            "{} is $ {}, which does not fit the wire's int32 dollars",
            pharmakos_proto::json::grammar::quoted(what),
            raw
        ))
    })
}

/// A knowledge position as the whole voxel it stands in.
#[must_use]
pub fn voxel_of_position(at: Position) -> Voxel {
    voxel_of(at.to_array())
}

/// The sim's mandate as the one `gp.v1.BeaconFilter` spells.
///
/// The verifier's [`pharmakos_verifier::KnownBeacon`] carries the wire enum,
/// so the translation happens here rather than in the handler that builds a
/// scope. A mandate this build does not map is `UNSPECIFIED` rather than a
/// guess: an unset enum is a verifier error and never a default
/// (`playbook.proto`), so handing it one it can complain about is right and
/// inventing `BUILD` would not be.
#[must_use]
pub const fn mandate_of(mandate: MandateKind) -> WireMandate {
    match mandate {
        MandateKind::None => WireMandate::Unspecified,
        MandateKind::Build => WireMandate::Build,
        MandateKind::Defend => WireMandate::Defend,
        MandateKind::Attack => WireMandate::Attack,
        MandateKind::Mine => WireMandate::Mine,
        MandateKind::Survey => WireMandate::Survey,
    }
}

/// A mandate, as a sentence names it.
///
/// English, from the one string table's side of this crate, and not the
/// `Debug` spelling: a `Debug` derive is for a developer reading a panic and
/// changes whenever somebody renames a variant.
#[must_use]
pub const fn mandate_name(mandate: MandateKind) -> &'static str {
    match mandate {
        MandateKind::None => "no",
        MandateKind::Build => "Build",
        MandateKind::Defend => "Defend",
        MandateKind::Attack => "Attack",
        MandateKind::Mine => "Mine",
        MandateKind::Survey => "Survey",
    }
}

/// The mandate a stored wire id names, by the sim's own table
/// ([`MandateKind::from_id`]): 0 is no mandate.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for an id the sim does not define, which
/// its beacon table never holds. Until S3's `gwr` it read as no mandate, a
/// silent default (E22).
pub fn mandate_from_id(id: u8) -> Result<MandateKind, Error> {
    MandateKind::from_id(id).ok_or_else(|| {
        Error::internal(said!(
            "a beacon's mandate column holds {}, which the sim does not define",
            id
        ))
    })
}

/// A unit kind as `gp.api.v1.ViewEntity.subtype` spells it.
///
/// `lower_snake_case`, like every other free-form name this project puts on
/// the wire, and written out here rather than taken from a `Debug` derive: a
/// `Debug` spelling changes whenever somebody renames a variant, and a client
/// draws a model from this string.
#[must_use]
pub const fn unit_subtype(kind: UnitKind) -> &'static str {
    match kind {
        UnitKind::Commander => "commander",
        UnitKind::BuildDrone => "build_drone",
        UnitKind::MiningDrone => "mining_drone",
        UnitKind::RepairDrone => "repair_drone",
        UnitKind::Raider => "raider",
        UnitKind::Scout => "scout",
    }
}

/// A structure kind as `gp.api.v1.ViewEntity.subtype` spells it.
#[must_use]
pub const fn structure_subtype(kind: StructureKind) -> &'static str {
    // The blueprint id, spelt once, in plan-core (S3's `gwr` review, item 4).
    pharmakos_plan_core::vocabulary::blueprint_id(kind)
}

/// A primitive look's shape (`gp.api.v1.ViewEntity.Look.Shape`; S3's `probw`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    /// A plain block.
    Block,
    /// A narrow upright.
    Tower,
    /// A low bowl.
    Dish,
    /// A flat box filling its size: a wall.
    Slab,
}

impl Shape {
    /// The value's name in `gateway.proto`, which the wire lower-cases
    /// (decisions-log item 80).
    #[must_use]
    pub const fn proto_name(self) -> &'static str {
        match self {
            Shape::Block => "BLOCK",
            Shape::Tower => "TOWER",
            Shape::Dish => "DISH",
            Shape::Slab => "SLAB",
        }
    }
}

/// The full name of the shape enum, for its lower-case wire spelling.
pub const SHAPE_ENUM: &str = "gp.api.v1.ViewEntity.Look.Shape";

/// How a structure kind is drawn: one row per kind of the sim's, in a `match`
/// the compiler holds exhaustive, so a new kind is a compile error here
/// rather than a structure drawn as nothing (S3's `probw`). The shape is
/// presentation (client-wire-rulings, `fixq` 2), chosen here once; the size is
/// never a number of this crate's, it is [`STRUCTURE_SIZE`] or a wall's box.
#[must_use]
pub const fn structure_shape(kind: StructureKind) -> Shape {
    match kind {
        // M5: a House is a building, as a Generator is.
        StructureKind::Generator | StructureKind::ProvingHouse => Shape::Block,
        StructureKind::Autocannon
        | StructureKind::SurveyPost
        | StructureKind::ResonanceSpire
        | StructureKind::Sentry
        | StructureKind::SensorSpire
        | StructureKind::RadioMast => Shape::Tower,
        StructureKind::Mortar => Shape::Dish,
        // A cable is buried voxels and never a structure row (S4's slice 3),
        // so no entity is drawn for it; its kind still takes a shape here,
        // a wall's, so the table stays one row a kind.
        StructureKind::Wall | StructureKind::Cable => Shape::Slab,
    }
}

/// A Sentry's reach, in whole voxels: its weapon's range from the rules table
/// (`structures.sentry.weapon.range_voxels`), the depth of the arc the sim's
/// `rote::in_quarter` bounds (`gp.api.v1.ViewEntity.arc_reach_voxels` and
/// `VocabularyEntry.arc_reach_voxels`; decisions-log item 256).
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the rules table lacks the row: the
/// rules the match was hosted with disagree with what loading them checked.
pub fn sentry_reach(rules: &pharmakos_sim::rules::RulesTable) -> Result<u32, Error> {
    rules
        .message()
        .structures
        .as_ref()
        .and_then(|structures| structures.sentry.as_ref())
        .and_then(|sentry| sentry.weapon.as_ref())
        .map(|weapon| weapon.range_voxels)
        .ok_or_else(|| {
            Error::internal(pharmakos_proto::said!(
                "the rules table has no `structures.sentry.weapon.range_voxels`"
            ))
        })
}

/// A gun with no arc's reach, and for one whose shell bursts its blast, in
/// whole voxels, from the rules table: `structures.<kind>.weapon.range_voxels`
/// for the autocannon and the mortar, with its
/// `weapon.projectile.splash_radius_voxels` where the row gives the weapon a
/// shell, since the sim bursts a shell of any weapon whose row has one
/// (`VocabularyEntry.reach_voxels` and `blast_voxels`; decisions-log items
/// 299 and 305). `None` for a kind that is no such gun: the Sentry, told
/// [`sentry_reach`], and every kind that fires nothing.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the rules table lacks a row: the
/// rules the match was hosted with disagree with what loading them checked.
pub fn gun_reach(
    rules: &pharmakos_sim::rules::RulesTable,
    kind: StructureKind,
) -> Result<Option<(u32, Option<u32>)>, Error> {
    let structures = rules.message().structures.as_ref();
    let missing = |row: &'static str| {
        Error::internal(pharmakos_proto::said!("the rules table has no `{}`", row))
    };
    let weapon = match kind {
        StructureKind::Autocannon => structures
            .and_then(|structures| structures.autocannon.as_ref())
            .and_then(|autocannon| autocannon.weapon.as_ref())
            .ok_or_else(|| missing("structures.autocannon.weapon"))?,
        StructureKind::Mortar => structures
            .and_then(|structures| structures.mortar.as_ref())
            .and_then(|mortar| mortar.weapon.as_ref())
            .ok_or_else(|| missing("structures.mortar.weapon"))?,
        StructureKind::Sentry
        | StructureKind::Generator
        | StructureKind::SurveyPost
        | StructureKind::ResonanceSpire
        | StructureKind::Wall
        | StructureKind::Cable
        | StructureKind::ProvingHouse
        | StructureKind::SensorSpire
        | StructureKind::RadioMast => return Ok(None),
    };
    Ok(Some(weapon_reach(weapon)))
}

/// How far a Sensor Spire's pulse reaches, in whole voxels, from the rules table
/// (`structures.sensor_spire_pulse_radius_voxels`;
/// `gp.api.v1.ViewEntity.pulse_reach_voxels`), and `None` for every other kind.
#[must_use]
pub fn pulse_reach(rules: &pharmakos_sim::rules::RulesTable, kind: StructureKind) -> Option<u32> {
    let rows = rules.message().structures.as_ref();
    rows.filter(|_| kind == StructureKind::SensorSpire)
        .map(|structures| structures.sensor_spire_pulse_radius_voxels)
}

/// The core's gun's reach, and its blast where its row gives the weapon a
/// shell, in whole voxels, from the rules table's `beacon.core_weapon`: what
/// `gp.api.v1.ViewEntity.reach_voxels` and `blast_voxels` tell on a seat's
/// core, a gun with no arc as the autocannon is (decisions-log items 299 and
/// 307).
///
/// # Errors
///
/// [`crate::error::Code::Internal`] when the rules table lacks the row: the
/// rules the match was hosted with disagree with what loading them checked.
pub fn core_reach(rules: &pharmakos_sim::rules::RulesTable) -> Result<(u32, Option<u32>), Error> {
    rules
        .message()
        .beacon
        .as_ref()
        .and_then(|beacon| beacon.core_weapon.as_ref())
        .map(weapon_reach)
        .ok_or_else(|| {
            Error::internal(pharmakos_proto::said!(
                "the rules table has no `beacon.core_weapon`"
            ))
        })
}

/// A weapon row's reach and, where the row gives it a shell, the shell's
/// splash: the sim bursts a shell of any weapon whose row has one.
fn weapon_reach(weapon: &pharmakos_proto::gp::v1::rules_table::Weapon) -> (u32, Option<u32>) {
    let blast = weapon
        .projectile
        .as_ref()
        .map(|shell| shell.splash_radius_voxels);
    (weapon.range_voxels, blast)
}

/// The way a Sentry faces as the wire's heading
/// (`gp.api.v1.ViewEntity.heading`): the sim's quarter turns clockwise from
/// north, seen from above (0 north, +y; 1 east, +x; 2 south; 3 west), in the
/// sim's angle units, 65 536 to the full turn with 0 east and 16 384 north.
/// A table and no arithmetic, so each facing is the number the schema names.
///
/// # Errors
///
/// [`crate::error::Code::Internal`] for a count past three, which the sim
/// never stores (`QuarterTurns`).
pub fn facing_heading(quarter_turns: u8) -> Result<u32, Error> {
    match quarter_turns {
        0 => Ok(16_384),
        1 => Ok(0),
        2 => Ok(49_152),
        3 => Ok(32_768),
        other => Err(Error::internal(said!(
            "a Sentry row holds {} quarter turns, which is no facing",
            other
        ))),
    }
}

/// A structure's size in whole voxels, `[x, y, z]`, as the sim gives it: a
/// structure stands on **one column** (spec section 5; `pharmakos_sim::footing`,
/// "A structure and a beacon each stand on one column"; and
/// `pharmakos_sim::targeting::Ground::structure_on`, one structure per voxel)
/// at its standing point, the voxel above the column's top solid voxel
/// (`pharmakos_sim::power`'s `vent_under`). The sim gives no structure a
/// height, so it is that one voxel. A wall, which is voxels, is its box
/// instead (`crate::surface::watch`).
///
/// PLACEHOLDER: one voxel as every structure kind's look size — owner, at S3's demo (a size per kind is a rules-table row, `proto/gp/v1`, and moves the rules hash).
pub const STRUCTURE_SIZE: [u32; 3] = [1, 1, 1];

/// A seat as `gp.api.v1.ViewEntity.owner` spells it: `seat.0`.
///
/// The same spelling [`crate::token::Subject::render`] writes into the audit
/// log, because no answer of this gateway has ever carried a bare seat
/// *number* and one would be a second way to name the same thing. Seats are
/// zero-based in every golden this project has.
#[must_use]
pub fn owner_text(seat: SeatId) -> String {
    format!("seat.{}", seat.raw())
}

/// A 64-bit match seed as the quoted hexadecimal `gp.api.v1` carries.
///
/// `0x` and sixteen lower-case digits, which is the spelling
/// `scenarios/**.scenario.jsonc` uses for the same number, so the two compare
/// by eye.
#[must_use]
pub fn seed_text(seed: u64) -> String {
    format!("0x{seed:016x}")
}

/// A `gp.api.v1.ValueShape` as the JSON-RPC wire carries it: the one
/// description of an editable value a rendered chip, a vocabulary parameter
/// and a beacon's setting share (S3's plan, E8). A reference's kind is lower
/// case, as every enum this surface answers with is (decisions-log item 80):
/// `"location"`. An integer's unset bound is left out rather than written as a
/// number a reader would take for one; its unit is always written, empty for
/// a bare count.
#[must_use]
pub fn value_shape(shape: &pharmakos_plan_core::shape::Shape) -> pharmakos_proto::json::Json {
    use pharmakos_plan_core::shape::Shape;
    use pharmakos_proto::json::Json;
    let (arm, body) = match shape {
        Shape::Integer { min, max, unit, .. } => {
            let mut entries = Vec::new();
            if let Some(min) = min {
                entries.push((String::from("min"), Json::Number(min.to_string())));
            }
            if let Some(max) = max {
                entries.push((String::from("max"), Json::Number(max.to_string())));
            }
            entries.push((String::from("unit"), Json::String((*unit).to_owned())));
            // Always written, as `unit` is: the unit the client shows the value
            // in and `set_value_text` reads typed text in (S3's `fixq`).
            entries.push((
                String::from("display_unit"),
                Json::String(pharmakos_plan_core::shape::display_unit(unit).to_owned()),
            ));
            // What a 0 does here, written only where the shape has words for
            // it; and each bound as it is shown and typed, in `display_unit`,
            // written exactly when the bound is, by the writer of a chip's
            // `value_text` (S3's `zerotitle`).
            if let Some(zero) = shape.zero_title() {
                entries.push((String::from("zero_title"), Json::String(zero.to_owned())));
            }
            let (min_text, max_text) = shape.bound_texts();
            if let Some(min_text) = min_text {
                entries.push((String::from("min_text"), Json::String(min_text)));
            }
            if let Some(max_text) = max_text {
                entries.push((String::from("max_text"), Json::String(max_text)));
            }
            ("integer", Json::Object(entries))
        }
        Shape::Choice { options } => {
            let mut entries = vec![
                (
                    String::from("values"),
                    Json::Array(
                        options
                            .iter()
                            .map(|option| Json::String(option.json.clone()))
                            .collect(),
                    ),
                ),
                (
                    String::from("titles"),
                    Json::Array(
                        options
                            .iter()
                            .map(|option| Json::String(option.title.to_owned()))
                            .collect(),
                    ),
                ),
            ];
            // M5's `study2`: each value the seat cannot pick yet, with its
            // lock and why, in `values`' order; left out, as proto3 leaves
            // an empty list, when every value is open.
            let locked: Vec<Json> = options
                .iter()
                .filter_map(|option| {
                    option.locked.as_ref().map(|locked| {
                        Json::Object(vec![
                            (String::from("value"), Json::String(option.json.clone())),
                            (String::from("lock"), lock_json(locked.lock)),
                            (String::from("reason"), Json::String(locked.reason.clone())),
                        ])
                    })
                })
                .collect();
            if !locked.is_empty() {
                entries.push((String::from("locked"), Json::Array(locked)));
            }
            ("choice", Json::Object(entries))
        }
        Shape::Reference { kind, arms } => (
            "reference",
            Json::Object(vec![
                (
                    String::from("kind"),
                    Json::String(pharmakos_proto::scope::wire_name(
                        "gp.api.v1.ReferenceShape.Kind",
                        kind.proto_name(),
                    )),
                ),
                (
                    String::from("arms"),
                    Json::Array(
                        arms.iter()
                            .map(|arm| Json::String((*arm).to_owned()))
                            .collect(),
                    ),
                ),
            ]),
        ),
        // Free text carries nothing more: the client sends what was typed
        // (decisions-log item 255).
        Shape::Text => ("text", Json::Object(Vec::new())),
    };
    Json::Object(vec![(String::from(arm), body)])
}

/// A `gp.api.v1.Lock` as the wire spells it, lower case (decisions-log item
/// 80): `stage`, `not_here`, `licence`, `alg` (M5's `study2`).
pub(crate) fn lock_json(lock: pharmakos_plan_core::shape::Lock) -> pharmakos_proto::json::Json {
    pharmakos_proto::json::Json::String(pharmakos_proto::scope::wire_name(
        "gp.api.v1.Lock",
        lock.proto_name(),
    ))
}

/// A lock's two fields on a vocabulary entry, a family or a rote: `locked`,
/// the reason, then `lock`, its kind (M5's `study2`).
pub(crate) fn lock_fields(
    locked: &pharmakos_plan_core::shape::Locked,
) -> [(String, pharmakos_proto::json::Json); 2] {
    [
        (
            String::from("locked"),
            pharmakos_proto::json::Json::String(locked.reason.clone()),
        ),
        (String::from("lock"), lock_json(locked.lock)),
    ]
}

#[cfg(test)]
mod tests {
    use super::{
        dollars_wire, facing_heading, hp_wire, mandate_from_id, mandate_name, mandate_of,
        seed_text, voxel_of, voxel_of_position,
    };
    use crate::error::Code;
    use pharmakos_sim::math::quantity::{Hp, Money};

    /// Decisions-log item 256: the arc the wire's `arc_reach_voxels` contract
    /// names is the sim's own quarter, a quarter turn wide between the two
    /// diagonals either side of the facing, as `godot/scripts/vista.gd` draws
    /// it (`ARC_HALF_TURN`, an eighth of a turn each side, which the client's
    /// `godot_project.rs` holds). A point on a diagonal is in, one a voxel past
    /// it is out, and the Sentry's own column is in none.
    #[test]
    fn the_arc_is_the_quarter_between_the_two_diagonals() {
        use pharmakos_sim::math::fixed::Fx;
        use pharmakos_sim::rote::in_quarter;
        use pharmakos_sim::tables::QuarterTurns;
        let at = |x: i16, y: i16| [Fx::from_voxels(x), Fx::from_voxels(y), Fx::from_voxels(0)];
        let north = QuarterTurns::new(0).expect("north");
        let from = at(0, 0);
        for (to, inside) in [
            (at(0, 10), true),
            (at(10, 10), true),
            (at(-10, 10), true),
            (at(11, 10), false),
            (at(-11, 10), false),
            (at(0, -1), false),
            (at(0, 0), false),
        ] {
            assert_eq!(in_quarter(north, from, to), inside, "{to:?}");
        }
    }

    /// S4's slice 1: each of a Sentry's four facings is the heading the
    /// schema names for it, a quarter turn apart and clockwise from north, in
    /// the sim's own angle units; a fifth is refused, never wrapped.
    #[test]
    fn a_sentrys_facing_is_the_heading_the_schema_names() {
        use pharmakos_sim::math::fixed::{Angle, Fx};
        // The sim's own heading for a step due north, east, south and west.
        let toward = |dx: i16, dy: i16| {
            u32::from(Angle::from_delta(Fx::from_voxels(dx), Fx::from_voxels(dy)).raw())
        };
        for (quarter_turns, (dx, dy)) in [(0, (0, 1)), (1, (1, 0)), (2, (0, -1)), (3, (-1, 0))] {
            assert_eq!(
                facing_heading(quarter_turns).expect("a facing"),
                toward(dx, dy),
                "{quarter_turns} quarter turns"
            );
        }
        assert_eq!(facing_heading(0).expect("north"), 16_384);
        assert_eq!(facing_heading(1).expect("east"), 0);
        assert_eq!(facing_heading(2).expect("south"), 49_152);
        assert_eq!(facing_heading(3).expect("west"), 32_768);
        assert_eq!(
            facing_heading(4).expect_err("no fifth facing").code(),
            Code::Internal
        );
    }

    /// Hit points and `$` reach the wire by `try_from` (S2's `wgw`, the carry
    /// of decisions-log item 145 (5)): a figure that fits is itself, and one
    /// that does not is a typed refusal naming it, never clamped.
    #[test]
    fn a_figure_the_wire_cannot_carry_is_refused_not_clamped() {
        assert_eq!(hp_wire(Hp::new(250)).expect("fits"), 250);
        assert_eq!(hp_wire(Hp::ZERO).expect("fits"), 0);
        let below = hp_wire(Hp::new(-1)).expect_err("refused");
        assert_eq!(below.code(), Code::Internal);
        assert!(
            below.message().contains("-1 hit points"),
            "{}",
            below.message()
        );

        assert_eq!(
            dollars_wire(Money::new(-40), "a treasury").expect("fits"),
            -40
        );
        assert_eq!(
            dollars_wire(Money::new(i64::from(i32::MAX)), "a treasury").expect("fits"),
            i32::MAX
        );
        let past = dollars_wire(Money::new(i64::from(i32::MAX) + 1), "value destroyed")
            .expect_err("refused");
        assert_eq!(past.code(), Code::Internal);
        assert!(
            past.message()
                .starts_with("value destroyed is $ 2147483648"),
            "{}",
            past.message()
        );
    }
    use pharmakos_proto::gp::v1::beacon_filter::MandateKind as WireMandate;
    use pharmakos_sim::knowledge::Position;
    use pharmakos_sim::math::fixed::Fx;
    use pharmakos_sim::seams::MandateKind;
    use pharmakos_sim::tables::{
        BeaconName, foreign_beacon_name, own_beacon_name, parse_beacon_name,
    };

    #[test]
    fn a_position_floors_onto_its_voxel_on_every_axis() {
        // Half a voxel, written as a shift rather than a division: `integer_division`
        // is denied because rounding must be a decision, and a shift has none to make.
        let half = Fx::from_raw(Fx::ONE.raw() >> 1_i32);
        let at = [
            Fx::from_voxels(3).saturating_add(half),
            Fx::from_voxels(-1).saturating_add(half),
            Fx::from_voxels(-1),
        ];
        let voxel = voxel_of(at);
        assert_eq!((voxel.x, voxel.y, voxel.z), (3, -1, -1));
        assert_eq!(voxel_of_position(Position::from_array(at)), voxel);
    }

    #[test]
    fn a_beacon_name_is_the_specs_own_spelling_and_round_trips() {
        assert_eq!(own_beacon_name(4), "b_04");
        assert_eq!(own_beacon_name(123), "b_123");
        assert_eq!(foreign_beacon_name(1), "e_01");
        assert_eq!(parse_beacon_name("b_04"), Some(BeaconName::Own(4)));
        assert_eq!(parse_beacon_name("b_4"), Some(BeaconName::Own(4)));
        assert_eq!(parse_beacon_name("e_07"), Some(BeaconName::Foreign(7)));
        for malformed in [
            "", "b_", "e_", "04", "b_+4", "b_ 4", "b_4x", "B_04", "b_-1", "E_01", "x_01",
        ] {
            assert_eq!(
                parse_beacon_name(malformed),
                None,
                "`{malformed}` is not a name"
            );
        }
    }

    #[test]
    fn a_mandate_maps_both_ways_and_an_unknown_one_is_refused() {
        assert_eq!(mandate_of(MandateKind::Build), WireMandate::Build);
        assert_eq!(mandate_of(MandateKind::None), WireMandate::Unspecified);
        assert_eq!(mandate_from_id(4).ok(), Some(MandateKind::Mine));
        assert_eq!(mandate_from_id(0).ok(), Some(MandateKind::None));
        assert_eq!(
            mandate_from_id(200).map_err(|error| error.code()),
            Err(crate::error::Code::Internal)
        );
        assert_eq!(mandate_name(MandateKind::Build), "Build");
        assert_eq!(mandate_name(MandateKind::None), "no");
        for kind in [
            MandateKind::Build,
            MandateKind::Defend,
            MandateKind::Attack,
            MandateKind::Mine,
            MandateKind::Survey,
        ] {
            assert_eq!(mandate_from_id(kind.id()).ok(), Some(kind));
        }
    }

    #[test]
    fn a_seed_reads_as_the_scenario_files_spell_it() {
        assert_eq!(seed_text(0x0000_0000_ca5c_aded), "0x00000000ca5caded");
    }
}
