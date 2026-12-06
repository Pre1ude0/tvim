//! :options, every option on one screen: a switch to flip or a number to step for each.
//! Changes apply straight away, as :set does, and on the way out can be saved to the config,
//! touching only the set lines that name what changed.

use std::cell::Cell;

use tinsel::app::Key;

use crate::editor::Options;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Switch,
    // the least, the most, and how far ← and → step
    Number { least: usize, most: usize, step: usize },
}

#[derive(Clone, Copy, Debug)]
pub struct Setting {
    pub name: &'static str,
    pub group: &'static str,
    pub kind: Kind,
}

const fn switch(group: &'static str, name: &'static str) -> Setting {
    Setting {
        name,
        group,
        kind: Kind::Switch,
    }
}

const fn number(group: &'static str, name: &'static str, least: usize, most: usize, step: usize) -> Setting {
    Setting {
        name,
        group,
        kind: Kind::Number { least, most, step },
    }
}

pub const SETTINGS: &[Setting] = &[
    switch("Look", "number"),
    switch("Look", "relativenumber"),
    switch("Look", "zeropad"),
    switch("Look", "cursorline"),
    switch("Look", "indentguides"),
    switch("Look", "syntax"),
    switch("Look", "roomy"),
    switch("Look", "dim"),
    switch("Look", "smooth"),
    switch("Look", "minimap"),
    switch("Look", "gitlens"),
    switch("Editing", "expandtab"),
    number("Editing", "tabstop", 1, 32, 1),
    number("Editing", "shiftwidth", 1, 32, 1),
    switch("Editing", "autoindent"),
    switch("Editing", "autopairs"),
    switch("Editing", "wrap"),
    switch("Editing", "linebreak"),
    number("Editing", "textwidth", 0, 200, 1),
    switch("Editing", "spell"),
    switch("Search", "ignorecase"),
    switch("Search", "smartcase"),
    switch("Search", "hlsearch"),
    switch("Search", "incsearch"),
    number("Moving", "scrolloff", 0, 30, 1),
    number("Moving", "timeoutlen", 100, 3000, 100),
    switch("Moving", "tabpreview"),
    switch("Language servers", "lsp"),
    switch("Language servers", "autocomplete"),
    switch("Language servers", "formatonsave"),
    switch("Files", "undofile"),
    switch("Files", "updatecheck"),
];

/// What a number option is set to now.
pub fn number_of(name: &str, o: &Options) -> Option<usize> {
    Some(match name {
        "tabstop" => o.tab_stop,
        "shiftwidth" => o.shift_width,
        "scrolloff" => o.scroll_off,
        "timeoutlen" => o.timeout_len,
        "textwidth" => o.text_width,
        _ => return None,
    })
}

/// How :set writes `name` as it is in `o`: `number`, `nonumber`, `tabstop=4`.
pub fn set_word(name: &str, o: &Options) -> String {
    match (number_of(name, o), o.flag(name)) {
        (Some(n), _) => format!("{name}={n}"),
        (None, Some(true)) => name.to_string(),
        (None, Some(false)) => format!("no{name}"),
        (None, None) => String::new(),
    }
}

/// The words for :set of each option that's different in `after`, in the order shown.
pub fn changes(before: &Options, after: &Options) -> Vec<String> {
    SETTINGS
        .iter()
        .map(|s| (set_word(s.name, before), set_word(s.name, after)))
        .filter(|(b, a)| b != a)
        .map(|(_, a)| a)
        .collect()
}

/// The option one word of a set line is about, by its full name: `nonu` is `number`.
pub fn named(word: &str) -> Option<&'static str> {
    let word = word
        .split(['=', ':', '!', '+', '-', '^', '&', '?'])
        .next()
        .unwrap_or(word);
    let numbers = [
        ("tabstop", "ts"),
        ("shiftwidth", "sw"),
        ("scrolloff", "so"),
        ("timeoutlen", "tm"),
        ("textwidth", "tw"),
    ];
    if let Some((name, _)) = numbers.iter().find(|(n, s)| word == *n || word == *s) {
        return Some(name);
    }
    let flag = |w: &str| Options::default().flag_mut(w).map(|(name, _)| name);
    flag(word)
        .or_else(|| word.strip_prefix("no").and_then(flag))
        .or_else(|| word.strip_prefix("inv").and_then(flag))
}

