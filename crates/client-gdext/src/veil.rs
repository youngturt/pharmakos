// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The veil over ground never seen (M7's `sense4-ground`; `docs/design/fog-brief.md`, part 1):
//! how much of each of the map's cells it covers, and the picture of that the vista lays over the
//! map. Which cells the seat has seen is the gateway's word ([`SeenCells`]); here a cell that
//! changed only eases to its new state, on the clock the changed ground fades by ([`Fades`]).

use crate::fade::Fades;
use crate::view::SeenCells;

/// One cell: whether it is seen, as last sent, and how much of it is veiled, 0 to 1, now and when
/// it last changed.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Cell {
    seen: bool,
    from: f32,
    drawn: f32,
}

/// How much of a cell is veiled once its fade is over.
const fn veiled(seen: bool) -> f32 {
    if seen { 0.0 } else { 1.0 }
}

/// The veil over one map. Empty until the first cells of a match are sent.
#[derive(Clone, Debug, Default)]
pub struct Veil {
    width: usize,
    cells: Vec<Cell>,
    fades: Fades,
    changed: bool,
    first: bool,
}

/// The veil as a picture, a pixel a cell, with a border one cell wide that repeats the map's edge,
/// so a filtered edge of the map is as veiled as its cells are.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Picture {
    /// Pixels along x, the border's two included; 0 when there is no veil to draw.
    pub across: usize,
    /// Pixels along y, likewise.
    pub down: usize,
    /// Two bytes a pixel, white and how much of it is veiled, row by row from the lowest y.
    pub pixels: Vec<u8>,
    /// Whether these are a match's first cells, whose map the vista has laid no motes over yet.
    pub first: bool,
}

impl Veil {
    /// Takes the cells of a page. A match's first are drawn as they are; after them, one that
    /// changed fades from what is drawn of it now.
    pub fn take(&mut self, sent: &SeenCells) {
        if self.width != sent.width() || self.cells.len() != sent.seen().len() {
            *self = Self {
                width: sent.width(),
                cells: sent
                    .seen()
                    .iter()
                    .map(|seen| Cell {
                        seen: *seen,
                        from: veiled(*seen),
                        drawn: veiled(*seen),
                    })
                    .collect(),
                fades: Fades::default(),
                changed: true,
                first: true,
            };
            return;
        }
        for (index, (cell, seen)) in self.cells.iter_mut().zip(sent.seen()).enumerate() {
            if cell.seen != *seen {
                cell.seen = *seen;
                cell.from = cell.drawn;
                self.fades.begin(index);
            }
        }
    }

    /// Moves every fade on by `delta` seconds, an infinite one to its end, and returns how many
    /// go on.
    pub fn advance(&mut self, delta: f32) -> usize {
        for (index, share) in self.fades.advance(delta) {
            if let Some(cell) = self.cells.get_mut(index) {
                cell.drawn = cell.from + (veiled(cell.seen) - cell.from) * share;
                self.changed = true;
            }
        }
        self.fades.count()
    }

    /// A new match begins: nothing is veiled until its first cells are sent.
    pub fn match_begun(&mut self) {
        *self = Self {
            changed: true,
            ..Self::default()
        };
    }

    /// The veil's picture, where it changed since the last one was taken.
    pub fn picture(&mut self) -> Option<Picture> {
        if !std::mem::take(&mut self.changed) {
            return None;
        }
        if self.width == 0 {
            return Some(Picture::default());
        }
        let rows: Vec<&[Cell]> = bordered(self.cells.chunks(self.width)).collect();
        let pixels = rows
            .iter()
            .flat_map(|row| bordered(row.iter()))
            .flat_map(|cell| [u8::MAX, (cell.drawn * 255.0).round() as u8])
            .collect();
        Some(Picture {
            across: self.width + 2,
            down: rows.len(),
            pixels,
            first: std::mem::take(&mut self.first),
        })
    }
}

