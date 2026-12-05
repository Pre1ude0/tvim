//! The mouse: each frame notes where it drew the windows, sidebar, tabs and so on, and a
//! click, drag or scroll goes to whatever is under it.

use std::cell::RefCell;

use tinsel::app::{Mouse, MouseKind, Rect};

use crate::buffer::Pos;
use crate::editor::Editor;
use crate::text::col_at;

// lines the wheel scrolls at a time
const WHEEL: isize = 3;

#[derive(Clone, Debug, Default)]
pub(super) struct Hits {
    // each window's whole rect, by its id, and the part its text is drawn in
    windows: Vec<(usize, Rect)>,
    texts: Vec<(usize, Rect)>,
    // the sidebar's list, and the row of it at the top
    sidebar: Option<(Rect, usize)>,
    // the column of the rule between the sidebar and the text
    sidebar_edge: Option<usize>,
    // where each open file's tab is, by its index
    tabs: Vec<(usize, Rect)>,
    // each window's minimap, and the line at its top
    maps: Vec<(usize, Rect, usize)>,
    // :options' rows, by the setting each is
    settings: Vec<(usize, Rect)>,
    // :Glog's days, and its commits' rows
    glog_days: Vec<(i64, Rect)>,
    glog_rows: Vec<(usize, Rect)>,
}

thread_local! {
    static HITS: RefCell<Hits> = RefCell::new(Hits::default());
}

pub(super) fn clear() {
    HITS.with(|h| *h.borrow_mut() = Hits::default());
}

pub(super) fn window(id: usize, rect: Rect) {
    HITS.with(|h| h.borrow_mut().windows.push((id, rect)));
}

pub(super) fn text(id: usize, body: Rect) {
    HITS.with(|h| h.borrow_mut().texts.push((id, body)));
}

pub(super) fn sidebar(list: Rect, top: usize) {
    HITS.with(|h| h.borrow_mut().sidebar = Some((list, top)));
}

pub(super) fn sidebar_edge(x: usize) {
    HITS.with(|h| h.borrow_mut().sidebar_edge = Some(x));
}

pub(super) fn minimap(id: usize, map: Rect, first: usize) {
    HITS.with(|h| h.borrow_mut().maps.push((id, map, first)));
}

pub(super) fn setting(index: usize, row: Rect) {
    HITS.with(|h| h.borrow_mut().settings.push((index, row)));
}

pub(super) fn glog_day(day: i64, cell: Rect) {
    HITS.with(|h| h.borrow_mut().glog_days.push((day, cell)));
}

pub(super) fn glog_row(index: usize, row: Rect) {
    HITS.with(|h| h.borrow_mut().glog_rows.push((index, row)));
}

pub(super) fn tab(index: usize, rect: Rect) {
    HITS.with(|h| h.borrow_mut().tabs.push((index, rect)));
}

/// What the mouse is holding between a press and its release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Drag {
    // selecting text in the window with the keys, drawn at this rect
    Text(Rect),
    // the line after window `id`, side by side if `across`, last seen at `at`
    Divider { id: usize, across: bool, at: usize },
    // the rule between the sidebar and the text
    Sidebar,
    // through a minimap drawn at this rect, from this line at its top
    Map(Rect, usize),
}

/// Sends `m` to whatever's under it, and returns what's held for the drags that follow.
pub(super) fn handle(e: &mut Editor, m: &Mouse, held: Option<Drag>) -> Option<Drag> {
    let hits = HITS.with(|h| h.borrow().clone());
    if e.glog().is_some() {
        glog(e, &hits, m);
        return None;
    }
    if e.settings().is_some() {
        if m.kind == MouseKind::Click {
            if let Some(&(i, _)) = hits.settings.iter().find(|(_, r)| r.contains(m.x, m.y)) {
                e.click_setting(i);
            }
        }
        return None;
    }
    if e.covered() {
        return None;
    }
    let (x, y) = (m.x, m.y);
    match m.kind {
        MouseKind::Click => press(e, &hits, x, y),
        MouseKind::Drag => match held? {
            Drag::Text(body) => {
                let x = x.clamp(body.x, body.x + body.width.saturating_sub(1));
                let y = y.clamp(body.y, body.y + body.height.saturating_sub(1));
                if let Some(pos) = pos_at(e, body, x, y) {
                    e.drag_to(pos);
                }
                held
            }
            Drag::Divider { id, across, at } => {
                let now = if across { x } else { y };
                e.resize_by_mouse(id, across, now as isize - at as isize);
                Some(Drag::Divider { id, across, at: now })
            }
            Drag::Sidebar => {
                e.set_sidebar_width(x);
                held
            }
            Drag::Map(map, first) => {
                let y = y.clamp(map.y, map.y + map.height.saturating_sub(1));
                e.click(map_line(e, map, first, y));
                held
            }
        },
        MouseKind::ScrollUp | MouseKind::ScrollDown => {
            let by = if m.kind == MouseKind::ScrollUp { -WHEEL } else { WHEEL };
            if hits.sidebar.is_some_and(|(list, _)| list.contains(x, y)) {
                e.scroll_sidebar(by);
            } else if let Some(&(id, _)) = hits.windows.iter().find(|(_, r)| r.contains(x, y)) {
                if e.explorer_focused() {
                    e.scroll_window_by_mouse(id, by);
                } else {
                    e.focus_by_mouse(id);
                    e.scroll_by_mouse(by);
                }
            }
            None
        }
        _ => None,
    }
}

