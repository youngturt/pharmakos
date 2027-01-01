// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The `$` and `kW` projection the Quartermaster's rules imply — spec section
//! 11's third allowed estimate.
//!
//! > `$` and kW projection (Quartermaster arithmetic)
//!
//! and, from the same section's diagnostic families:
//!
//! > Because `$` leaves the treasury the moment an order commits, this family
//! > also warns where a playbook's committed spending — deploys, queued
//! > structures, ordered units — outruns the projected treasury
//!
//! So the projection walks the **route** and adds up what the playbook itself
//! orders, step by step, at the rules table's prices and the sim's own draw
//! rules. It moved here from `plan-core` with the interface arithmetic, so the
//! estimate stage can read it (S1's plan, task `proj`); `plan-core` re-exports
//! it.
//!
//! # What it counts (S1-47)
//!
//! | Order | `$` | `kW` |
//! |---|---|---|
//! | A `place_beacon` | `structures.beacon.cost_dollars`, charged when the deploy starts (X-12) | none: a beacon is net zero through its own key-core (`pharmakos_sim::power`) |
//! | A Build target, in a deploy's `initial`, a `set_mandate` or `set_mandate_settings` row, or an `add_build_target` row | its blueprint's `cost_dollars` | the blueprint's draw, by the sim's own rule (a Generator and an autocannon draw nothing) |
//! | A queued capability structure | its blueprint's `cost_dollars` | its draw, as above |
//! | A Survey mandate's `scout_count` | that many `units.scout.cost_dollars` | that many `power.kw_per_unit` |
//! | A `wall` target (S2) | its box's voxels, at most, at `structures.wall_cost_per_voxel` | none |
//! | A `cable` target (S4's slice 3) | once a route for each pair of Stakes it joins, nothing for a cable the frozen snapshot holds as whole, otherwise every column of the run, at most `4r + 1` for each holder that names it, at `structures.cable_cost_per_voxel` (below, "A cable's run"); a target whose ends the snapshot does not place as the seat's own, the most columns a run is laid on inside one holding ([`Prices::cable_run_most`]) | none |
//! | A Defend mandate's `picket_scouts` (S2) | as Survey's scouts | as Survey's scouts |
//! | The kin tag on an ordered scout (M5's `study1k`), where the seat holds it | that many `units.kin_tag_cost_dollars`: a certain spend where the deploy's `initial` or the visit's last `set_kin_tag` row sets it on, none where it sets it off, and a possible one where the visit says nothing of a beacon whose setting the snapshot does not carry | none: the part draws nothing |
//! | An Attack mandate with `breach_allowed` (S2) | one `structures.demolition_charge_cost_dollars` a launch, as a possible order only | none |
//!
//! Scouts are the one unit a playbook **orders**: spec section 6's Survey row
//! makes the count a setting, and the sim's Survey mandate fields scouts until
//! the beacon has that many. The sim stores the count in a `u8` and refuses a
//! larger one at the seal (`PlanError::ScoutsOutOfRange`), which the semantics
//! stage says first as `E0508`; the projection still counts the number the
//! author wrote, in full, because that is what the playbook orders, and a
//! count past the sim's column is past every supply the rules table can give a
//! seat anyway.
//!
//! # How sure it is: what an order adds, and what it may add
//!
//! The view carries no unit roster and no beacon's settings, so the projection
//! cannot always tell how much of an order is **new**. It sorts every order
//! into one of two piles ([`Orders`]):
//!
//! * **Adds**: draw and spend the route certainly orders. A deploy and
//!   everything in its `initial` (the beacon is new, so nothing fields yet); an
//!   `add_build_target` and a `queue_structure` row; and a `set_mandate` row
//!   that switches a beacon the view names by id to a writ the view says it is
//!   not on.
//! * **May add, at most**: an edit of a beacon that may already field what it
//!   orders. A `set_mandate_settings` row, which edits within the current writ
//!   (the sim fills a Survey count rather than adding to it, and keeps a Build
//!   target's structure when an edit re-lists its anchor), and a `set_mandate`
//!   row on a beacon the view does not name, or names on the same writ. These
//!   are counted in full, as an upper bound.
//!
//! The estimate stage tests the first pile alone against `E0601`, spec section
//! 11's one FULL error, so the error is never raised on draw the route may not
//! add; and the two piles together against the warnings (`W0604` for power,
//! `W0602` for money), so an upper bound errs towards a warning and never
//! towards silence. [`project`], which `plan-core` re-exports, sums both piles:
//! it is the upper bound.
//!
//! # A cable's run (decisions-log items 270 and 287 (6))
//!
//! A cable is laid one voxel a column, in the columns between its two Stakes
//! that hold none of the seat's cable, and each holder lays only inside its
//! holding, at most `4r + 1` columns of a run. So a cable target whose two ends
//! the frozen snapshot places as the seat's own Stakes is priced **once a
//! route** for its pair of ends, at the first step that names it: nothing for
//! a cable the snapshot holds as whole (`KnownCable::whole`, the link state
//! the seat is told wherever the cable lies), and otherwise every column of
//! the run, whether the sim has named the cable or not, capped at `4r + 1`
//! for each distinct holder in the route whose Build list names the pair. A
//! cable not whole is priced at its whole run and not at the columns it lacks
//! now: those can fall by digging or shelling the seat never saw, and the
//! price is told to the seat, so it reads only what the seat is told (the fog
//! rule of decisions-log item 288). The figure is never above item 270's, one bound a
//! target. A target whose ends the snapshot does not place (only a harness's
//! seal or the door's defence reaches one) keeps item 270's bound, per target.
//!
//! **What "upper bound" means here**, written once: the figure bounds what the
//! route's orders pay against the world as frozen at the Lull. What the
//! Push's destruction adds is never counted (below): a cut length laid again,
//! and a crater opened under a wall's box before the wall is laid, which the
//! wall then fills below its box's floor.
//!
//! A Build target is not money that leaves at the seal — the mandate builds
//! "the highest-order affordable target" over the segment, and an unaffordable
//! one waits — but it is spending the playbook commits the seat to, which is
//! what the warning is about (the register's S1-47).
//!
//! # What it deliberately does not count
//!
//! * **Drones the fabricator makes for work in hand.** A Build or Mine beacon
//!   fields drones because its mandate has outstanding work (spec section 5,
//!   Fabricator; decisions-log item 22), not because the playbook ordered
//!   them. Counting a guess at that would be modelling the mandate, which is
//!   the "no dry runs" line (AGENTS.md section 3 rule 2).
//! * **Income and supply to come.** Mining, salvage and a Generator's output
//!   all depend on what happens; BMI settles at the recap. A projection that
//!   credited them would be a claim about the future rather than arithmetic
//!   over the file, so a Generator the route builds adds no supply here, and a
//!   recycle refunds nothing (its refund follows the beacon's HP at the
//!   time).
//! * **Voxels laid again after they are destroyed.** A wall's box and a
//!   cable's run are priced once; a length cut or broken in the Push is laid
//!   again (until the work has been whole once, and after that only under
//!   `rebuild_destroyed`) and paid again, which depends on what happens. So
//!   is a wall over a crater opened under its box in the Push: the wall fills
//!   from the ground as it then lies, below the box's floor.
//! * **Handler bodies and the fallback.** A handler fires at most
//!   `max_fires` times and may not fire at all; counting it would be the same
//!   claim about the future.
//!
//! Every price is a row in `gp.v1.RulesTable`, never a constant.

use std::collections::{BTreeMap, BTreeSet};

use pharmakos_proto::gp::v1::beacon_filter::MandateKind;
use pharmakos_proto::gp::v1::{
    BuildTarget, InterfaceStep, Licence, MandateSettings, Playbook, Step, beacon_ref,
    interface_row, kin_tag_row, mandate_settings, step,
};
use pharmakos_sim::knowledge::SeatEconomy;
use pharmakos_sim::math::quantity::{Kw, Money};
use pharmakos_sim::power::PowerRules;
use pharmakos_sim::rules::RulesTable;
use pharmakos_sim::tables::StructureKind;

use crate::limits::RulesGap;
use crate::scope::{Ownership, Scope};

/// The blueprints the rules table prices, by the id a playbook writes.
///
/// `QueueStructureRow.blueprint_id` and `BuildTarget.blueprint_id` are strings
/// until spec section 8's capability contract is written, and
/// `proto/gp/v1/playbook.proto` says so at both fields. The ids are the
/// `gp.v1.RulesTable.Structures` field names, which is the one spelling the
/// project already uses. When the catalogue becomes an enum this table becomes
/// a match on it and the strings go away.
///
/// PLACEHOLDER: the blueprint catalogue as a typed list rather than strings — owner, S4, with licences.
const BLUEPRINTS: [(&str, StructureKind); 9] = [
    ("generator", StructureKind::Generator),
    ("autocannon", StructureKind::Autocannon),
    ("mortar", StructureKind::Mortar),
    ("survey_post", StructureKind::SurveyPost),
    ("resonance_spire", StructureKind::ResonanceSpire),
    ("sentry", StructureKind::Sentry),
    ("proving_house", StructureKind::ProvingHouse),
    ("sensor_spire", StructureKind::SensorSpire),
    ("radio_mast", StructureKind::RadioMast),
];