/// `items` with the first and the last said twice.
fn bordered<T: Clone>(
    items: impl DoubleEndedIterator<Item = T> + Clone,
) -> impl Iterator<Item = T> {
    let first = items.clone().next();
    let last = items.clone().next_back();
    first.into_iter().chain(items).chain(last)
}

#[cfg(test)]
mod tests {
    use super::{Picture, Veil};
    use crate::fade::CROSS_FADE;
    use crate::view::SeenCells;

    /// The cells of a map two cells wide.
    fn cells(seen: &[u8]) -> SeenCells {
        SeenCells::of_wire(2, seen).expect("a map's cells")
    }

    /// How veiled each cell is in `picture`, the border left out.
    fn inside(picture: &Picture) -> Vec<u8> {
        let row = picture.across * 2;
        let mut out = Vec::new();
        for line in 1..picture.down - 1 {
            for cell in 1..picture.across - 1 {
                out.extend(picture.pixels.get(line * row + cell * 2 + 1));
            }
        }
        out
    }

    /// A match's first cells are drawn at once, and the picture's border repeats the map's edge.
    #[test]
    fn the_first_cells_of_a_match_are_drawn_as_sent() {
        let mut veil = Veil::default();
        assert_eq!(veil.picture(), None, "nothing sent, nothing to draw");
        veil.take(&cells(&[1, 0, 0, 0]));
        assert_eq!(veil.advance(0.0), 0, "no fade");
        let picture = veil.picture().expect("a picture");
        assert_eq!((picture.across, picture.down, picture.first), (4, 4, true));
        let shares: Vec<u8> = picture.pixels.iter().skip(1).step_by(2).copied().collect();
        assert_eq!(
            shares,
            [
                0, 0, 255, 255, //
                0, 0, 255, 255, //
                255, 255, 255, 255, //
                255, 255, 255, 255,
            ]
        );
        assert!(picture.pixels.iter().step_by(2).all(|white| *white == 255));
        assert_eq!(veil.picture(), None, "and it is handed over once");
    }

    /// A cell newly seen clears over the fade's time, one that goes out of sight again comes back
    /// from where it had got to, and the same cells sent again begin nothing.
    #[test]
    fn a_cell_that_changes_fades_from_what_is_drawn() {
        let mut veil = Veil::default();
        veil.take(&cells(&[0, 0]));
        assert!(veil.picture().expect("the first").first);
        veil.take(&cells(&[1, 0]));
        assert_eq!(veil.advance(CROSS_FADE * 0.25), 1);
        veil.take(&cells(&[1, 0]));
        assert_eq!(veil.advance(CROSS_FADE * 0.25), 1);
        let picture = veil.picture().expect("half clear");
        assert_eq!(inside(&picture), [128, 255]);
        assert!(!picture.first, "laid once a match");
        veil.take(&cells(&[0, 0]));
        assert_eq!(veil.advance(CROSS_FADE * 0.5), 1);
        assert_eq!(inside(&veil.picture().expect("half back")), [191, 255]);
        assert_eq!(veil.advance(f32::INFINITY), 0);
        assert_eq!(inside(&veil.picture().expect("whole again")), [255, 255]);
        assert_eq!(veil.advance(1.0), 0);
        assert_eq!(veil.picture(), None, "and nothing moves after it");
    }

    /// A new match has no veil until its own cells are sent, and those begin no fade.
    #[test]
    fn a_new_match_forgets_the_last_ones_veil() {
        let mut veil = Veil::default();
        veil.take(&cells(&[1, 0]));
        veil.take(&cells(&[1, 1]));
        veil.match_begun();
        assert_eq!(veil.advance(0.1), 0);
        assert_eq!(veil.picture(), Some(Picture::default()));
        veil.take(&cells(&[0, 0]));
        assert_eq!(veil.advance(0.1), 0);
        assert_eq!(inside(&veil.picture().expect("a picture")), [255, 255]);
    }
}
