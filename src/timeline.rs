//! Layout for roadmaps: time runs left to right. Each milestone is a column, followed by an open
//! area for tickets without a milestone; each epic is a row. Planned tickets are stacked in their
//! row × column cell; the others float in their row, by default in the open area.

use egui::{Pos2, Vec2, pos2, vec2};

use crate::layout::remove_overlaps;

pub const TICKET_W: f32 = 200.0;
pub const COL_W: f32 = 240.0;
pub const ROW_HEADER_H: f32 = 30.0;
pub const SUMMARY_H: f32 = 40.0;
const GAP: f32 = 10.0;
const ROW_GAP: f32 = 20.0;
const ROW_PAD: f32 = 16.0;
const MIN_ROW_H: f32 = 70.0;

pub struct Input<'a> {
    /// Per entity.
    pub sizes: &'a [Vec2],
    /// Per entity: the milestone of a planned ticket; `None` floats.
    pub column: &'a [Option<usize>],
    /// Entity indices per row, rows in order.
    pub rows: &'a [Vec<usize>],
    /// Per row.
    pub collapsed: &'a [bool],
    /// Per entity: where a floating ticket was put (center: x absolute, y from its row's top).
    pub saved: &'a [Option<Pos2>],
    pub milestones: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    /// Left edge of each milestone column, then of the open area.
    pub columns: Vec<f32>,
    pub width: f32,
    /// Top and bottom of each row.
    pub rows: Vec<(f32, f32)>,
    /// Per entity, absolute.
    pub centers: Vec<Pos2>,
}

