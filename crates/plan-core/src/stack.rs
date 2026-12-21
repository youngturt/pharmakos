// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The stack a player's text is read on (S3's `vfyq2`, fix pass 2, item E).
//!
//! Every reader, writer, verifier stage and renderer of a playbook recurses on
//! its nesting, and the grammar bounds that nesting at
//! [`pharmakos_proto::json::grammar::MAX_DEPTH`] containers. A bound on depth
//! is a bound on the stack only once the stack itself is a stated number, so
//! no entry point that reads player text runs it on a thread whose size the
//! platform chose: not the main thread (1 MiB on Windows, the MSVC linker's
//! default; 8 MiB on Linux and macOS), and not `std::thread::spawn`'s
//! default, which `RUST_MIN_STACK` moves. Each one starts its work on a
//! thread made by [`player_text_thread`]:
//!
//! * `gamectl`'s whole command (`verify`, `host`, `scenario run`,
//!   `seat doctor`, and the external seat's `match` commands), from its
//!   `main`;
//! * the gateway's surface thread, which answers every method, and its
//!   connection threads, which parse every frame (`serve.rs`), and its
//!   accept threads (`net.rs`), which read no text and are held to the same
//!   door so that no thread in the gateway is made any other way.
//!
//! `tests/stack.rs` in the gateway and in `gamectl` run the deepest accepted
//! text, and the deepest refused one, through those real entry points on a
//! thread of **half** this size in a debug build, where frames are largest: a
//! factor of two over the worst build, not a pass. `gamectl`'s also plays a
//! whole match through the `match` commands on that half.

/// The stack, in bytes, of every thread that reads player text.
///
/// Measured when it was set (2026-11-20, Windows, MSVC, a debug build,
/// bisected to 4 KiB): the deepest playbook needed at most 322 KiB through
/// every planning method's door in the gateway (most of it the hosted
/// match's own, the same at any depth), 259 KiB through `gamectl verify`, and
/// 259 KiB through every reader, writer and renderer in plan-core, about
/// 3.6 KiB a container. So half of 4 MiB is more than six times the worst
/// debug need. A thread's stack is reserved address space, committed only as
/// it is touched, so the figure costs no memory a reader does not use.
///
/// The external seat's `match` commands, measured later (2026-12-20, the
/// same build; the stack the thread had committed when the command
/// returned, read from the thread's own record, to 4 KiB): each opens or
/// resumes a whole match, and needed 1712 KiB for `match new`, 1936 KiB for
/// a `match call set_ready` and 1112 KiB for `match tally`, nearly all of it
/// the frames of the opening path, where a debug build gave every by-value
/// move of the 17 KiB runner, inside the host inside the surface, its own
/// slot (`external::run` 496 KiB, `serve::resume_surface` 303 KiB,
/// `serve::open_match` 279 KiB). With the runner boxed in the host and the
/// surface boxed before it leaves `open_surface` and `resume_surface`, they need 272, 288 and 280 KiB, the
/// largest frame left the 85 KiB that holds the generated world before the
/// runner takes it: half of 4 MiB is still more than seven times as much.
pub const PLAYER_TEXT_STACK: usize = 4 << 20;

/// A thread builder for work that reads player text: named, and on
/// [`PLAYER_TEXT_STACK`] bytes of stack.
pub fn player_text_thread(name: impl Into<String>) -> std::thread::Builder {
    std::thread::Builder::new()
        .name(name.into())
        .stack_size(PLAYER_TEXT_STACK)
}
