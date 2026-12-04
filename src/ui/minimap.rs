//! The minimap: the file's shape down the right of a window, in braille. Each line is a row
//! of dots with a blank row under it, each word a dash, and the lines in view sit on a band.
//! Long files scroll through it as the window does.

use std::ops::Range;

use tinsel::app::{Canvas, Frame, Rect};
use tinsel::{mix, palette};

use super::{Colors, mode_color, mouse};
use crate::editor::{Editor, View};
use crate::text::vcol;

// cells across, and the gap left of it
pub(super) const WIDTH: usize = 10;
const GAP: usize = 1;
// characters of a line one dot stands for
const CHARS_PER_DOT: usize = 4;
// lines a row of cells shows, each a row of dots with a blank one under it
pub(super) const LINES_PER_ROW: usize = 2;

/// The window's `area` cut into where its text goes and where its minimap goes, if it's on
/// and the window is wide enough to spare the room.
pub(super) fn carve(e: &Editor, area: Rect) -> (Rect, Option<Rect>) {
    if !e.options.minimap || area.width < 60 || area.height < 4 {
        return (area, None);
    }
    let (map, rest) = area.split_right(WIDTH + GAP);
    (rest, Some(map.split_right(WIDTH).0))
}

/// The map's rows the lines `top` to `top + view_rows` fall in, when the map starts at line
/// `first` and is `height` rows tall.
fn band(first: usize, top: usize, view_rows: usize, height: usize) -> Range<usize> {
    let from = top.saturating_sub(first) / LINES_PER_ROW;
    let to = (top + view_rows.max(1) - 1).saturating_sub(first) / LINES_PER_ROW + 1;
    from.min(height)..to.min(height)
}

/// The first line the map shows: the top while the file fits, else as far through the file
/// as the window is, so the lines in view stay on it.
fn first_line(lines: usize, rows: usize, top: usize, view_rows: usize) -> usize {
    if lines <= rows {
        return 0;
    }
    let travel = lines.saturating_sub(view_rows).max(1);
    ((lines - rows) * top.min(travel) / travel).min(lines - rows)
}

pub(super) fn draw(e: &Editor, v: &View, frame: &mut Frame, map: Rect, view_rows: usize, c: &Colors) {
    let buf = v.text.buf;
    let rows = map.height * LINES_PER_ROW;
    let cols = map.width * 2;
    let first = first_line(buf.len(), rows, v.top, view_rows);
    mouse::minimap(v.id, map, first);
    let ts = e.options.tab_stop;
    let quiet = mix(palette::LINE, c.app, 0.2);
    let lit = palette::SOFT;
    let shown = v.top..v.top + view_rows;
    // a cell holds two lines but one colour, so both are lit if either is in view
    let lit_cell = |r: usize| {
        let pair = first + r - r % LINES_PER_ROW;
        (pair..pair + LINES_PER_ROW).any(|row| shown.contains(&row))
    };
    let mut canvas = Canvas::new()
        .x_bounds(0.0, cols as f64)
        .y_bounds(0.0, (map.height * 4) as f64);
    for (r, row) in (first..buf.len().min(first + rows)).enumerate() {
        let color = if lit_cell(r) { lit } else { quiet };
        let y = (map.height * 4 - 1 - r * 2) as f64 + 0.5;
        let line = buf.line(row);
        let mut start = None;
        for (i, ch) in line.chars().chain([' ']).enumerate() {
            match (ch.is_whitespace(), start) {
                (false, None) => start = Some(i),
                (true, Some(s)) => {
                    let from = vcol(line, s, ts) / CHARS_PER_DOT;
                    let to = (vcol(line, i, ts).saturating_sub(1)) / CHARS_PER_DOT;
                    if from >= cols {
                        break;
                    }
                    let to = to.min(cols - 1);
                    canvas = canvas.line((from as f64 + 0.5, y), (to as f64 + 0.5, y), color);
                    start = None;
                }
                _ => {}
            }
        }
    }
    // the band behind the part in view, in the mode's colour while the window has the keys
    let tone = if v.focused { mode_color(e.mode()) } else { palette::LINE };
    let rows = band(first, v.top, view_rows, map.height);
    frame.render(map, canvas);
    frame.tint(
        Rect::new(map.x, map.y + rows.start, map.width, rows.len()),
        mix(c.app, tone, 0.16),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_file_scrolls_through_the_map_as_the_window_does() {
        assert_eq!(first_line(50, 80, 10, 20), 0, "it fits");
        assert_eq!(first_line(1000, 80, 0, 20), 0);
        assert_eq!(first_line(1000, 80, 980, 20), 920, "at the end, the end");
        assert_eq!(first_line(1000, 80, 490, 20), 460, "halfway, halfway");
    }

    #[test]
    fn the_band_covers_the_rows_of_the_lines_in_view() {
        assert_eq!(band(0, 0, 20, 40), 0..10, "two lines to a row");
        assert_eq!(band(0, 3, 20, 40), 1..12, "a row half in view is in the band");
        assert_eq!(band(460, 490, 20, 40), 15..25);
        assert_eq!(band(0, 70, 20, 40), 35..40, "kept to the map");
    }
}