/// `config` with the set words `words` in it: any word on a set line naming the same option
/// taken out (and the line with it, if that leaves nothing), and one set line for them all
/// added at the end. Everything else is left as it was.
pub fn update_config(config: &str, words: &[String]) -> String {
    let changed: Vec<&str> = words.iter().filter_map(|w| named(w)).collect();
    let mut out = String::new();
    for line in config.lines() {
        let body = line.trim_start().trim_start_matches(':').trim_start();
        let (cmd, rest) = body.split_once(char::is_whitespace).unwrap_or((body, ""));
        if !matches!(cmd, "set" | "se") {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        // a | or a comment ends the options, and what follows is kept as it is
        let (options, after) = rest.split_at(rest.find(['|', '"']).unwrap_or(rest.len()));
        let kept: Vec<&str> = options
            .split_whitespace()
            .filter(|w| !named(w).is_some_and(|n| changed.contains(&n)))
            .collect();
        let indent = &line[..line.len() - line.trim_start().len()];
        if kept.len() == options.split_whitespace().count() {
            out.push_str(line);
            out.push('\n');
        } else if !kept.is_empty() {
            out.push_str(format!("{indent}{cmd} {} {after}", kept.join(" ")).trim_end());
            out.push('\n');
        } else {
            let after = after.strip_prefix('|').unwrap_or(after).trim();
            if !after.is_empty() {
                out.push_str(&format!("{indent}{after}\n"));
            }
        }
    }
    if !words.is_empty() {
        out.push_str(&format!("set {}\n", words.join(" ")));
    }
    out
}

/// What a key in :options asks the editor to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Nothing,
    // :set this word
    Set(String),
    // nothing changed, so it just closes
    Close,
    // things changed: ask whether to keep them
    Ask,
    // the answer: written to the config, kept for now, or every change undone
    Save,
    Keep,
    Undo,
}

pub struct Settings {
    pub(crate) selected: usize,
    pub(crate) top: Cell<usize>,
    // the options as they were when it opened, to see what's changed and to undo
    pub(crate) before: Options,
    // asking whether to keep what changed
    pub(crate) asking: bool,
}