/// The one blueprint priced per voxel rather than per structure: a `wall`
/// target fills its `wall_box` (S2's plan, decisions 10 and 40).
const WALL: &str = "wall";

/// The other blueprint priced per voxel: a `cable` target lays one voxel of
/// cable in each column of its run that lies in its laying Stake's holding
/// (S4's slice 3; decisions-log item 270).
const CABLE: &str = "cable";

/// What one order costs: `$` out of the treasury and `kW` onto the grid.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cost {
    /// `$`, charged when the order commits.
    pub spend: Money,
    /// `kW` the order adds to the grid's draw.
    pub draw: Kw,
}

impl Cost {
    /// Nothing.
    pub const ZERO: Cost = Cost {
        spend: Money::ZERO,
        draw: Kw::ZERO,
    };

    /// Two costs added.
    ///
    /// # Errors
    ///
    /// [`ProjectionError::Overflow`] when either sum leaves its type.
    pub fn plus(self, other: Cost) -> Result<Cost, ProjectionError> {
        Ok(Cost {
            spend: self
                .spend
                .checked_add(other.spend)
                .ok_or(ProjectionError::Overflow)?,
            draw: self
                .draw
                .checked_add(other.draw)
                .ok_or(ProjectionError::Overflow)?,
        })
    }
}

/// A `$` and `kW` total over a route, wide enough that no playbook can leave
/// it.
///
/// Every term is a price the rules table holds as an unsigned 32-bit row,
/// widened, times a count a playbook holds as an unsigned 32-bit field: below
/// 2^64 apiece. An `i128` sum of such terms cannot leave its type before the
/// route has 2^63 of them, which no playbook the decoder accepts comes near, so
/// a figure here is the exact sum of what the playbook wrote, whatever it
/// wrote. That is the difference from [`Cost`], whose `i64` and `i32` a single
/// malformed `scout_count` can leave, and why the estimate stage tests the route
/// in this type: an order too large for [`Cost`] is past every supply, and has
/// to say so rather than fall silent.
///
/// **A wall's term is the exception** (S2's `vfy2`): it is a price times its
/// box's voxels, and three `i32` extents multiply to about 2^99, so the term
/// alone can leave `i128`. It is therefore built checked and refused as
/// [`ProjectionError::Overflow`] when it does, never saturated; a playbook
/// with such a wall gets no figure for that step, and the estimate stage
/// stops there as it does at an unpriced blueprint, while the seal's price
/// check (`E0603`) refuses it.
///
/// The additions are checked, and a sum that leaves `i128` is refused as
/// [`ProjectionError::Overflow`] like a wall's term (S3's `vfyq2`, fix pass 4,
/// item 1: they saturated).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Tally {
    /// `$`.
    pub spend: i128,
    /// `kW`.
    pub draw: i128,
}

impl Tally {
    /// Nothing.
    pub const ZERO: Tally = Tally { spend: 0, draw: 0 };

    /// One order at `price`.
    #[must_use]
    pub fn of(price: Cost) -> Tally {
        Tally {
            spend: i128::from(price.spend.raw()),
            draw: i128::from(price.draw.raw()),
        }
    }

    /// `count` orders at `price`, exactly.
    #[must_use]
    pub fn times(price: Cost, count: u32) -> Tally {
        let count = i128::from(count);
        Tally {
            // |i64| x u32 and |i32| x u32 are both below 2^96: the products
            // are exact in `i128` by their types, so they never wrap (S3's
            // `vfyq2`, fix pass 4, item 1: they saturated, which they never
            // reached).
            spend: i128::from(price.spend.raw()).wrapping_mul(count),
            draw: i128::from(price.draw.raw()).wrapping_mul(count),
        }
    }

    /// Two tallies added, checked (S3's `vfyq2`, fix pass 4, item 1): a
    /// wall's term alone can come near `i128` (the type's doc), so a sum of
    /// them can leave it, and is refused as [`ProjectionError::Overflow`]
    /// like the term itself, never saturated.
    ///
    /// # Errors
    ///
    /// [`ProjectionError::Overflow`] when the sum leaves `i128`.
    pub fn plus(self, other: Tally) -> Result<Tally, ProjectionError> {
        Ok(Tally {
            spend: self
                .spend
                .checked_add(other.spend)
                .ok_or(ProjectionError::Overflow)?,
            draw: self
                .draw
                .checked_add(other.draw)
                .ok_or(ProjectionError::Overflow)?,
        })
    }

    /// The tally as a [`Cost`].
    ///
    /// # Errors
    ///
    /// [`ProjectionError::Overflow`] when either figure leaves the sim's `$`
    /// or `kW` type.
    pub fn narrow(self) -> Result<Cost, ProjectionError> {
        Ok(Cost {
            spend: Money::new(i64::try_from(self.spend).map_err(|_| ProjectionError::Overflow)?),
            draw: Kw::new(i32::try_from(self.draw).map_err(|_| ProjectionError::Overflow)?),
        })
    }
}

/// What one route step orders, sorted by how sure the projection is that the
/// order is new (see the module doc, "How sure it is").
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Orders {
    /// What the step certainly adds.
    pub adds: Tally,
    /// What the step may add, counted in full: an upper bound.
    pub at_most: Tally,
}

impl Orders {
    /// Both piles, as one upper bound.
    ///
    /// # Errors
    ///
    /// [`ProjectionError::Overflow`] when the sum leaves `i128`.
    pub fn upper(self) -> Result<Tally, ProjectionError> {
        self.adds.plus(self.at_most)
    }
}

/// Why a playbook could not be priced.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ProjectionError {
    /// A Build target or a queued structure names a blueprint the rules table
    /// does not price. The sim refuses it at the seal's compile (only the
    /// Generator is buildable before S4), and `E0506` is the verifier code
    /// that will name it once the capability catalogue exists (S4).
    UnknownBlueprint(String),
    /// A figure left the sim's `$` or `kW` type. One `scout_count` near the
    /// top of its `u32` is enough, and costs one size unit, so a playbook
    /// inside the size budget can reach it: [`project`] refuses it rather
    /// than wrap. The estimate stage never meets it, because
    /// it sums in [`Tally`].
    Overflow,
    /// A `wall` target with no box, a half-written one (a corner missing) or
    /// an inside-out one has no voxels to price. `E0101` names the first two
    /// and `E0406` the third, and the projection stops there as
    /// it does at a blueprint it does not price.
    UnpricedWall,
}

impl core::fmt::Display for ProjectionError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            // The id is the playbook's (S3's `vfyq2`, fix pass 5, item L9).
            ProjectionError::UnknownBlueprint(id) => {
                write!(
                    formatter,
                    "`{}` is not a blueprint the rules table prices",
                    pharmakos_proto::json::grammar::quoted(id)
                )
            }
            ProjectionError::Overflow => {
                write!(
                    formatter,
                    "the projection does not fit in a `$` or `kW` figure"
                )
            }
            ProjectionError::UnpricedWall => write!(
                formatter,
                "a `wall` target with no whole box (none, a corner missing, or inside out) has no voxels to price"
            ),
        }
    }
}

impl std::error::Error for ProjectionError {}

/// The price list, read out of the rules table once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Prices {
    beacon: Cost,
    scout: Cost,
    structures: [Cost; BLUEPRINTS.len()],
    wall_voxel: Money,
    cable_voxel: Money,
    cable_run_most: i64,
    charge: Money,
    kin_tag: Money,
}

