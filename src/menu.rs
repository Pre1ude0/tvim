//! A short list to choose one thing from, shown by the cursor: what a language server can do
//! with the code, say.

use tinsel::app::{Choice, Event, Key, Mouse};

// the most rows it shows at once; the rest scroll
const ROWS: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub label: String,
    // said after it, quieter
    pub hint: String,
    // why it can't be chosen, if it can't
    pub disabled: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub title: String,
    pub entries: Vec<Entry>,
    // tinsel's menu, which moves, scrolls, draws and takes clicks
    widget: tinsel::app::Menu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    Stay,
    Close,
    Chose(usize),
}

impl Menu {
    pub fn new(title: &str, entries: Vec<Entry>) -> Menu {
        // the first nine are numbered, to choose straight away
        let labels = entries.iter().enumerate().map(|(i, e)| match i {
            0..9 => format!("{} {}", i + 1, e.label),
            _ => format!("  {}", e.label),
        });
        let mut widget = tinsel::app::Menu::new(labels)
            .title(title)
            .footer("enter · esc")
            .max_rows(ROWS);
        for (i, e) in entries.iter().enumerate() {
            widget = match &e.disabled {
                Some(why) => widget.hint(i, why.as_str()).disabled(i),
                None => widget.hint(i, e.hint.as_str()),
            };
        }
        Menu {
            title: title.to_string(),
            entries,
            widget: crate::ui::in_theme_menu(widget),
        }
    }

    pub fn selected(&self) -> usize {
        self.widget.highlighted()
    }

    pub fn select(&mut self, index: usize) {
        self.widget.set_highlighted(index);
    }

    pub fn widget(&self) -> &tinsel::app::Menu {
        &self.widget
    }

    pub fn key(&mut self, key: Key) -> Picked {
        let key = match key {
            Key::Esc | Key::Ctrl('c') | Key::Char('q') => return Picked::Close,
            Key::Char('g') => Key::Home,
            Key::Char('G') => Key::End,
            Key::Char(c @ '1'..='9') => return self.choose(c as usize - '1' as usize),
            k => k,
        };
        self.handle(&Event::Key(key))
    }

    /// A click on an item chooses it; a click outside closes the menu.
    pub fn mouse(&mut self, m: &Mouse) -> Picked {
        self.handle(&Event::Mouse(*m))
    }

    fn handle(&mut self, event: &Event) -> Picked {
        match self.widget.handle(event) {
            Some(Choice::Picked(i)) => Picked::Chose(i),
            Some(_) => Picked::Close,
            None => Picked::Stay,
        }
    }

    fn choose(&mut self, i: usize) -> Picked {
        match self.entries.get(i) {
            Some(e) if e.disabled.is_none() => {
                self.select(i);
                Picked::Chose(i)
            }
            _ => Picked::Stay,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(label: &str, disabled: bool) -> Entry {
        Entry {
            label: label.into(),
            hint: String::new(),
            disabled: disabled.then(|| "no".to_string()),
        }
    }

    fn menu() -> Menu {
        Menu::new("t", vec![entry("a", false), entry("b", true), entry("c", false)])
    }

    #[test]
    fn moving_round_and_choosing() {
        let mut m = menu();
        assert_eq!(m.key(Key::Char('k')), Picked::Stay);
        assert_eq!(m.selected(), 2, "round to the end");
        assert_eq!(m.key(Key::Down), Picked::Stay);
        assert_eq!(m.selected(), 0, "and back");
        m.key(Key::Ctrl('n'));
        assert_eq!(m.selected(), 2, "past the one that can't be chosen");
        assert_eq!(m.key(Key::Enter), Picked::Chose(2));
        assert_eq!(m.key(Key::Char('g')), Picked::Stay);
        assert_eq!(m.selected(), 0);
        assert_eq!(m.key(Key::Esc), Picked::Close);
    }

    #[test]
    fn a_number_chooses_straight_away() {
        let mut m = menu();
        assert_eq!(m.key(Key::Char('3')), Picked::Chose(2));
        assert_eq!(m.key(Key::Char('2')), Picked::Stay);
        assert_eq!(m.key(Key::Char('9')), Picked::Stay, "past the end");
    }
}