impl Settings {
    pub fn new(now: &Options) -> Settings {
        Settings {
            selected: 0,
            top: Cell::new(0),
            before: now.clone(),
            asking: false,
        }
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn asking(&self) -> bool {
        self.asking
    }

    /// What `key` asks for, the options being `now`.
    pub fn key(&mut self, key: Key, now: &Options) -> Act {
        if self.asking {
            return match key {
                Key::Char('y' | 's') | Key::Enter => Act::Save,
                Key::Char('n' | 'k') => Act::Keep,
                Key::Char('u') => Act::Undo,
                Key::Esc => {
                    self.asking = false;
                    Act::Nothing
                }
                _ => Act::Nothing,
            };
        }
        let last = SETTINGS.len() - 1;
        let setting = SETTINGS[self.selected];
        match key {
            Key::Char('j') | Key::Down | Key::Ctrl('n') | Key::Tab => self.selected = (self.selected + 1).min(last),
            Key::Char('k') | Key::Up | Key::Ctrl('p') | Key::BackTab => self.selected = self.selected.saturating_sub(1),
            Key::Char('g') | Key::Home => self.selected = 0,
            Key::Char('G') | Key::End => self.selected = last,
            Key::Esc | Key::Char('q') | Key::Ctrl('c') if changes(&self.before, now).is_empty() => return Act::Close,
            Key::Esc | Key::Char('q') | Key::Ctrl('c') => {
                self.asking = true;
                return Act::Ask;
            }
            Key::Char(' ') | Key::Enter if setting.kind == Kind::Switch => return self.flip(setting.name, now),
            Key::Char('h' | 'l') | Key::Left | Key::Right => {
                let up = matches!(key, Key::Char('l') | Key::Right);
                return match setting.kind {
                    Kind::Switch if now.flag(setting.name) == Some(up) => Act::Nothing,
                    Kind::Switch => self.flip(setting.name, now),
                    Kind::Number { least, most, step } => {
                        let n = number_of(setting.name, now).unwrap_or(least);
                        let to = if up { n + step } else { n.saturating_sub(step) }.clamp(least, most);
                        if to == n {
                            Act::Nothing
                        } else {
                            Act::Set(format!("{}={to}", setting.name))
                        }
                    }
                };
            }
            _ => {}
        }
        Act::Nothing
    }

    /// A click on setting `index`: it's chosen, and a switch flips.
    pub fn click(&mut self, index: usize, now: &Options) -> Act {
        if self.asking || index >= SETTINGS.len() {
            return Act::Nothing;
        }
        self.selected = index;
        match SETTINGS[index].kind {
            Kind::Switch => self.flip(SETTINGS[index].name, now),
            Kind::Number { .. } => Act::Nothing,
        }
    }

    fn flip(&self, name: &str, now: &Options) -> Act {
        match now.flag(name) {
            Some(true) => Act::Set(format!("no{name}")),
            Some(false) => Act::Set(name.to_string()),
            None => Act::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_is_an_option_set_knows() {
        let o = Options::default();
        for s in SETTINGS {
            assert!(!set_word(s.name, &o).is_empty(), "{} isn't an option", s.name);
            assert_eq!(named(s.name), Some(s.name));
        }
    }

    #[test]
    fn words_are_named_by_the_option_theyre_about() {
        assert_eq!(named("nonu"), Some("number"));
        assert_eq!(named("ts=8"), Some("tabstop"));
        assert_eq!(named("invrnu"), Some("relativenumber"));
        assert_eq!(named("number!"), Some("number"));
        assert_eq!(named("nothing"), None);
    }

    #[test]
    fn saving_touches_only_the_words_for_what_changed() {
        let config = "\" mine\nset nu rnu\nset ts=8\nnnoremap Q dd\n  set nowrap\n";
        let out = update_config(config, &["nonumber".into(), "tabstop=4".into()]);
        assert_eq!(
            out,
            "\" mine\nset rnu\nnnoremap Q dd\n  set nowrap\nset nonumber tabstop=4\n"
        );
        assert_eq!(update_config("", &["wrap".into()]), "set wrap\n");
        assert_eq!(
            update_config("set nu rnu \" numbers\nset nu | set ts=8\n", &["nonumber".into()]),
            "set rnu \" numbers\nset ts=8\nset nonumber\n",
            "a comment or what's after a | stays"
        );
        assert_eq!(
            update_config("set nu\n", &[]),
            "set nu\n",
            "nothing changed, nothing touched"
        );
    }

    #[test]
    fn keys_flip_switches_and_step_numbers() {
        let mut o = Options::default();
        let mut s = Settings::new(&o);
        assert_eq!(s.key(Key::Char(' '), &o), Act::Set("nonumber".into()));
        assert_eq!(s.key(Key::Char('l'), &o), Act::Nothing, "already on");
        s.selected = SETTINGS.iter().position(|x| x.name == "tabstop").unwrap();
        assert_eq!(s.key(Key::Right, &o), Act::Set("tabstop=5".into()));
        o.tab_stop = 1;
        assert_eq!(s.key(Key::Left, &o), Act::Nothing, "not below one");
        s.selected = SETTINGS.iter().position(|x| x.name == "timeoutlen").unwrap();
        assert_eq!(s.key(Key::Left, &o), Act::Set("timeoutlen=900".into()));
    }

    #[test]
    fn leaving_asks_only_when_something_changed() {
        let o = Options::default();
        let mut s = Settings::new(&o);
        assert_eq!(s.key(Key::Esc, &o), Act::Close);
        let changed = Options {
            wrap: true,
            ..Options::default()
        };
        assert_eq!(s.key(Key::Char('q'), &changed), Act::Ask);
        assert!(s.asking());
        assert_eq!(s.key(Key::Char('j'), &changed), Act::Nothing, "only the answers count");
        assert_eq!(s.key(Key::Char('y'), &changed), Act::Save);
        assert_eq!(changes(&o, &changed), ["wrap"]);
    }
}