impl Prices {
    /// Reads the prices.
    ///
    /// # Errors
    ///
    /// [`RulesGap::MissingBlock`] when the table carries no `structures`,
    /// `units` or `power` block, or no row for the beacon, the scout or a
    /// blueprint: a price the table does not carry is never zero.
    pub fn from_rules(rules: &RulesTable) -> Result<Prices, RulesGap> {
        let message = rules.message();
        let structures = message
            .structures
            .as_ref()
            .ok_or(RulesGap::MissingBlock("structures"))?;
        let units = message
            .units
            .as_ref()
            .ok_or(RulesGap::MissingBlock("units"))?;
        // The block must be there (a draw the table does not carry is never
        // zero), but every `kW` row in it is read through the sim.
        message
            .power
            .as_ref()
            .ok_or(RulesGap::MissingBlock("power"))?;
        // The sim's own reading of every `kW` row, so "what draws" has one
        // home: a Generator and an autocannon draw nothing, whatever their
        // rows would say, and a row past the sim's signed `kW` reads as the sim
        // reads it.
        let draws = PowerRules::of(rules);
        let per_unit = Kw::new(draws.per_unit);
        let beacon = structures
            .beacon
            .as_ref()
            .ok_or(RulesGap::MissingBlock("structures.beacon"))?;
        let scout = units
            .scout
            .as_ref()
            .ok_or(RulesGap::MissingBlock("units.scout"))?;
        let row = |kind: StructureKind| -> Result<Cost, RulesGap> {
            let (found, field) = match kind {
                StructureKind::Generator => (structures.generator.as_ref(), "structures.generator"),
                StructureKind::Autocannon => {
                    (structures.autocannon.as_ref(), "structures.autocannon")
                }
                StructureKind::Mortar => (structures.mortar.as_ref(), "structures.mortar"),
                StructureKind::SurveyPost => {
                    (structures.survey_post.as_ref(), "structures.survey_post")
                }
                StructureKind::ResonanceSpire => (
                    structures.resonance_spire.as_ref(),
                    "structures.resonance_spire",
                ),
                // A wall is priced per voxel and is no blueprint a playbook
                // names; `BLUEPRINTS` never asks for it.
                StructureKind::Wall => (None, "structures.wall_cost_per_voxel"),
                // A cable is priced per voxel of its run, as a wall is.
                StructureKind::Cable => (None, "structures.cable_cost_per_voxel"),
                StructureKind::Sentry => (structures.sentry.as_ref(), "structures.sentry"),
                StructureKind::ProvingHouse => (
                    structures.proving_house.as_ref(),
                    "structures.proving_house",
                ),
                StructureKind::SensorSpire => {
                    (structures.sensor_spire.as_ref(), "structures.sensor_spire")
                }
                StructureKind::RadioMast => {
                    (structures.radio_mast.as_ref(), "structures.radio_mast")
                }
            };
            let found = found.ok_or(RulesGap::MissingBlock(field))?;
            Ok(Cost {
                spend: Money::new(i64::from(found.cost_dollars)),
                draw: Kw::new(draws.structure_draw(kind)),
            })
        };
        Ok(Prices {
            beacon: Cost {
                spend: Money::new(i64::from(beacon.cost_dollars)),
                draw: Kw::ZERO,
            },
            scout: Cost {
                spend: Money::new(i64::from(scout.cost_dollars)),
                draw: per_unit,
            },
            // One price per `BLUEPRINTS` row, in its order, so the two
            // can never differ in length (a House once went unpriced so).
            structures: {
                let mut priced = [Cost {
                    spend: Money::ZERO,
                    draw: Kw::ZERO,
                }; BLUEPRINTS.len()];
                for (slot, (_, kind)) in priced.iter_mut().zip(BLUEPRINTS.iter()) {
                    *slot = row(*kind)?;
                }
                priced
            },
            wall_voxel: Money::new(i64::from(structures.wall_cost_per_voxel)),
            cable_voxel: Money::new(i64::from(structures.cable_cost_per_voxel)),
            // A run is laid only in the columns of the laying Stake's holding
            // (`holdfast.md`, section 8), a disc no wider than the grown
            // sphere's radius `r` from its middle: a 4-connected run between
            // two columns of it is at most `2r` across on each axis, so it
            // takes at most `4r + 1` columns. The sim's own reading of the
            // radius rows, so the bound grows with a Spire's bonus as the
            // holding does. The grown radius is the sim's sum of the base row
            // and the bonus row, an `i16` the sim's loader checked, so the
            // bound cannot leave an `i64`; the refusal names the bonus row as
            // the sim's own check of that sum does.
            cable_run_most: i64::from(rules.grown_sphere_radius_voxels())
                .checked_mul(4)
                .and_then(|across| across.checked_add(1))
                .ok_or(RulesGap::OutOfRange {
                    field: "structures.resonance_spire_sphere_bonus_voxels",
                    value: structures.resonance_spire_sphere_bonus_voxels,
                })?,
            charge: Money::new(i64::from(structures.demolition_charge_cost_dollars)),
            // The sim's own reading of the row, which refuses a free part.
            kin_tag: rules.kin_tag_cost(),
        })
    }

    /// The kin tag on one unit (`units.kin_tag_cost_dollars`; M5's
    /// `study1k`): a part, which draws nothing.
    #[must_use]
    pub const fn kin_tag(&self) -> Cost {
        Cost {
            spend: self.kin_tag,
            draw: Kw::ZERO,
        }
    }

    /// A placed beacon: its price, and no draw.
    #[must_use]
    pub const fn beacon(&self) -> Cost {
        self.beacon
    }

    /// One scout.
    #[must_use]
    pub const fn scout(&self) -> Cost {
        self.scout
    }

    /// One wall voxel (`structures.wall_cost_per_voxel`).
    #[must_use]
    pub const fn wall_voxel(&self) -> Money {
        self.wall_voxel
    }

    /// One cable voxel (`structures.cable_cost_per_voxel`; S4's slice 3).
    #[must_use]
    pub const fn cable_voxel(&self) -> Money {
        self.cable_voxel
    }

    /// The most columns one cable run is laid on: `4r + 1` for the grown
    /// sphere's radius `r`, the widest holding a Stake can have (module docs'
    /// table). The bound a cable target commits a seat to, as a wall's box is.
    #[must_use]
    pub const fn cable_run_most(&self) -> i64 {
        self.cable_run_most
    }

    /// One demolition charge (`structures.demolition_charge_cost_dollars`;
    /// S2's plan, decision 9).
    #[must_use]
    pub const fn charge(&self) -> Cost {
        Cost {
            spend: self.charge,
            draw: Kw::ZERO,
        }
    }

    /// One structure of the blueprint a playbook names.
    ///
    /// # Errors
    ///
    /// [`ProjectionError::UnknownBlueprint`] for an id the table does not
    /// price.
    pub fn blueprint(&self, blueprint_id: &str) -> Result<Cost, ProjectionError> {
        BLUEPRINTS
            .iter()
            .zip(self.structures.iter())
            .find(|((id, _), _)| *id == blueprint_id)
            .map(|(_, cost)| *cost)
            .ok_or_else(|| ProjectionError::UnknownBlueprint(blueprint_id.to_owned()))
    }
}

/// What each step of a route orders, sorted into what it adds and what it may
/// add (the module doc, "How sure it is"), exactly, with each cable priced
/// once (the module doc, "A cable's run").
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct RouteOrders {
    /// One entry a route step, in route order, up to the first step the
    /// projection cannot price.
    pub steps: Vec<Orders>,
    /// That step's place in the route and why, when one could not be priced.
    pub refused: Option<(usize, ProjectionError)>,
}

/// What each step of `route` orders over the seat's frozen snapshot `scope`,
/// which says which writ a beacon named by id is on (so a `set_mandate` row
/// can be told apart from a switch) and which of the seat's cables are laid.
///
/// A step that cannot be priced ends the list there, and is named in
/// [`RouteOrders::refused`]: a blueprint the rules table does not price
/// ([`ProjectionError::UnknownBlueprint`]), a wall with no whole box
/// ([`ProjectionError::UnpricedWall`]), or a wall whose box's price leaves
/// `i128` ([`ProjectionError::Overflow`], see [`Tally`]). Every other order a
/// [`Tally`] holds exactly.
#[must_use]
pub fn route_orders(route: &[Step], prices: &Prices, scope: &Scope) -> RouteOrders {
    let mut found = RouteOrders::default();
    let walked = walk_route(route, prices, scope, |step| {
        found.steps.push(step);
        Ok::<(), core::convert::Infallible>(())
    });
    found.refused = match walked {
        Ok(refused) => refused,
        Err(never) => match never {},
    };
    found
}

/// Hands each step's orders to `each`, in route order, up to the first step
/// the projection cannot price, which it answers with its place; an error
/// `each` returns ends the walk and is returned. It holds no list of its own,
/// so a projection that only sums (`project`) takes no room a step.
fn walk_route<E>(
    route: &[Step],
    prices: &Prices,
    scope: &Scope,
    mut each: impl FnMut(Orders) -> Result<(), E>,
) -> Result<Option<(usize, ProjectionError)>, E> {
    let mut cables = Cables::of(route, scope);
    for (index, entry) in route.iter().enumerate() {
        match orders(entry, prices, scope, &mut cables) {
            Ok(step) => each(step)?,
            Err(error) => return Ok(Some((index, error))),
        }
    }
    Ok(None)
}

