// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the client draws of heard gunfire, held to the gateway's own pages and to the rules table
//! (M8's `ears5`).

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "clippy.toml sets allow-expect-in-tests, but that configuration only recognises \
              #[test] functions and #[cfg(test)] modules, not an integration test's helpers. A \
              panic is this file's failure report."
)]

use pharmakos_client_gdext::heard::{MOST_TOLD, MOST_UNREPORTED, Strength, wash};
use pharmakos_client_gdext::rules::table_from_json;
use pharmakos_client_gdext::view::{AgeStep, Page, decode_page_text};

/// The gateway's pages (`crates/gateway/tests/heard.rs`, `the_view_heard_golden`): a Push's, the
/// next Lull's and the next Push's.
fn pages() -> Vec<Page> {
    include_str!("../../../godot/fixtures/view_heard.jsonl")
        .lines()
        .map(|line| decode_page_text(line).expect("the gateway's page"))
        .collect()
}

/// The most rows a listing may tell are what a seat and its commander can hold, and the words
/// "in the last ten seconds" the silence that ends a noise, by the rules table.
#[test]
fn the_cap_and_the_ten_seconds_are_the_rules_tables() {
    let rules = table_from_json(include_str!("../../../rules/rules.v1.json")).expect("canonical");
    let sensing = rules.sensing.expect("the sensing rows");
    let rooms = |room: u32| usize::try_from(room).expect("a small number");
    let (unit, seat) = (rooms(sensing.unit_ear_room), rooms(sensing.seat_ear_room));
    assert_eq!(MOST_TOLD, seat + unit);
    assert_eq!(MOST_UNREPORTED, unit * 1_000);
    assert_eq!(sensing.gunfire_silence_ms, 10_000);
}

/// The gateway's pages as the client reads them, and each patch drawn whole.
#[test]
fn the_gateways_patches_are_read_and_drawn() {
    let pages = pages();
    let told: Vec<Vec<_>> = pages
        .iter()
        .map(|page| {
            let squares = |row: &pharmakos_client_gdext::heard::HeardPatch| {
                row.patch.covers().filter(|held| *held).count()
            };
            (page.heard.iter())
                .map(|row| {
                    (
                        row.strength,
                        row.step,
                        row.now,
                        row.unreported,
                        squares(row),
                    )
                })
                .collect()
        })
        .collect();
    let (fresh, old) = (AgeStep::Fresh, AgeStep::AMinute);
    let (faint, clear) = (Strength::Faint, Strength::Clear);
    assert_eq!(
        told,
        [
            vec![
                (clear, fresh, true, true, 4),
                (clear, fresh, true, false, 6),
                (faint, fresh, false, false, 4),
                (faint, fresh, false, false, 13),
            ],
            vec![
                (clear, fresh, false, false, 6),
                (faint, old, false, false, 4),
                (faint, old, false, false, 13),
            ],
            vec![
                (faint, fresh, true, false, 4),
                (faint, fresh, true, false, 13),
                (clear, fresh, false, true, 4),
                (clear, fresh, false, false, 6),
                (faint, old, false, false, 13),
            ],
        ]
    );
    for page in &pages {
        for unreported in [false, true] {
            let looks = wash(&page.heard, unreported);
            for (square, look) in looks.iter().enumerate() {
                let held = page.heard.iter().any(|row| {
                    row.unreported == unreported && row.patch.covers().nth(square) == Some(true)
                });
                assert_eq!(*look != 0, held, "square {square}");
            }
        }
    }
}
