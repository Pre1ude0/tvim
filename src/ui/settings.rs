//! :options drawn: the options in their groups, each with what it does, and on the way out
//! the question of whether to keep the changes.

use tinsel::app::{Checkbox, Frame, Modal, Panel, Rect};
use tinsel::{bold, paint, palette};

use super::gitmenu::mark_row;
use super::{Colors, mouse};
use crate::editor::Editor;
use crate::settings::{Kind, SETTINGS, Settings, changes, number_of};
use crate::suggest::OPTIONS;

// where the descriptions start, past the switch and the longest name
const NAME: usize = 18;

enum Line {
    Group(&'static str),
    Setting(usize),
}

// the groups' names over their settings
fn lines() -> Vec<Line> {
    let mut out = Vec::new();
    for (i, s) in SETTINGS.iter().enumerate() {
        if i == 0 || SETTINGS[i - 1].group != s.group {
            out.push(Line::Group(s.group));
        }
        out.push(Line::Setting(i));
    }
    out
}

pub(super) fn draw(e: &Editor, s: &Settings, frame: &mut Frame, c: &Colors) {
    let area = frame.area();
    if area.width < 40 || area.height < 10 {
        return;
    }
    let width = area.width.saturating_sub(8).clamp(40, 84);
    let height = area.height.saturating_sub(4).clamp(10, 44);
    let rect = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 3,
        width,
        height,
    );
    let changed = changes(&s.before, &e.options);
    let status = match changed.len() {
        0 => String::new(),
        n => format!("{n} changed"),
    };
    let panel = Panel::new("options").status(status).focused(true);
    let inner = frame.modal(&Modal::new(panel).at(rect).background(c.bar));
    if inner.height < 4 {
        return;
    }
    let foot = if s.asking() { 3 } else { 1 };
    let list = Rect::new(inner.x, inner.y, inner.width, inner.height.saturating_sub(foot + 1));
    let all = lines();
    let at = all
        .iter()
        .position(|l| matches!(l, Line::Setting(i) if *i == s.selected()))
        .unwrap_or(0);
    // the group's name stays in view above its first setting
    let at_or_group = if at > 0 && matches!(all[at - 1], Line::Group(_)) {
        at - 1
    } else {
        at
    };
    let top = tinsel::app::keep_in_view(s.top.get().min(at_or_group), at, list.height);
    s.top.set(top);
    for (row, line) in all.iter().enumerate().skip(top).take(list.height) {
        let y = list.y + row - top;
        let cells = Rect::new(list.x, y, list.width, 1);
        match line {
            Line::Group(name) => {
                frame.print(cells, 0, &bold(&paint(palette::MUTED, name)));
            }
            Line::Setting(i) => setting(e, *i, *i == s.selected(), frame, cells, c),
        }
    }
    let hints = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
    if s.asking() {
        let ask = Rect::new(inner.x, hints.y - 2, inner.width, 1);
        let to = e
            .config_path()
            .map_or("your config".to_string(), |p| crate::paths::tilde(&p));
        frame.print(
            ask,
            0,
            &format!(
                "{} {}",
                paint(palette::TEXT, "keep these?"),
                paint(palette::MUTED, &changed.join(" "))
            ),
        );
        frame.print(
            Rect::new(ask.x, ask.y + 1, ask.width, 1),
            0,
            &paint(palette::MUTED, &format!("saving writes them to {to}")),
        );
        keys(
            frame,
            hints,
            &[
                ("y", "save"),
                ("n", "just for now"),
                ("u", "undo them"),
                ("esc", "back"),
            ],
        );
    } else {
        keys(
            frame,
            hints,
            &[("j/k", "move"), ("space", "flip"), ("h/l", "change"), ("q", "done")],
        );
    }
}

fn setting(e: &Editor, i: usize, chosen: bool, frame: &mut Frame, row: Rect, c: &Colors) {
    let s = SETTINGS[i];
    if chosen {
        mark_row(frame, row, c);
    }
    mouse::setting(i, row);
    let what = OPTIONS
        .iter()
        .find(|(name, _, _)| *name == s.name)
        .map_or("", |(_, _, what)| what);
    let control = Rect::new(row.x + 2, row.y, NAME + 2, 1);
    let rest = Rect::new(row.x + NAME + 5, row.y, row.width.saturating_sub(NAME + 6), 1);
    match s.kind {
        Kind::Switch => {
            let on = e.options.flag(s.name).unwrap_or(false);
            frame.render(control, Checkbox::new(s.name, on).focused(chosen));
            frame.print(rest, 0, &paint(palette::MUTED, what));
        }
        Kind::Number { .. } => {
            let n = number_of(s.name, &e.options).unwrap_or(0);
            let name = if chosen {
                bold(&paint(palette::TEXT, s.name))
            } else {
                paint(palette::SOFT, s.name)
            };
            frame.print(control, 0, &format!("{} {name}", paint(palette::LINE, "↔")));
            let pill = format!("‹ {n} ›");
            let shown = if chosen {
                bold(&paint(palette::ROSE, &pill))
            } else {
                paint(palette::PETAL, &pill)
            };
            frame.print(rest, 0, &format!("{shown}  {}", paint(palette::MUTED, what)));
        }
    }
}

fn keys(frame: &mut Frame, row: Rect, keys: &[(&str, &str)]) {
    let line: String = keys
        .iter()
        .map(|(k, d)| format!("{} {}  ", bold(&paint(palette::ROSE, k)), paint(palette::MUTED, d)))
        .collect();
    frame.print(row, 0, &line);
}