/// Who lays a cable target a route writes: the beacon a visit names by
/// handle, or the step itself, for a visit to a beacon a description names
/// and for a deploy (each its own holder, since the route cannot say which
/// beacon it will be).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Holder {
    /// A beacon named by its handle.
    Named(String),
    /// The beacon a step at this place in the route deploys or describes.
    Step(usize),
}

/// A route's cables, for pricing each pair of Stakes once (the module doc, "A
/// cable's run"): for each pair of handles, ascending, the distinct holders
/// whose Build list names it, and the pairs already priced.
struct Cables<'a> {
    scope: &'a Scope,
    holders: BTreeMap<[String; 2], BTreeSet<Holder>>,
    priced: BTreeSet<[String; 2]>,
}

impl<'a> Cables<'a> {
    /// Every pair the route's top-level steps name, with its holders.
    fn of(route: &[Step], scope: &'a Scope) -> Cables<'a> {
        let mut holders: BTreeMap<[String; 2], BTreeSet<Holder>> = BTreeMap::new();
        for (index, entry) in route.iter().enumerate() {
            each_target(entry, |target| {
                if let Some((one, other)) = crate::network::cable_handles(target) {
                    holders
                        .entry(sorted_pair(one, other))
                        .or_default()
                        .insert(holder_of(entry, index));
                }
            });
        }
        Cables {
            scope,
            holders,
            priced: BTreeSet::new(),
        }
    }

    /// What one cable target is charged: the columns of its run, at its
    /// first naming in the route, and none after; or item 270's bound per
    /// target, for a target whose ends the snapshot does not place as the
    /// seat's own.
    ///
    /// # Errors
    ///
    /// [`ProjectionError::Overflow`] when a count or the holders' cap leaves
    /// `i128`, which no map the sim generates reaches, and which is said
    /// rather than priced at a looser bound.
    fn charge(
        &mut self,
        target: &BuildTarget,
        run_most: i64,
    ) -> Result<CableCharge, ProjectionError> {
        let Some((one, other)) = crate::network::cable_handles(target) else {
            return Ok(CableCharge::PerTarget);
        };
        let (Some(near), Some(far)) = (self.own_column(one), self.own_column(other)) else {
            return Ok(CableCharge::PerTarget);
        };
        let pair = sorted_pair(one, other);
        // The pass over the route walks the same top-level targets the
        // projection prices, so it found this target's own holder at least;
        // a pair it did not find is priced per target, as an unknown end is.
        let Some(holders) = self.holders.get(&pair) else {
            return Ok(CableCharge::PerTarget);
        };
        let columns = match self.scope.cable(one, other) {
            // Told whole: nothing left to lay.
            Some(known) if known.whole => 0,
            // Not whole, or not named by the sim yet: every column of the
            // run, which the sim's own walk gives (its count is the same from
            // either end), and never the columns it lacks now, which the seat
            // is not told.
            Some(_) | None => i128::try_from(pharmakos_sim::cable::laid_columns(near, far).count())
                .map_err(|_| ProjectionError::Overflow)?,
        };
        let cap = i128::try_from(holders.len())
            .ok()
            .and_then(|count| i128::from(run_most).checked_mul(count))
            .ok_or(ProjectionError::Overflow)?;
        // Charged at the pair's first naming only, once the figure is known.
        Ok(CableCharge::Columns(if self.priced.insert(pair) {
            columns.min(cap)
        } else {
            0
        }))
    }

    /// The column of the seat's own Stake `handle` in the frozen snapshot.
    fn own_column(&self, handle: &str) -> Option<[i32; 2]> {
        let known = self.scope.beacon(handle)?;
        (known.side == Ownership::Own).then_some([known.at.x, known.at.y])
    }
}

/// What a cable target is charged ([`Cables::charge`]).
enum CableCharge {
    /// These columns, exactly: none for a cable told whole, otherwise the
    /// run's columns, within its holders' cap, at the pair's first naming,
    /// and none at a later naming.
    Columns(i128),
    /// Item 270's bound, the most columns one run is laid on inside the
    /// widest holding, for this target alone: its ends are not both the
    /// seat's own Stakes in the snapshot, so its run is unknown.
    PerTarget,
}

/// The two handles in ascending order.
fn sorted_pair(one: &str, other: &str) -> [String; 2] {
    if one <= other {
        [one.to_owned(), other.to_owned()]
    } else {
        [other.to_owned(), one.to_owned()]
    }
}

/// Who lays the Build targets a top-level route step writes ([`Holder`]).
fn holder_of(entry: &Step, index: usize) -> Holder {
    match entry.kind.as_ref() {
        Some(step::Kind::Interface(visit)) => {
            match visit.beacon.as_ref().and_then(|at| at.r#ref.as_ref()) {
                Some(beacon_ref::Ref::BeaconId(id)) => Holder::Named(id.clone()),
                _ => Holder::Step(index),
            }
        }
        _ => Holder::Step(index),
    }
}

/// Hands `each` every Build target a top-level route step writes: a deploy's
/// first Build list, and a visit's rows that set a Build list or add to one.
fn each_target<'r>(entry: &'r Step, mut each: impl FnMut(&'r BuildTarget)) {
    fn build<'r>(settings: Option<&'r MandateSettings>, each: &mut impl FnMut(&'r BuildTarget)) {
        if let Some(mandate_settings::Mandate::Build(build)) =
            settings.and_then(|settings| settings.mandate.as_ref())
        {
            build.targets.iter().for_each(each);
        }
    }
    match entry.kind.as_ref() {
        Some(step::Kind::PlaceBeacon(place)) => build(
            place
                .initial
                .as_ref()
                .and_then(|initial| initial.mandate.as_ref()),
            &mut each,
        ),
        Some(step::Kind::Interface(visit)) => {
            for row in &visit.rows {
                match row.row.as_ref() {
                    Some(
                        interface_row::Row::SetMandate(settings)
                        | interface_row::Row::SetMandateSettings(settings),
                    ) => build(Some(settings), &mut each),
                    Some(interface_row::Row::AddBuildTarget(add)) => {
                        if let Some(target) = add.target.as_ref() {
                            each(target);
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

/// What one route step orders, sorted into its two piles; a cable is charged
/// through `cables`, once a pair.
fn orders(
    entry: &Step,
    prices: &Prices,
    scope: &Scope,
    cables: &mut Cables<'_>,
) -> Result<Orders, ProjectionError> {
    match entry.kind.as_ref() {
        Some(step::Kind::PlaceBeacon(place)) => {
            // A new beacon fields nothing yet, so everything its initial
            // settings order is new. Its kin-tag setting starts off, so only
            // its own `initial` can turn it on.
            let tagging = match place.initial.as_ref() {
                Some(initial) => Tagging::of(scope, Some(initial.kin_tag)),
                None => Tagging::Off,
            };
            let initial = match place
                .initial
                .as_ref()
                .and_then(|initial| initial.mandate.as_ref())
            {
                Some(settings) => settings_tally(settings, prices, cables, tagging)?,
                None => Orders::default(),
            };
            Ok(Orders {
                adds: Tally::of(prices.beacon()).plus(initial.adds)?,
                at_most: initial.at_most,
            })
        }
        Some(step::Kind::Interface(visit)) => {
            let mut found = Orders::default();
            // The visit's last kin-tag row is the setting its beacon holds
            // when the visit ends, which is when the scouts it orders begin
            // to be made; with none, the setting is the beacon's own, which
            // the snapshot does not carry.
            let tagging = Tagging::of(
                scope,
                visit
                    .rows
                    .iter()
                    .rev()
                    .find_map(|row| match row.row.as_ref() {
                        Some(interface_row::Row::SetKinTag(kin_tag)) => Some(kin_tag.tagging),
                        _ => None,
                    }),
            );
            for row in &visit.rows {
                match row.row.as_ref() {
                    Some(interface_row::Row::SetMandate(settings)) => {
                        let ordered = settings_tally(settings, prices, cables, tagging)?;
                        if is_a_switch(visit, settings, scope) {
                            found.adds = found.adds.plus(ordered.adds)?;
                            found.at_most = found.at_most.plus(ordered.at_most)?;
                        } else {
                            found.at_most = found.at_most.plus(ordered.upper()?)?;
                        }
                    }
                    Some(interface_row::Row::SetMandateSettings(settings)) => {
                        found.at_most = found
                            .at_most
                            .plus(settings_tally(settings, prices, cables, tagging)?.upper()?)?;
                    }
                    Some(interface_row::Row::AddBuildTarget(add)) => {
                        if let Some(target) = add.target.as_ref() {
                            found.adds =
                                found.adds.plus(target_tally(target, prices, cables)?)?;
                        }
                    }
                    Some(interface_row::Row::QueueStructure(queue)) => {
                        found.adds = found
                            .adds
                            .plus(Tally::of(prices.blueprint(&queue.blueprint_id)?))?;
                    }
                    Some(
                        interface_row::Row::SetPriority(_)
                        | interface_row::Row::Recycle(_)
                        | interface_row::Row::RemoveBuildTarget(_)
                        // The kin tag's part is paid with each unit a
                        // beacon makes: priced with the scouts the visit
                        // orders ([`Tagging`]), and nothing of its own.
                        | interface_row::Row::SetKinTag(_)
                        // Words by radio cost nothing.
                        | interface_row::Row::SetSay(_)
                        // Installing a rote buys nothing: the cards are data.
                        | interface_row::Row::InstallRote(_)
                        // A structure's recycle buys nothing, and its refund
                        // is not projected, as a beacon's is not
                        // (decisions-log item 249).
                        | interface_row::Row::RecycleStructure(_)
                        // A press buys nothing: it is the Keybearer's hand,
                        // and so is the work at an enemy's machine.
                        | interface_row::Row::Press(_)
                        | interface_row::Row::Tamper(_),
                    )
                    | None => {}
                }
            }
            Ok(found)
        }
        Some(
            step::Kind::Move(_)
            | step::Kind::WaitUntil(_)
            | step::Kind::Hold(_)
            | step::Kind::Broadcast(_),
        )
        | None => Ok(Orders::default()),
    }
}

/// True when a `set_mandate` row certainly switches its beacon's writ: the
/// beacon is named by an id the view knows, and the view says it is on a
/// different writ. A beacon named by a description, or one already on the
/// writ the row names, may already field what the row orders.
fn is_a_switch(visit: &InterfaceStep, settings: &MandateSettings, scope: &Scope) -> bool {
    let Some(beacon_ref::Ref::BeaconId(id)) =
        visit.beacon.as_ref().and_then(|at| at.r#ref.as_ref())
    else {
        return false;
    };
    let Some(known) = scope.beacon(id) else {
        return false;
    };
    let writ = match settings.mandate.as_ref() {
        Some(mandate_settings::Mandate::Build(_)) => MandateKind::Build,
        Some(mandate_settings::Mandate::Survey(_)) => MandateKind::Survey,
        Some(mandate_settings::Mandate::Mine(_)) => MandateKind::Mine,
        Some(mandate_settings::Mandate::Defend(_)) => MandateKind::Defend,
        Some(mandate_settings::Mandate::Attack(_)) => MandateKind::Attack,
        None => return false,
    };
    known.mandate != writ
}

/// Whether the scouts an order fields carry the kin tag (M5's `study1k`):
/// a beacon makes a tagged unit while its setting is on and its seat holds
/// the tag, and each pays for the part.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tagging {
    /// They do not: the seat does not hold the tag, or the setting is off.
    Off,
    /// They do: the playbook sets the setting on.
    On,
    /// They may: the seat holds the tag, and the setting is the beacon's
    /// own, which the snapshot does not carry.
    Unknown,
}

impl Tagging {
    /// The tagging of a beacon whose setting `written` says (`None`: the
    /// playbook says nothing of it), for a seat that holds the tag or not.
    /// An unset or unknown value is refused elsewhere (`E0111`, `E0018`)
    /// and, like the sim's initial setting, writes nothing.
    fn of(scope: &Scope, written: Option<i32>) -> Tagging {
        if !scope.holds(Licence::KinTag) {
            return Tagging::Off;
        }
        match written.map(kin_tag_row::Tagging::try_from) {
            None => Tagging::Unknown,
            Some(Ok(kin_tag_row::Tagging::On)) => Tagging::On,
            Some(Ok(kin_tag_row::Tagging::Off | kin_tag_row::Tagging::Unspecified) | Err(_)) => {
                Tagging::Off
            }
        }
    }
}

/// `count` scouts at `tagging`: each at its price, and each tagged one's
/// part with it, certain or possible as the tagging is.
fn scouts(prices: &Prices, count: u32, tagging: Tagging) -> Result<Orders, ProjectionError> {
    let plain = Tally::times(prices.scout(), count);
    let part = Tally::times(prices.kin_tag(), count);
    Ok(match tagging {
        Tagging::Off => Orders {
            adds: plain,
            at_most: Tally::ZERO,
        },
        Tagging::On => Orders {
            adds: plain.plus(part)?,
            at_most: Tally::ZERO,
        },
        Tagging::Unknown => Orders {
            adds: plain,
            at_most: part,
        },
    })
}

/// What a settings block orders: its Build targets, or its scouts, with the
/// kin tag's part on each scout as `tagging` says.
fn settings_tally(
    settings: &MandateSettings,
    prices: &Prices,
    cables: &mut Cables<'_>,
    tagging: Tagging,
) -> Result<Orders, ProjectionError> {
    let ordered = |adds: Tally| Orders {
        adds,
        at_most: Tally::ZERO,
    };
    match settings.mandate.as_ref() {
        Some(mandate_settings::Mandate::Build(build)) => {
            let mut total = Tally::ZERO;
            for target in &build.targets {
                total = total.plus(target_tally(target, prices, cables)?)?;
            }
            Ok(ordered(total))
        }
        // An omitted count orders no scout, and neither does a written 0
        // (decisions-log item 184 (3)).
        Some(mandate_settings::Mandate::Survey(survey)) => match survey.scout_count {
            Some(count) => scouts(prices, count, tagging),
            None => Ok(ordered(Tally::ZERO)),
        },
        // S2's picket (decision 13): the count is a setting, as Survey's is,
        // so the scouts it orders are priced as Survey's are.
        Some(mandate_settings::Mandate::Defend(defend)) => match defend.picket_scouts {
            Some(pickets) => scouts(prices, pickets, tagging),
            None => Ok(ordered(Tally::ZERO)),
        },
        // S2's demolition charge (decision 9): a raider of an Attack beacon
        // with `breach_allowed` loads one "when the breach needs it", which is
        // a fact about the Push. So one charge per launch is what the playbook
        // may spend, never what it certainly spends: it goes on the upper
        // pile alone, and a further breach in one launch is not counted. One
        // launch is the floor: an edit that writes `breach_allowed` and no
        // `waves` leaves the beacon's count, which is at least one, so the
        // edit may spend one charge whatever it leaves out.
        Some(mandate_settings::Mandate::Attack(attack)) => Ok(Orders {
            adds: Tally::ZERO,
            at_most: if attack.breach_allowed == Some(true) {
                Tally::times(prices.charge(), attack.waves.max(1))
            } else {
                Tally::ZERO
            },
        }),
        Some(mandate_settings::Mandate::Mine(_)) | None => Ok(ordered(Tally::ZERO)),
    }
}

/// One Build target: one structure of its blueprint, or a wall's voxels.
///
/// **A wall is priced by its box** (S2's plan, decision 10: "each voxel at
/// `wall_cost_per_voxel`"). The box's voxels are an upper bound on the wall's:
/// each column is filled from the ground's top to `max.z`, and `min.z` lies at
/// or below the ground, so the ground fills the bottom of the box and the wall
/// can only be smaller. Where the ground is the view does not say, so the box
/// is what the playbook commits the seat to at most. A wall has no draw.
///
/// # Errors
///
/// As [`Prices::blueprint`], and [`ProjectionError::UnpricedWall`] for a
/// wall with no box, or an inside-out one, which `E0101` and `E0406` name.
fn target_tally(
    target: &BuildTarget,
    prices: &Prices,
    cables: &mut Cables<'_>,
) -> Result<Tally, ProjectionError> {
    if target.blueprint_id == WALL {
        let voxels = wall_voxels(target).ok_or(ProjectionError::UnpricedWall)?;
        // Checked, never saturated: a box near the map's `i32` corners holds
        // about 2^99 voxels, and at a 32-bit price the product can leave
        // `i128`, which is past every treasury and is said as such.
        let spend = i128::from(prices.wall_voxel().raw())
            .checked_mul(voxels)
            .ok_or(ProjectionError::Overflow)?;
        return Ok(Tally { spend, draw: 0 });
    }
    // A cable is priced once a route for its pair of Stakes, by what the
    // frozen snapshot tells the seat of it (the module doc, "A cable's run");
    // one whose ends the snapshot does not place as the seat's own keeps
    // item 270's bound, the most columns a run is laid on, per target.
    if target.blueprint_id == CABLE {
        let columns = match cables.charge(target, prices.cable_run_most())? {
            CableCharge::Columns(columns) => columns,
            CableCharge::PerTarget => i128::from(prices.cable_run_most()),
        };
        let spend = i128::from(prices.cable_voxel().raw())
            .checked_mul(columns)
            .ok_or(ProjectionError::Overflow)?;
        return Ok(Tally { spend, draw: 0 });
    }
    prices.blueprint(&target.blueprint_id).map(Tally::of)
}

/// The voxels of a wall's box, inclusive at both ends, or `None` when it has
/// no box or an inside-out one. Exact: three `i32` extents multiply to below
/// 2^99, inside `i128`.
fn wall_voxels(target: &BuildTarget) -> Option<i128> {
    let wall_box = target.wall_box.as_ref()?;
    let (low, high) = (wall_box.min.as_ref()?, wall_box.max.as_ref()?);
    let extent = |from: i32, to: i32| -> Option<i128> {
        let span = i128::from(to)
            .checked_sub(i128::from(from))?
            .checked_add(1)?;
        (span > 0).then_some(span)
    };
    extent(low.x, high.x)?
        .checked_mul(extent(low.y, high.y)?)?
        .checked_mul(extent(low.z, high.z)?)
}

/// What the playbook orders, and what the seat is left with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Projection {
    /// What the route orders, in `$`.
    pub spend: Money,
    /// The treasury once all of it has left, in `$`. Negative means the
    /// playbook has ordered more than the seat can pay for.
    pub treasury_after: Money,
    /// The `kW` the route adds to the grid's draw.
    pub draw_added: Kw,
    /// Supply minus draw once the route has fielded everything, in `kW`.
    /// Negative means a shortfall, which is an error unless the playbook sets
    /// `allow_dormant_beacons` (spec section 11).
    pub headroom_after: Kw,
}

impl Projection {
    /// True when the treasury cannot cover what the route orders.
    #[must_use]
    pub const fn overspends(&self) -> bool {
        self.treasury_after.raw() < 0
    }

    /// True when the grid cannot carry what the route fields.
    #[must_use]
    pub const fn is_short_of_power(&self) -> bool {
        self.headroom_after.raw() < 0
    }
}

/// Projects a playbook's route against the seat's frozen snapshot `scope`: its
/// economy, and its own Stakes and cables, which a cable's price reads (the
/// module doc, "A cable's run").
///
/// # Errors
///
/// The first step [`route_orders`] cannot price, and
/// [`ProjectionError::Overflow`] when the sums, or the treasury or the headroom
/// left, would not fit their type — reported rather than saturated, because a
/// treasury that silently clamps is a wrong answer in the reassuring direction
/// (AGENTS.md section 4.1).
pub fn project(
    playbook: &Playbook,
    scope: &Scope,
    prices: &Prices,
) -> Result<Projection, ProjectionError> {
    let economy: SeatEconomy = scope.economy();
    let mut wide = Tally::ZERO;
    if let Some(body) = playbook.declarative.as_ref() {
        let refused = walk_route(&body.route, prices, scope, |step| {
            wide = wide.plus(step.upper()?)?;
            Ok(())
        })?;
        if let Some((_, error)) = refused {
            return Err(error);
        }
    }
    let total = wide.narrow()?;
    let treasury_after = economy
        .treasury
        .checked_sub(total.spend)
        .ok_or(ProjectionError::Overflow)?;
    let headroom_after = economy
        .supply
        .checked_sub(economy.draw)
        .and_then(|headroom| headroom.checked_sub(total.draw))
        .ok_or(ProjectionError::Overflow)?;
    Ok(Projection {
        spend: total.spend,
        treasury_after,
        draw_added: total.draw,
        headroom_after,
    })
}

#[cfg(test)]
mod tests {
    use pharmakos_sim::tables::StructureKind;

    use super::{Cost, Prices, ProjectionError, Tally, project, route_orders};
    use crate::scope::{KnownBeacon, KnownCable, Ownership, Scope};
    use pharmakos_proto::gp::v1::{BeaconRef, Location, Voxel, beacon_ref, location};
    use pharmakos_proto::gp::v1::{
        BuildSettings, BuildTarget, Declarative, InitialSettings, InterfaceRow, InterfaceStep,
        MandateSettings, PlaceBeaconStep, Playbook, QueueStructureRow, Step, SurveySettings,
        interface_row, mandate_settings, step,
    };
    use pharmakos_sim::knowledge::SeatEconomy;
    use pharmakos_sim::math::quantity::{Kw, Money};
    use pharmakos_sim::rules::RulesTable;
    use pharmakos_sim::tables::SeatId;

    fn rules() -> RulesTable {
        RulesTable::load(std::path::Path::new("../../rules/rules.v1.json"))
            .expect("the committed rules table")
    }

    fn prices() -> Prices {
        Prices::from_rules(&rules()).expect("the committed table prices everything")
    }

    fn economy() -> SeatEconomy {
        SeatEconomy {
            treasury: Money::new(200),
            supply: Kw::new(10),
            draw: Kw::new(2),
        }
    }

    /// The seat's frozen snapshot with no Stake and no cable: the economy
    /// alone.
    fn scope() -> Scope {
        Scope::new(SeatId::new(0), economy())
    }

    /// The seat's own Stake `id` standing at column `(x, 0)`.
    fn stake(id: &str, x: i32) -> KnownBeacon {
        KnownBeacon {
            beacon_id: id.to_owned(),
            owner: SeatId::new(0),
            side: Ownership::Own,
            mandate: pharmakos_proto::gp::v1::beacon_filter::MandateKind::Build,
            tags: Vec::new(),
            at: Voxel { x, y: 0, z: 4 },
            is_core: id == "b_00",
        }
    }

    /// A snapshot holding `b_00` at column 0 and `b_01` at column `far`.
    fn stakes(far: i32) -> Scope {
        let mut scope = scope();
        scope.push_beacon(stake("b_00", 0));
        scope.push_beacon(stake("b_01", far));
        scope
    }

    /// A reference to the beacon `id`.
    fn handle(id: &str) -> BeaconRef {
        BeaconRef {
            r#ref: Some(beacon_ref::Ref::BeaconId(id.to_owned())),
        }
    }

    /// A cable target from `from` to `to`.
    fn cable(from: &str, to: &str) -> BuildTarget {
        BuildTarget {
            blueprint_id: String::from("cable"),
            anchor: Some(Location {
                place: Some(location::Place::BeaconAnchor(handle(from))),
            }),
            cable_to: Some(handle(to)),
            ..BuildTarget::default()
        }
    }

    /// A visit to `holder` adding `target` to its Build list.
    fn lay(holder: &str, target: BuildTarget) -> Step {
        Step {
            kind: Some(step::Kind::Interface(InterfaceStep {
                beacon: Some(handle(holder)),
                rows: vec![InterfaceRow {
                    row: Some(interface_row::Row::AddBuildTarget(
                        pharmakos_proto::gp::v1::AddBuildTargetRow {
                            target: Some(target),
                        },
                    )),
                }],
            })),
            ..Step::default()
        }
    }

    /// One cable voxel's price.
    fn voxel() -> i64 {
        prices().cable_voxel().raw()
    }

    fn playbook(route: Vec<Step>) -> Playbook {
        Playbook {
            declarative: Some(Declarative {
                route,
                ..Declarative::default()
            }),
            ..Playbook::default()
        }
    }

    fn place(mandate: Option<mandate_settings::Mandate>) -> Step {
        Step {
            kind: Some(step::Kind::PlaceBeacon(PlaceBeaconStep {
                at: None,
                tags: Vec::new(),
                initial: mandate.map(|mandate| InitialSettings {
                    priority: 0,
                    kin_tag: 0,
                    mandate: Some(MandateSettings {
                        roe: 0,
                        retreat_hp_pct: None,
                        mandate: Some(mandate),
                    }),
                }),
            })),
            ..Step::default()
        }
    }

    fn visit(row: interface_row::Row) -> Step {
        Step {
            kind: Some(step::Kind::Interface(InterfaceStep {
                beacon: None,
                rows: vec![InterfaceRow { row: Some(row) }],
            })),
            ..Step::default()
        }
    }

    fn generator() -> BuildTarget {
        BuildTarget {
            blueprint_id: "generator".to_owned(),
            anchor: None,
            rotation_quarter_turns: 0,
            order: 0,
            wall_box: None,
            cable_to: None,
            line: 0,
        }
    }

    /// X-12's charge, and the key-core's net zero: a deploy costs a beacon's
    /// `$` 60 and adds no draw.
    #[test]
    fn a_deploy_costs_a_beacon_and_adds_no_draw() {
        let projection =
            project(&playbook(vec![place(None)]), &scope(), &prices()).expect("priced");
        assert_eq!(projection.spend, Money::new(60));
        assert_eq!(projection.treasury_after, Money::new(140));
        assert_eq!(projection.draw_added, Kw::new(0));
        assert_eq!(projection.headroom_after, Kw::new(8));
        assert!(!projection.overspends());
        assert!(!projection.is_short_of_power());
    }

    /// S1-47: a Build target is priced at its blueprint, wherever it is
    /// written, and a Generator draws nothing.
    #[test]
    fn build_targets_cost_their_blueprint_wherever_they_are_written() {
        let build = || {
            mandate_settings::Mandate::Build(BuildSettings {
                targets: vec![generator(), generator()],
                ..BuildSettings::default()
            })
        };
        let deploy =
            project(&playbook(vec![place(Some(build()))]), &scope(), &prices()).expect("priced");
        assert_eq!(deploy.spend, Money::new(60 + 2 * 80));
        assert_eq!(deploy.draw_added, Kw::new(0));
        assert!(deploy.overspends());

        let added = project(
            &playbook(vec![visit(interface_row::Row::AddBuildTarget(
                pharmakos_proto::gp::v1::AddBuildTargetRow {
                    target: Some(generator()),
                },
            ))]),
            &scope(),
            &prices(),
        )
        .expect("priced");
        assert_eq!(added.spend, Money::new(80));
    }

    /// S1-47: the one unit a playbook orders is a Survey's scout count.
    #[test]
    fn ordered_scouts_cost_their_price_and_draw_a_unit_each() {
        let survey = mandate_settings::Mandate::Survey(SurveySettings {
            probe_areas: Vec::new(),
            scout_count: Some(9),
            clear_probe_areas: false,
        });
        let projection =
            project(&playbook(vec![place(Some(survey))]), &scope(), &prices()).expect("priced");
        assert_eq!(projection.spend, Money::new(60 + 9 * 10));
        assert_eq!(projection.draw_added, Kw::new(9));
        assert_eq!(projection.headroom_after, Kw::new(-1));
        assert!(projection.is_short_of_power());
    }

    #[test]
    fn a_queued_structure_costs_its_row_and_draws_by_the_sims_rule() {
        let queue = |id: &str| {
            visit(interface_row::Row::QueueStructure(QueueStructureRow {
                blueprint_id: id.to_owned(),
            }))
        };
        let mortar =
            project(&playbook(vec![queue("mortar")]), &scope(), &prices()).expect("priced");
        assert_eq!(mortar.spend, Money::new(90));
        assert_eq!(mortar.draw_added, Kw::new(3));
        // An autocannon runs off the deep bore, outside the grid.
        let cannon =
            project(&playbook(vec![queue("autocannon")]), &scope(), &prices()).expect("priced");
        assert_eq!(cannon.draw_added, Kw::new(0));
    }

    /// Every blueprint a playbook names is priced from its own row: the
    /// House (M5's `study0`) once fell off the end of a shorter price list.
    #[test]
    fn every_named_blueprint_is_priced_from_its_row() {
        let prices = prices();
        for (id, _) in super::BLUEPRINTS {
            assert!(prices.blueprint(id).is_ok(), "{id}");
        }
        assert_eq!(
            prices.blueprint("proving_house").map(|cost| cost.spend),
            Ok(Money::new(300)),
            "the committed House row"
        );
        assert_eq!(
            prices.blueprint("sensor_spire"),
            Ok(super::Cost {
                spend: Money::new(120),
                draw: Kw::new(3),
            }),
            "the committed Sensor Spire row"
        );
        assert_eq!(
            prices.blueprint("radio_mast"),
            Ok(super::Cost {
                spend: Money::new(120),
                draw: Kw::new(3),
            }),
            "the committed Radio Mast row"
        );
    }

    /// Every kind the sim defines is priced, by its row or by the voxel, so a
    /// kind the sim adds cannot be ordered at no price.
    #[test]
    fn every_kind_the_sim_defines_is_priced() {
        for kind in StructureKind::ALL {
            let by_row = super::BLUEPRINTS
                .iter()
                .any(|(id, listed)| *listed == kind && *id == kind.blueprint_id());
            let by_voxel = [super::WALL, super::CABLE].contains(&kind.blueprint_id());
            assert!(by_row != by_voxel, "{kind:?}");
        }
    }

    #[test]
    fn an_unknown_blueprint_is_an_error_rather_than_free() {
        let target = BuildTarget {
            blueprint_id: "death_ray".to_owned(),
            ..generator()
        };
        let build = mandate_settings::Mandate::Build(BuildSettings {
            targets: vec![target],
            ..BuildSettings::default()
        });
        assert_eq!(
            project(&playbook(vec![place(Some(build))]), &scope(), &prices()),
            Err(ProjectionError::UnknownBlueprint("death_ray".to_owned()))
        );
    }

    #[test]
    fn a_route_that_orders_nothing_spends_nothing() {
        let projection = project(&playbook(Vec::new()), &scope(), &prices()).expect("priced");
        assert_eq!(projection.spend, Money::new(0));
        assert_eq!(projection.treasury_after, Money::new(200));
    }

    #[test]
    fn an_overflowing_order_is_refused_rather_than_wrapped() {
        assert_eq!(
            Cost {
                spend: Money::new(i64::MAX),
                draw: Kw::new(0)
            }
            .plus(Cost {
                spend: Money::new(1),
                draw: Kw::new(0)
            }),
            Err(ProjectionError::Overflow)
        );
        // One malformed count is past the sim's types, and the upper bound
        // refuses it; the tally the estimate stage reads holds it exactly.
        let survey = mandate_settings::Mandate::Survey(SurveySettings {
            probe_areas: Vec::new(),
            scout_count: Some(u32::MAX),
            clear_probe_areas: false,
        });
        let playbook = playbook(vec![place(Some(survey))]);
        assert_eq!(
            project(&playbook, &scope(), &prices()),
            Err(ProjectionError::Overflow)
        );
        let tally = Tally::times(prices().scout(), u32::MAX);
        assert_eq!(tally.draw, i128::from(u32::MAX));
        assert_eq!(tally.spend, 10 * i128::from(u32::MAX));
    }

    /// A `cable` target whose ends the snapshot does not place keeps item
    /// 270's bound: the most columns one run is laid on inside the widest
    /// holding, at the cable's price per voxel, per target, and no draw.
    #[test]
    fn a_cable_with_an_end_the_snapshot_does_not_place_is_priced_at_its_longest_run() {
        let cable = BuildTarget {
            blueprint_id: String::from("cable"),
            ..BuildTarget::default()
        };
        let build = mandate_settings::Mandate::Build(BuildSettings {
            targets: vec![cable],
            ..BuildSettings::default()
        });
        let projection =
            project(&playbook(vec![place(Some(build))]), &scope(), &prices()).expect("priced");
        let rules = rules();
        let cost = rules
            .message()
            .structures
            .as_ref()
            .map(|structures| i64::from(structures.cable_cost_per_voxel))
            .expect("a structures block");
        let most = i64::from(rules.grown_sphere_radius_voxels()) * 4 + 1;
        assert_eq!(prices().cable_run_most(), most);
        assert_eq!(
            projection.spend,
            Money::new(prices().beacon().spend.raw() + cost * most)
        );
        assert_eq!(projection.draw_added, Kw::new(0), "a cable draws nothing");
    }

    /// Decisions-log item 287 (6): one cable named twice, from each of its
    /// Stakes, across two steps, is priced once, at the first step, at its
    /// run's columns, the same whichever end a target writes first.
    #[test]
    fn a_cable_named_twice_is_priced_once_at_its_run() {
        let route = vec![
            lay("b_00", cable("b_00", "b_01")),
            lay("b_01", cable("b_01", "b_00")),
        ];
        let found = route_orders(&route, &prices(), &stakes(6));
        assert_eq!(found.refused, None);
        let spends: Vec<i128> = found
            .steps
            .iter()
            .map(|orders| orders.upper().expect("sums").spend)
            .collect();
        // Columns 1 to 5 lie between the two Stakes.
        assert_eq!(spends, vec![i128::from(5 * voxel()), 0]);
        let reversed = vec![lay("b_01", cable("b_01", "b_00"))];
        assert_eq!(
            project(&playbook(reversed), &stakes(6), &prices())
                .expect("priced")
                .spend,
            Money::new(5 * voxel()),
            "the same from the other end"
        );
    }

    /// A cable the snapshot holds is priced by what the seat is told of it:
    /// nothing for one told whole, and its whole run for one that is not,
    /// however much of it lies laid.
    #[test]
    fn a_known_cable_is_priced_by_whether_it_is_told_whole() {
        for (whole, columns) in [(true, 0_i64), (false, 5)] {
            let scope = stakes(6)
                .with_cable(KnownCable {
                    from: "b_00".to_owned(),
                    to: "b_01".to_owned(),
                    whole,
                    laid_by: vec!["b_00".to_owned()],
                })
                .expect("a cable of the seat's");
            let spend = project(
                &playbook(vec![lay("b_00", cable("b_00", "b_01"))]),
                &scope,
                &prices(),
            )
            .expect("priced")
            .spend;
            assert_eq!(spend, Money::new(columns * voxel()), "whole: {whole}");
        }
    }

    /// A run longer than one holding is capped at `4r + 1` columns for each
    /// distinct holder that names it, and never priced above item 270's
    /// figure for the same route.
    #[test]
    fn a_long_run_is_capped_by_its_holders() {
        let most = prices().cable_run_most();
        let far = i32::try_from(4 * most).expect("a column");
        let one = vec![lay("b_00", cable("b_00", "b_01"))];
        assert_eq!(
            project(&playbook(one), &stakes(far), &prices())
                .expect("priced")
                .spend,
            Money::new(most * voxel()),
            "one holder lays at most its holding's run"
        );
        let both = vec![
            lay("b_00", cable("b_00", "b_01")),
            lay("b_01", cable("b_00", "b_01")),
        ];
        assert_eq!(
            project(&playbook(both.clone()), &stakes(far), &prices())
                .expect("priced")
                .spend,
            Money::new(2 * most * voxel()),
            "two holders, twice"
        );
        assert_eq!(
            project(&playbook(both), &scope(), &prices())
                .expect("priced")
                .spend,
            Money::new(2 * most * voxel()),
            "item 270's figure, with no Stake placed"
        );
    }

    /// An end the snapshot does not hold as the seat's own Stake (another
    /// seat's, or none) keeps item 270's bound per target, with no pricing
    /// once.
    #[test]
    fn a_cable_to_a_stake_not_the_seats_keeps_the_bound_per_target() {
        let mut scope = stakes(6);
        scope.push_beacon(KnownBeacon {
            beacon_id: "e_00".to_owned(),
            owner: SeatId::new(1),
            side: Ownership::EnemyKnown,
            ..stake("e_00", 9)
        });
        let route = vec![
            lay("b_00", cable("b_00", "e_00")),
            lay("b_00", cable("b_00", "e_00")),
        ];
        assert_eq!(
            project(&playbook(route), &scope, &prices())
                .expect("priced")
                .spend,
            Money::new(2 * prices().cable_run_most() * voxel())
        );
    }

    /// Over generated routes and snapshots: the tight figure is never above
    /// item 270's (each cable target at the longest run, which is what the
    /// projection gives with no Stake placed), it is equal when no cable is
    /// named, and the steps [`route_orders`] lists sum to [`project`]'s spend.
    #[test]
    fn the_tight_figure_never_passes_item_270s_over_generated_routes() {
        // A seeded xorshift, so every run is the same run.
        let mut state: u64 = 0x5eed_0287_0006_0001;
        let mut next = |below: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % below
        };
        let most = prices().cable_run_most();
        let span = u64::try_from(3 * most).expect("a span");
        let ends = ["b_00", "b_01", "b_02", "e_00"];
        for _ in 0..2_000 {
            let far = [
                i32::try_from(1 + next(span)).expect("a column"),
                i32::try_from(1 + next(span)).expect("a column"),
            ];
            let mut scope = stakes(far[0]);
            scope.push_beacon(stake("b_02", far[1]));
            if next(2) == 0 {
                scope
                    .set_cable(KnownCable {
                        from: "b_00".to_owned(),
                        to: "b_01".to_owned(),
                        whole: next(2) == 0,
                        laid_by: Vec::new(),
                    })
                    .expect("a cable of the seat's");
            }
            let mut route = Vec::new();
            let mut named = false;
            for _ in 0..=next(6) {
                match next(3) {
                    0 => {
                        let mut end = |among: u64| {
                            ends.get(usize::try_from(next(among)).expect("an index"))
                                .copied()
                                .expect("one of the ends")
                        };
                        let (one, other, holder) = (end(4), end(4), end(3));
                        named = true;
                        route.push(lay(holder, cable(one, other)));
                    }
                    1 => route.push(place(None)),
                    _ => route.push(visit(interface_row::Row::QueueStructure(
                        QueueStructureRow {
                            blueprint_id: "mortar".to_owned(),
                        },
                    ))),
                }
            }
            let tight = project(&playbook(route.clone()), &scope, &prices())
                .expect("priced")
                .spend;
            let loose = project(&playbook(route.clone()), &self::scope(), &prices())
                .expect("priced")
                .spend;
            assert!(tight <= loose, "{tight:?} past {loose:?}");
            if !named {
                assert_eq!(tight, loose, "no cable, one figure");
            }
            let steps = route_orders(&route, &prices(), &scope);
            assert_eq!(steps.refused, None);
            let mut sum = Tally::ZERO;
            for step in &steps.steps {
                sum = sum.plus(step.upper().expect("sums")).expect("sums");
            }
            assert_eq!(
                sum.spend,
                i128::from(tight.raw()),
                "the steps sum to the projection"
            );
        }
    }

    #[test]
    fn a_missing_price_is_refused_rather_than_zero() {
        let mut message = rules().message().clone();
        if let Some(units) = message.units.as_mut() {
            units.scout = None;
        }
        // Since S2's `base` lane the sim reads every unit row typed at load
        // (decisions-log item 136 (5)), so a table without the row is refused
        // before any reader, this one included, can price from it.
        assert_eq!(
            RulesTable::from_message(&message),
            Err(pharmakos_sim::rules::RulesError::MissingBlock(
                "units.scout"
            ))
        );
    }

    /// The kin tag's part on each ordered scout (M5's `study1k`; the review
    /// of its pull request): certain where the deploy or the visit sets the
    /// tag on, possible where the visit says nothing and the seat holds it,
    /// and nothing where the seat does not hold it or the setting is off.
    #[test]
    fn the_kin_tag_is_priced_on_each_ordered_scout() {
        let orders = |route: &str, held: bool| {
            let text = format!(
                r#"{{"schema_version":{{"major":1}},"kind":"PLAYBOOK","meta":{{"title":"t","author_kind":"HUMAN"}},"declarative":{{"route":[{route}]}},"fallback":{{"hold":{{"at":{{"safest":{{}}}}}}}}}}"#
            );
            let playbook: Playbook =
                pharmakos_proto::json::decode(&text).expect("the playbook decodes");
            let scope = if held {
                scope()
                    .with_licence(pharmakos_proto::gp::v1::Licence::KinTag)
                    .expect("the licence joins the snapshot")
            } else {
                scope()
            };
            let route = &playbook.declarative.as_ref().expect("a route").route;
            let found = route_orders(route, &prices(), &scope);
            assert_eq!(found.refused, None);
            *found.steps.first().expect("the route orders one step")
        };
        let part = i128::from(prices().kin_tag().spend.raw()) * 4;
        assert!(part > 0);

        let placed = |tagging: &str| {
            format!(
                r#"{{"label":"p","place_beacon":{{"at":{{"voxel":{{"x":1,"y":1,"z":0}}}},"initial":{{"mandate":{{"survey":{{"scout_count":4}}}}{tagging}}}}}}}"#
            )
        };
        let plain = orders(&placed(""), true);
        let on = orders(&placed(r#","kin_tag":"ON""#), true);
        let unheld = orders(&placed(r#","kin_tag":"ON""#), false);
        assert_eq!(
            on.adds.spend - plain.adds.spend,
            part,
            "the deploy sets it on"
        );
        assert_eq!(on.at_most, plain.at_most);
        assert_eq!(unheld, plain, "a seat that does not hold the tag buys none");

        let visit = |rows: &str| {
            format!(
                r#"{{"label":"v","interface":{{"beacon":{{"beacon_id":"b_00"}},"rows":[{rows}]}}}}"#
            )
        };
        let survey = r#"{"set_mandate":{"survey":{"scout_count":4}}}"#;
        let silent = orders(&visit(survey), true);
        let silent_unheld = orders(&visit(survey), false);
        assert_eq!(
            silent.upper().expect("sums").spend - silent_unheld.upper().expect("sums").spend,
            part,
            "a visit that says nothing may buy the part"
        );
        assert_eq!(silent.adds, silent_unheld.adds, "but never certainly");
        let off = orders(
            &visit(&format!(
                r#"{{"set_kin_tag":{{"tagging":"OFF"}}}},{survey}"#
            )),
            true,
        );
        assert_eq!(off, silent_unheld, "a visit that sets it off buys none");
        let set_on = orders(
            &visit(&format!(r#"{survey},{{"set_kin_tag":{{"tagging":"ON"}}}}"#)),
            true,
        );
        assert_eq!(
            set_on.upper().expect("sums").spend - silent_unheld.upper().expect("sums").spend,
            part,
            "the visit's last kin-tag row is the setting its scouts are made under"
        );
    }
}