pub fn layout(input: &Input) -> Layout {
    let open = input.milestones as f32 * COL_W;
    let mut columns: Vec<f32> = (0..input.milestones).map(|i| i as f32 * COL_W).collect();
    columns.push(open);
    let mut centers = vec![Pos2::ZERO; input.sizes.len()];
    let mut rows = Vec::with_capacity(input.rows.len());
    let mut right = open + 2.0 * COL_W;
    let mut y0 = 0.0;
    for (r, members) in input.rows.iter().enumerate() {
        if input.collapsed.get(r).copied().unwrap_or(false) {
            let cy = y0 + SUMMARY_H * 0.5;
            for &e in members {
                let x = match input.column[e] {
                    Some(c) => columns[c] + COL_W * 0.5,
                    None => open + COL_W * 0.5,
                };
                centers[e] = pos2(x, cy);
            }
            rows.push((y0, y0 + SUMMARY_H));
            y0 += SUMMARY_H + ROW_GAP;
            continue;
        }
        let top = y0 + ROW_HEADER_H;
        // Planned: stacked in their cell.
        let mut stack = vec![top + GAP; input.milestones];
        for &e in members {
            if let Some(c) = input.column[e] {
                let h = input.sizes[e].y;
                centers[e] = pos2(columns[c] + COL_W * 0.5, stack[c] + h * 0.5);
                stack[c] += h + GAP;
            }
        }
        // Floating: saved positions, else two per line in the open area.
        let (mut slot, mut line_y, mut line_h) = (0, top + GAP, 0.0f32);
        for &e in members.iter().filter(|&&e| input.column[e].is_none()) {
            let size = input.sizes[e];
            centers[e] = match input.saved[e] {
                // Never above the row's header.
                Some(p) => pos2(p.x, (y0 + p.y).max(top + size.y * 0.5)),
                None => {
                    let x = open + GAP + (slot % 2) as f32 * (TICKET_W + 2.0 * GAP) + size.x * 0.5;
                    let c = pos2(x, line_y + size.y * 0.5);
                    line_h = line_h.max(size.y);
                    slot += 1;
                    if slot % 2 == 0 {
                        line_y += line_h + GAP;
                        line_h = 0.0;
                    }
                    c
                }
            };
        }
        // Floating tickets make room around the planned ones (which stay put) and each other.
        let mut pos: Vec<Pos2> = members.iter().map(|&e| centers[e]).collect();
        let mut sizes: Vec<Vec2> = members.iter().map(|&e| input.sizes[e]).collect();
        let mut pinned: Vec<bool> = members.iter().map(|&e| input.column[e].is_some()).collect();
        // The row's header is an obstacle too, so nothing is pushed up over the epic's title.
        pos.push(pos2(0.0, y0 + (ROW_HEADER_H - GAP) * 0.5));
        sizes.push(vec2(1.0e7, ROW_HEADER_H - GAP));
        pinned.push(true);
        remove_overlaps(&mut pos, &sizes, &pinned, GAP);
        pos.pop();
        sizes.pop();
        let mut bottom = top + MIN_ROW_H - ROW_HEADER_H;
        for (k, &e) in members.iter().enumerate() {
            centers[e] = pos[k];
            bottom = bottom.max(pos[k].y + sizes[k].y * 0.5);
            right = right.max(pos[k].x + sizes[k].x * 0.5 + GAP);
        }
        let y1 = bottom + ROW_PAD;
        rows.push((y0, y1));
        y0 = y1 + ROW_GAP;
    }
    Layout { columns, width: right, rows, centers }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Rect;

    fn input<'a>(sizes: &'a [Vec2], column: &'a [Option<usize>], rows: &'a [Vec<usize>], collapsed: &'a [bool], saved: &'a [Option<Pos2>], milestones: usize) -> Input<'a> {
        Input { sizes, column, rows, collapsed, saved, milestones }
    }

    #[test]
    fn planned_tickets_sit_in_their_cell_and_floating_ones_in_the_open_area() {
        let sizes = vec![vec2(TICKET_W, 60.0); 4];
        let column = [Some(0), Some(1), None, Some(1)];
        let rows = vec![vec![0, 1, 2], vec![3]];
        let l = layout(&input(&sizes, &column, &rows, &[false, false], &[None; 4], 2));
        assert_eq!(l.columns.len(), 3, "two milestones + open area");
        let in_col = |e: usize, c: usize| l.centers[e].x > l.columns[c] && l.centers[e].x < l.columns[c] + COL_W;
        assert!(in_col(0, 0) && in_col(1, 1) && in_col(3, 1));
        assert!(l.centers[2].x > l.columns[2], "floating ticket in the open area");
        let in_row = |e: usize, r: usize| l.centers[e].y > l.rows[r].0 && l.centers[e].y < l.rows[r].1;
        assert!(in_row(0, 0) && in_row(2, 0) && in_row(3, 1));
        assert!(l.rows[0].1 <= l.rows[1].0, "rows stack top to bottom");
    }

    #[test]
    fn stacked_cells_and_floating_tickets_do_not_overlap() {
        let sizes = vec![vec2(TICKET_W, 60.0); 6];
        let column = [Some(0), Some(0), Some(0), None, None, None];
        let rows = vec![vec![0, 1, 2, 3, 4, 5]];
        let l = layout(&input(&sizes, &column, &rows, &[false], &[None; 6], 1));
        let r: Vec<Rect> = (0..6).map(|e| Rect::from_center_size(l.centers[e], sizes[e])).collect();
        for a in 0..6 {
            for b in a + 1..6 {
                assert!(!r[a].intersects(r[b]), "{a} {b}");
            }
        }
    }

    #[test]
    fn saved_positions_apply_to_floating_tickets_only() {
        let sizes = vec![vec2(TICKET_W, 60.0); 2];
        let column = [Some(0), None];
        let saved = [Some(pos2(-500.0, -500.0)), Some(pos2(900.0, 80.0))];
        let l = layout(&input(&sizes, &column, &[vec![0, 1]], &[false], &saved, 1));
        assert!(l.centers[0].x > l.columns[0], "planned tickets ignore saved positions");
        assert_eq!(l.centers[1], pos2(900.0, 80.0));
        // A saved position over the row's header is moved below it.
        let saved = [None, Some(pos2(900.0, 5.0))];
        let l = layout(&input(&sizes, &column, &[vec![0, 1]], &[false], &saved, 1));
        assert!(l.centers[1].y - 30.0 >= ROW_HEADER_H - 0.5, "{:?}", l.centers[1]);
    }

    #[test]
    fn no_milestones_means_only_the_open_area() {
        let sizes = vec![vec2(TICKET_W, 60.0); 3];
        let l = layout(&input(&sizes, &[None, None, None], &[vec![0, 1, 2]], &[false], &[None; 3], 0));
        assert_eq!(l.columns.len(), 1);
        assert!((0..3).all(|e| l.centers[e].x > l.columns[0]));
    }

    #[test]
    fn collapsed_rows_are_summary_height() {
        let sizes = vec![vec2(TICKET_W, 60.0); 2];
        let l = layout(&input(&sizes, &[Some(0), Some(0)], &[vec![0], vec![1]], &[true, false], &[None; 2], 1));
        assert_eq!(l.rows[0].1 - l.rows[0].0, SUMMARY_H);
    }
}
