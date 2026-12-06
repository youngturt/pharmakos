// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The `$` and `kW` projection the Quartermaster's rules imply, against the
//! seat's frozen snapshot.
//!
//! The arithmetic is `pharmakos_verifier::projection`'s. It lived here until
//! S1, when the verifier's estimate stage needed it and this crate's
//! dependency on the verifier made the call a cycle, so it moved **down** into
//! the verifier and this module re-exports it (S1's plan, task `proj`). One
//! price list, one projection, whichever caller asks: it reads the seat's
//! frozen snapshot as a verifier [`pharmakos_verifier::Scope`], its economy and
//! its own Stakes and cables (decisions-log item 287 (6)), and this crate keeps
//! no second door to it.

pub use pharmakos_verifier::projection::{
    Cost, Orders, Prices, Projection, ProjectionError, RouteOrders, project, route_orders,
};