// :Glog: a click picks a day or a commit, and the wheel moves through the commits
fn glog(e: &mut Editor, hits: &Hits, m: &Mouse) {
    let (x, y) = (m.x, m.y);
    match m.kind {
        MouseKind::Click => {
            if let Some(&(day, _)) = hits.glog_days.iter().find(|(_, r)| r.contains(x, y)) {
                e.glog_select_day(day);
            } else if let Some(&(i, _)) = hits.glog_rows.iter().find(|(_, r)| r.contains(x, y)) {
                e.glog_select(i);
            }
        }
        MouseKind::ScrollUp | MouseKind::ScrollDown => {
            let at = e.glog().map_or(0, |g| g.selected());
            let to = match m.kind {
                MouseKind::ScrollUp => at.saturating_sub(1),
                _ => at + 1,
            };
            e.glog_select(to);
        }
        _ => {}
    }
}

fn press(e: &mut Editor, hits: &Hits, x: usize, y: usize) -> Option<Drag> {
    if hits.sidebar_edge == Some(x) {
        return Some(Drag::Sidebar);
    }
    if let Some(&(index, _)) = hits.tabs.iter().find(|(_, r)| r.contains(x, y)) {
        e.click_tab(index);
        return None;
    }
    if let Some(&(id, map, first)) = hits.maps.iter().find(|(_, m, _)| m.contains(x, y)) {
        e.focus_by_mouse(id);
        e.click(map_line(e, map, first, y));
        return Some(Drag::Map(map, first));
    }
    if let Some((list, top)) = hits.sidebar.filter(|(list, _)| list.contains(x, y)) {
        e.click_sidebar(top + y - list.y);
        return None;
    }
    // the line right of a window, or the title along the top of the one below another
    for &(id, r) in &hits.windows {
        if x == r.x + r.width && (r.y..r.y + r.height).contains(&y) {
            return Some(Drag::Divider {
                id,
                across: true,
                at: x,
            });
        }
    }
    let &(id, r) = hits.windows.iter().find(|(_, r)| r.contains(x, y))?;
    let above = hits
        .windows
        .iter()
        .find(|(_, a)| a.y + a.height == r.y && a.x < r.x + r.width && r.x < a.x + a.width);
    if let Some(&(above, _)) = above.filter(|_| y == r.y) {
        return Some(Drag::Divider {
            id: above,
            across: false,
            at: y,
        });
    }
    e.focus_by_mouse(id);
    let body = hits.texts.iter().find(|(t, b)| *t == id && b.contains(x, y))?.1;
    e.click(pos_at(e, body, x, y)?);
    Some(Drag::Text(body))
}

/// The start of the line under row `y` of a minimap.
fn map_line(e: &Editor, map: Rect, first: usize, y: usize) -> Pos {
    let row = first + (y - map.y) * super::minimap::LINES_PER_ROW;
    Pos::new(row.min(e.buffer().last_row()), 0)
}

/// The place in the text of the window with the keys under cell `x`, `y` of `body`, where
/// its text is drawn: past the end of a line is its end, and below the text its last line.
fn pos_at(e: &Editor, body: Rect, x: usize, y: usize) -> Option<Pos> {
    let buf = e.buffer();
    let slices = e.slices(buf, &e.folded(), e.anim.shown(), e.left(), body.width, body.height);
    let s = slices.get(y.checked_sub(body.y)?)?;
    if s.row >= buf.len() {
        let row = buf.last_row();
        return Some(Pos::new(row, buf.line_len(row)));
    }
    let line = buf.line(s.row);
    let col = col_at(line, s.left + x.saturating_sub(body.x), e.options.tab_stop);
    Some(Pos::new(s.row, col))
}
