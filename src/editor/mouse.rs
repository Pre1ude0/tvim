//! The mouse: a click puts the cursor where it lands, a drag selects, and the wheel scrolls.
//! Where things are on the screen is the UI's to say; these take places in the text.

use super::{Editor, Mode};
use crate::buffer::Pos;
use crate::explorer::Action;

impl Editor {
    /// Window `id` takes the keys from wherever they were going: the sidebar, or another
    /// window.
    pub fn focus_by_mouse(&mut self, id: usize) {
        self.hover = None;
        self.explorer_focused = false;
        if id != self.focus {
            self.leave_insert_by_mouse();
        }
        self.focus_window(id);
    }

    // in insert mode, keeps the chosen completion and closes the popups, as an arrow key does
    fn move_in_insert(&mut self) {
        if matches!(self.mode, Mode::Insert | Mode::Replace) {
            self.accept_completion();
            self.completion = None;
            self.completion_asked = None;
            self.signature = None;
        }
    }

    // leaves insert mode, as Esc would
    fn leave_insert_by_mouse(&mut self) {
        if matches!(self.mode, Mode::Insert | Mode::Replace) {
            self.leave_insert();
        }
    }

    /// A click at `pos` in the window that has the keys: the cursor goes there, out of a
    /// selection. Typing carries on from there in insert mode, as an arrow key would.
    pub fn click(&mut self, pos: Pos) {
        if matches!(self.mode, Mode::Command | Mode::Search) {
            return;
        }
        self.pending.clear();
        self.move_in_insert();
        self.leave_visual_if_any();
        self.cursor = pos;
        self.clamp();
        self.set_want();
    }

    /// The mouse dragged to `pos` with its button down: selected from where it was pressed,
    /// in visual mode.
    pub fn drag_to(&mut self, pos: Pos) {
        if !matches!(self.mode, Mode::Normal | Mode::Visual) || pos == self.cursor && !self.mode.is_visual() {
            return;
        }
        if self.mode == Mode::Normal {
            self.enter_visual(Mode::Visual);
        }
        self.cursor = pos;
        self.clamp();
        self.set_want();
    }

    /// Scrolls the focused window `by` lines, negative for up. Unlike Ctrl-e, it stops with
    /// the last line at the bottom.
    pub fn scroll_by_mouse(&mut self, by: isize) {
        let last_top = (self.buf.last_row() + 1).saturating_sub(self.text_rows());
        let by = by.min(last_top.saturating_sub(self.top.get()) as isize);
        if by != 0 {
            self.move_in_insert();
            self.scroll_lines(by);
        }
    }

    /// Scrolls window `id` without moving focus or leaving the mode.
    pub fn scroll_window_by_mouse(&mut self, id: usize, by: isize) {
        if id == self.focus {
            return self.scroll_by_mouse(by);
        }
        let rects = self.window_rects(self.region());
        let Some(&(_, rect)) = rects.iter().find(|(i, _)| *i == id) else {
            return;
        };
        let rows = rect.height.saturating_sub(usize::from(rects.len() > 1)).max(1);
        let Some(buffer) = self.wins.iter().find(|w| w.id == id).map(|w| w.buffer) else {
            return;
        };
        let last = self.text_of(buffer).buf.last_row();
        if let Some(w) = self.wins.iter_mut().find(|w| w.id == id) {
            let most = (last + 1).saturating_sub(rows);
            w.top = w.top.saturating_add_signed(by).min(most);
            // the cursor stays in view, so the window keeps the place when it has the keys
            w.cursor.row = w.cursor.row.clamp(w.top, w.top + rows - 1).min(last);
        }
    }

    /// Grows window `id` by `by` cells and shrinks the one right of or below it.
    pub fn resize_by_mouse(&mut self, id: usize, across: bool, by: isize) {
        let area = self.region();
        self.layout.resize(area, id, across, by);
        self.fit_screen();
    }

    /// A click on row `index` of the sidebar's list: a file opens, a folder opens or closes.
    pub fn click_sidebar(&mut self, index: usize) {
        self.hover = None;
        self.leave_visual_if_any();
        self.leave_insert_by_mouse();
        let Some(x) = self.explorer.as_mut() else { return };
        self.explorer_focused = true;
        match x.click(index) {
            Action::Open(path) => {
                if self.open_or_report(&path) {
                    self.explorer_focused = false;
                }
            }
            Action::Error(e) => self.error(e),
            _ => {}
        }
    }

    /// Moves the sidebar's selection `by` rows.
    pub fn scroll_sidebar(&mut self, by: isize) {
        if let Some(x) = self.explorer.as_mut() {
            x.move_by(by);
        }
    }

    /// A click on open file `index` in the tabs along the top.
    pub fn click_tab(&mut self, index: usize) {
        self.hover = None;
        self.explorer_focused = false;
        self.leave_visual_if_any();
        self.leave_insert_by_mouse();
        self.switch_to(index);
    }

    /// The sidebar's edge was dragged to column `x`.
    pub fn set_sidebar_width(&mut self, x: usize) {
        self.sidebar_width = Some(x + 1);
    }

    /// How wide the sidebar was dragged to be, if it was.
    pub fn sidebar_width(&self) -> Option<usize> {
        self.sidebar_width
    }

    /// Whether an overlay or the : line is open, which the mouse leaves alone.
    pub fn covered(&self) -> bool {
        self.overlay_open() || matches!(self.mode, Mode::Command | Mode::Search)
    }
}
