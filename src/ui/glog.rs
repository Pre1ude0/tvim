//! :Glog drawn: a year of days along the top, each tinted by how many commits touched the
//! file that day, the commits under it, and what the chosen one changed beside them.

use tinsel::app::{Frame, Modal, Panel, Rect};
use tinsel::style::sample;
use tinsel::{bold, mix, paint, palette};

use super::gitmenu::{diff_line, mark_row};
use super::{Colors, mouse};
use crate::glog::{Glog, date_of, month_of};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
// a year of weeks, at most
const WEEKS: usize = 53;
// the labels left of the days, and the rows the strip takes with the months over it
const LABELS: usize = 4;
const STRIP: usize = 8;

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
    // the year, when there's room for it and the commits under it
    let strip = inner.height >= STRIP + 8;
    let mut y = inner.y;
    if strip {
        year(g, frame, Rect::new(inner.x, y, inner.width, STRIP), c);
        y += STRIP;
        frame.print(
            Rect::new(inner.x, y, inner.width, 1),
            0,
            &paint(palette::MUTED, &chosen_day(g)),
        );
        y += 1;
    }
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

/// The first day of the week (a Monday) shown in the strip's first column, and how many
/// weeks it shows, so the last column is this week.
fn weeks(today: i64, room: usize) -> (i64, usize) {
    let weeks = room.clamp(1, WEEKS);
    let monday = today - (today + 3).rem_euclid(7);
    (monday - (weeks as i64 - 1) * 7, weeks)
}

fn year(g: &Glog, frame: &mut Frame, area: Rect, c: &Colors) {
    let today = g.today();
    // two columns a week where there's room, so the squares have gaps like a calendar's
    let room = area.width.saturating_sub(LABELS);
    let step = if room >= WEEKS * 2 { 2 } else { 1 };
    let (first, weeks) = weeks(today, room / step);
    let counts = g.days();
    let most = (0..weeks as i64 * 7)
        .filter_map(|d| counts.get(&(first + d)))
        .copied()
        .max()
        .unwrap_or(0);
    let chosen = g.commits().get(g.selected()).map(|c| c.day);
    let x0 = area.x + LABELS;
    // the months over the weeks they start in
    let mut free = x0;
    for w in 0..weeks {
        let start = first + w as i64 * 7;
        let starts_month = w == 0 || month_of(start) != month_of(start - 7);
        let x = x0 + w * step;
        if starts_month && x >= free && x + 3 <= area.x + area.width {
            let name = MONTHS[month_of(start) as usize - 1];
            frame.print(Rect::new(x, area.y, 3, 1), 0, &paint(palette::MUTED, name));
            free = x + 4;
        }
    }
    for (r, label) in [(0, "Mon"), (2, "Wed"), (4, "Fri")] {
        frame.print(Rect::new(area.x, area.y + 1 + r, 3, 1), 0, &paint(palette::LINE, label));
    }
    for w in 0..weeks {
        for r in 0..7 {
            let day = first + (w * 7 + r) as i64;
            if day > today {
                continue;
            }
            let n = counts.get(&day).copied().unwrap_or(0);
            let cell = Rect::new(x0 + w * step, area.y + 1 + r, 1, 1);
            frame.print(cell, 0, &square(n, most, chosen == Some(day), c));
            mouse::glog_day(day, cell);
        }
    }
}

// a day's square: quiet with no commits, then berry to rose to bright with more, and the
// chosen commit's day a diamond
fn square(n: usize, most: usize, chosen: bool, c: &Colors) -> String {
    if chosen {
        return bold(&paint(palette::SHINE, "◆"));
    }
    if n == 0 {
        return paint(mix(c.bar, palette::LINE, 0.6), "▪");
    }
    let t = if most <= 1 {
        1.0
    } else {
        (n - 1) as f32 / (most - 1) as f32
    };
    paint(sample(&[palette::BERRY, palette::ROSE, palette::SHINE], t), "■")
}

// the chosen commit's day, and how many commits were made on it
fn chosen_day(g: &Glog) -> String {
    let Some(commit) = g.commits().get(g.selected()) else {
        return String::new();
    };
    let n = g.days().get(&commit.day).copied().unwrap_or(0);
    let date = date_said(commit.day);
    match n {
        1 => format!("{date} · 1 commit"),
        n => format!("{date} · {n} commits"),
    }
}

// day `day` as 4 Dec 2026
fn date_said(day: i64) -> String {
    let d = date_of(day);
    format!("{} {} {}", d.day(), MONTHS[usize::from(d.month()) - 1], d.year())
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
        mouse::glog_row(i, row);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_week_shown_is_this_one() {
        // 2026-12-04 was a Friday, so its week began on Monday the 30th of November
        let today = crate::glog::day_of("2026-12-04").unwrap();
        let (first, weeks) = weeks(today, 53);
        assert_eq!(weeks, 53);
        assert_eq!(first + 52 * 7, crate::glog::day_of("2026-11-30").unwrap());
        assert_eq!((first + 3).rem_euclid(7), 0, "a Monday");
    }

    #[test]
    fn days_are_said_as_dates() {
        assert_eq!(date_said(crate::glog::day_of("2026-12-04").unwrap()), "4 Dec 2026");
        assert_eq!(date_said(crate::glog::day_of("2024-02-29").unwrap()), "29 Feb 2024");
        assert_eq!(date_said(crate::glog::day_of("2000-01-01").unwrap()), "1 Jan 2000");
    }
}
