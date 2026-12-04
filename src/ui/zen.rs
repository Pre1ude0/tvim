use tinsel::app::{Frame, Rect};
use tinsel::{bold, paint, palette};

use super::{Colors, Drawn, input, mouse, preview_window, text_area};
use crate::editor::{Editor, Mode};
use crate::keys::show;

const WIDTH: usize = 90;
// the most stars the focus timer shows
const MOST_STARS: usize = 30;

pub(super) fn draw(e: &Editor, frame: &mut Frame, c: &Colors) -> Drawn {
    let area = frame.area();
    frame.tint(area, c.app);
    let foot = usize::from(area.height >= 3);
    let head = usize::from(area.height >= 12);
    let width = (WIDTH + 1).min(area.width);
    let x = area.x + (area.width - width) / 2;
    let text = Rect::new(
        e.anim.column_x(x, frame.time()),
        area.y + head,
        width,
        area.height.saturating_sub(head + foot),
    );
    // only the focused window shows, so the whole column is its
    mouse::window(e.focus, text);
    let body = if e.preview_focused() {
        preview_window(e, e.focus, frame, text, c, true)
    } else {
        text_area(e, frame, text, c, true, false)
    };
    if head == 1 {
        focus_stars(e, frame, Rect::new(x, area.y, width - 1, 1));
    }
    // wake when the timer ends, even if there's no room for the stars
    if let Some((timer, _)) = e.focus_timer() {
        let left = timer.remaining_at(frame.time());
        if left > 0.0 {
            frame.redraw_at(frame.time() + left);
        }
    }
    let panes = Rect::new(area.x, area.y, area.width, area.height - foot);
    let fits = panes.height >= 6 && panes.width >= 30;
    let typing_at = if foot == 1 {
        bottom_line(e, frame, Rect::new(x, area.y + area.height - 1, width - 1, 1), !fits)
    } else {
        None
    };
    Drawn {
        body,
        text,
        panes,
        typing_at,
    }
}

fn bottom_line(e: &Editor, frame: &mut Frame, row: Rect, command_here: bool) -> Option<(usize, usize)> {
    let mode = e.mode();
    if mode == Mode::Search || mode == Mode::Command && command_here {
        let cmd = e.cmdline();
        let label = format!("{} ", paint(palette::ROSE, &cmd.prompt.to_string()));
        return Some(input(frame, row, &label, &cmd.text, cmd.cursor, None));
    }
    if let Some(m) = e.message().filter(|_| mode != Mode::Command) {
        let color = if m.error { palette::RED } else { palette::MUTED };
        frame.print(row, 0, &paint(color, &m.text));
    }
    let mut right: String = e.pending().iter().map(|k| show(*k)).collect();
    if let Some(r) = e.recording() {
        right = format!("● @{r} {right}");
    }
    let w = tinsel::text::width(&right);
    if w > 0 && w + 2 < row.width {
        let shown = paint(palette::MUTED, right.trim_end());
        frame.print(Rect::new(row.x + row.width - w, row.y, w, 1), 0, &shown);
    }
    None
}

/// The focus timer as a row of stars, one a minute up to thirty, that light up as time
/// passes, with the time left on the right.
fn focus_stars(e: &Editor, frame: &mut Frame, row: Rect) {
    let Some((timer, minutes)) = e.focus_timer() else {
        return;
    };
    let now = frame.time();
    let length = minutes * 60.0;
    let left = timer.remaining_at(now);
    let n = (minutes.round() as usize)
        .clamp(1, MOST_STARS)
        .min(row.width.saturating_sub(12) / 2);
    if n == 0 {
        return;
    }
    let per = length / n as f64;
    let lit = (((length - left) / per).floor() as usize).min(n);
    let stars: String = (0..n)
        .map(|i| {
            if i < lit {
                paint(palette::ROSE, "✦ ")
            } else {
                paint(palette::LINE, "✧ ")
            }
        })
        .collect();
    frame.print(row, 0, stars.trim_end());
    let said = if left <= 0.0 {
        bold(&paint(palette::SAGE, "done ✦"))
    } else if left < 60.0 {
        paint(palette::MUTED, &format!("{}s left", left.ceil()))
    } else {
        paint(palette::MUTED, &format!("{}m left", (left / 60.0).ceil()))
    };
    frame.print_right(row, 0, &said);
    if left > 0.0 {
        // redraw at the next star, the next change in the time left, or the end
        let next_star = per - (length - left) % per;
        let next_said = if left < 60.0 {
            left.fract().max(0.05)
        } else {
            left % 60.0
        };
        frame.redraw_at(now + next_star.min(next_said).min(left).max(0.05));
    }
}
