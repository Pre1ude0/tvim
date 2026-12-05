//! :Glog drawn: the commits, and what the chosen one changed beside them.

use tinsel::app::{Frame, Modal, Panel, Rect};
use tinsel::{bold, paint, palette};

use super::Colors;
use super::gitmenu::{diff_line, mark_row};
use crate::glog::Glog;

pub(super) fn draw(g: &Glog, frame: &mut Frame, c: &Colors) {
    let area = frame.area();
    if area.width < 30 || area.height < 10 {
        return;
    }
    let width = area.width.saturating_sub(6).clamp(24, 132);
    let height = area.height.saturating_sub(4).clamp(8, 40);
    let rect = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 3,
        width,
        height,
    );
    let status = match (g.loaded(), g.commits().len()) {
        (false, _) => "reading…".to_string(),
        (true, 1) => "1 commit".to_string(),
        (true, n) => format!("{n} commits"),
    };
    let panel = Panel::new(format!("history of {}", g.name()))
        .status(status)
        .focused(true);
    let inner = frame.modal(&Modal::new(panel).at(rect).background(c.bar));
    if inner.height < 6 || inner.width < 20 {
        return;
    }
    let y = inner.y;
    let body = Rect::new(
        inner.x,
        y + 1,
        inner.width,
        (inner.y + inner.height).saturating_sub(y + 2),
    );
    frame.hline(inner.x, y, inner.width, palette::LINE);
    let list_width = (inner.width * 9 / 20).clamp(24, 64).min(inner.width);
    frame.vline(inner.x + list_width, y, body.height + 1, palette::LINE);
    let list = Rect::new(body.x, body.y, list_width, body.height);
    let pane = Rect::new(
        inner.x + list_width + 2,
        body.y,
        inner.width.saturating_sub(list_width + 2),
        body.height,
    );
    commits(g, frame, list, c);
    changes(g, frame, pane);
    hints(g, frame, Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1));
}

fn commits(g: &Glog, frame: &mut Frame, list: Rect, c: &Colors) {
    let all = g.commits();
    if all.is_empty() {
        let note = if g.loaded() {
            "  no commits touch it yet"
        } else {
            "  reading…"
        };
        frame.print(list, 0, &paint(palette::MUTED, note));
        return;
    }
    let top = (g.selected() + 1).saturating_sub(list.height);
    for (i, commit) in all.iter().enumerate().skip(top).take(list.height) {
        let row = Rect::new(list.x, list.y + i - top, list.width, 1);
        if i == g.selected() {
            mark_row(frame, row, c);
        }
        let who = format!("{} · {}", commit.author, commit.ago);
        let room = list.width.saturating_sub(tinsel::text::width(&who) + 2);
        let subject_room = room.saturating_sub(commit.id.len() + 3);
        let subject = tinsel::text::truncate(&commit.subject, subject_room);
        frame.print(
            row,
            0,
            &format!(
                "  {} {}",
                paint(palette::AMBER, &commit.id),
                paint(palette::TEXT, &subject)
            ),
        );
        if room > commit.id.len() + 12 {
            frame.print_right(
                Rect::new(row.x, row.y, row.width - 1, 1),
                0,
                &paint(palette::MUTED, &who),
            );
        }
    }
}

fn changes(g: &Glog, frame: &mut Frame, pane: Rect) {
    if pane.width < 4 || pane.height == 0 {
        return;
    }
    let Some((lines, scroll)) = g.peek() else {
        if !g.commits().is_empty() {
            frame.print(pane, 0, &paint(palette::MUTED, "reading…"));
        }
        return;
    };
    let from = scroll.min(lines.len().saturating_sub(1));
    for (i, l) in lines.iter().skip(from).take(pane.height).enumerate() {
        frame.print(pane, i, &diff_line(l));
    }
}

fn hints(g: &Glog, frame: &mut Frame, row: Rect) {
    let mut keys = vec![("j/k", "commit"), ("h/l", "day"), ("J/K", "scroll")];
    if !g.whole_repo() {
        keys.push(("⏎", "compare"));
    }
    keys.push(("q", "close"));
    let mut line = String::new();
    let mut used = 0;
    for (k, d) in keys {
        let w = tinsel::text::width(k) + 1 + tinsel::text::width(d) + 2;
        if used + w > row.width {
            break;
        }
        line.push_str(&format!(
            "{} {}  ",
            bold(&paint(palette::ROSE, k)),
            paint(palette::MUTED, d)
        ));
        used += w;
    }
    frame.print(row, 0, &line);
}
