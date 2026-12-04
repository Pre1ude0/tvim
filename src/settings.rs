//! :options, every option on one screen: a switch to flip or a number to step for each.
//! Changes apply straight away, as :set does, and on the way out can be saved to the config,
//! touching only the set lines that name what changed.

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
}
