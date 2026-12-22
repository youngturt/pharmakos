// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Push view's **test switch** (M7's `sense2-push`;
//! `docs/design/sensing.md`, section 7, "The test switch"; decisions-log items
//! 337 (7) and 359 (1)).
//!
//! A Push shows a seat what it has been told. The switch shows the other way in
//! the same match, so the two can be compared by playing: while it is on, the
//! Push's view also carries what every sensor of the seat's own sees as it
//! happens, each thing the seat was not told marked unreported, and draws the
//! seat's own things as they stand.
//!
//! # Whose view it changes, and nobody else's
//!
//! * A match has the switch only when its host was started with it
//!   ([`crate::serve::run_with_unreported_view`]), which is fixed for the
//!   match. It is in no config line, save or `match.json`, and the external
//!   seat's host has no way to ask for it.
//! * It changes the view sent under **one token**: the seat token the host
//!   minted for its own client. It is held by the token's handle and not by its
//!   seat, so the seat's advisor, the lobby, a spectator and every other seat
//!   are sent what they were always sent.
//! * That view is drawn from **a feed of its own**, copied from the match's as
//!   the first page of a Push is asked for with the switch on, and let go of as
//!   the Push ends or the switch is turned off. The match's own feed is read
//!   and brought up to date for the seat exactly as it is with the switch off,
//!   so no handle, stamp or shot told to anybody else moves with it. Each feed
//!   has its own view id: a cursor of one is stale to the other, and the client
//!   asks for a keyframe, as it does for any cursor a view no longer has.
//!
//! Nothing here is hashed or saved, and nothing outside `get_view` reads it.

use crate::error::Error;
use crate::fog::Viewer;
use crate::token::Handle;
use crate::viewfeed::ViewFeed;

/// The switch of a match whose host was started with it.
#[derive(Debug)]
pub(crate) struct UnreportedView {
    /// The one token whose view it changes: the host's own client's.
    client: Handle,
    /// Whether it is on.
    on: bool,
    /// How many feeds of its own it has made: what keeps the view id of each
    /// from being another's.
    made: u64,
    /// The feed that view is drawn from, while a Push is shown so.
    feed: Option<ViewFeed>,
}

impl UnreportedView {
    /// A switch for the client `client` is the token of, off.
    pub(crate) const fn offered_to(client: Handle) -> UnreportedView {
        UnreportedView {
            client,
            on: false,
            made: 0,
            feed: None,
        }
    }

    /// Whether the switch is on, to the one token it is told to; `None` to any
    /// other.
    pub(crate) fn told_to(&self, handle: Handle) -> Option<bool> {
        (self.client == handle).then_some(self.on)
    }

    /// Turn it on or off. Off lets go of its feed.
    pub(crate) fn turn(&mut self, on: bool) {
        self.on = on;
        if !on {
            self.feed = None;
        }
    }

    /// The Push it was shown in is over: let go of its feed. Whether it is on
    /// stands.
    pub(crate) fn close(&mut self) {
        self.feed = None;
    }

    /// The feed it is drawn from, when it has one now.
    pub(crate) const fn feed_mut(&mut self) -> Option<&mut ViewFeed> {
        self.feed.as_mut()
    }

    /// The feed it is drawn from for `viewer`, copied from `told`, the match's
    /// own, when it has none.
    ///
    /// # Errors
    ///
    /// [`crate::error::Code::Internal`] for more feeds than a count holds.
    pub(crate) fn feed_for(
        &mut self,
        told: &ViewFeed,
        viewer: Viewer,
    ) -> Result<&mut ViewFeed, Error> {
        if self.feed.is_none() {
            self.made = self.made.checked_add(1).ok_or_else(|| {
                Error::internal("the test switch made more feeds than a count holds")
            })?;
            self.feed = Some(told.copy_for(viewer, self.made));
        }
        self.feed
            .as_mut()
            .ok_or_else(|| Error::internal("the test switch lost the feed it had just made"))
    }
}
