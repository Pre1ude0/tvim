use tinsel::app::{Key, Mods, NamedKey};

// keys in vim's notation, as tinsel reads them: dw<Esc> is d, w and esc
pub fn parse(spec: &str) -> Vec<Key> {
    Key::parse_sequence(spec)
}

/// A key as vim takes it: alt and a key is esc then the key, as terminals have always sent
/// it (so alt-j leaves insert mode and moves down), and Ctrl-[ is esc. Alt-j and Alt-k in
/// normal and visual mode are the exception, as `Editor::takes_alt` says. Other modifiers
/// are kept for mappings to see, and let go by `plain` after.
pub fn as_vim(key: Key) -> (Option<Key>, Key) {
    match key {
        Key::Alt(c) => (Some(Key::Esc), Key::Char(c)),
        Key::Mod(Mods::ALT, k @ (NamedKey::Backspace | NamedKey::Enter | NamedKey::Tab)) => (Some(Key::Esc), k.into()),
        Key::Chord(Mods::CTRL, '[') => (None, Key::Esc),
        other => (None, other),
    }
}

/// Whether only a terminal speaking the kitty keyboard protocol could have sent `key`: the
/// others send Ctrl-i as Tab, Ctrl-m and Ctrl-j as Enter, Ctrl-h as Backspace, and drop
/// Shift and Ctrl from Enter, Tab and Backspace (though not from the arrows).
pub fn told_apart(key: Key) -> bool {
    match key {
        Key::Ctrl('i' | 'm' | 'j' | 'h') | Key::Chord(..) => true,
        Key::Mod(mods, NamedKey::Enter | NamedKey::Tab | NamedKey::Backspace) => mods != Mods::ALT,
        _ => false,
    }
}

/// A key as the modes take it, after mappings: modifiers on named keys are dropped, Ctrl-Shift
/// and a letter is Ctrl and the letter, and Ctrl-m is Enter. Ctrl-i is Tab unless `jumps`.
/// Any other Ctrl chord is None.
pub fn plain(key: Key, jumps: bool) -> Option<Key> {
    Some(match key {
        Key::Mod(_, k) => k.into(),
        Key::Chord(m, c) if m.ctrl() && c.is_ascii_alphabetic() => plain(Key::Ctrl(c), jumps)?,
        Key::Chord(..) => return None,
        Key::Ctrl('m') => Key::Enter,
        Key::Ctrl('i') if !jumps => Key::Tab,
        other => other,
    })
}

pub fn show(key: Key) -> String {
    match key {
        Key::Char(' ') => "␣".into(),
        Key::Char(c) => c.to_string(),
        Key::Ctrl(c) => format!("^{}", c.to_ascii_uppercase()),
        Key::Enter => "⏎".into(),
        Key::Esc => "^[".into(),
        Key::Tab => "⇥".into(),
        other => format!("<{other:?}>"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_and_named_keys() {
        assert_eq!(
            parse("dw<Esc><C-r><cr>a<b<lt>"),
            [
                Key::Char('d'),
                Key::Char('w'),
                Key::Esc,
                Key::Ctrl('r'),
                Key::Enter,
                Key::Char('a'),
                Key::Char('<'),
                Key::Char('b'),
                Key::Char('<'),
            ]
        );
        assert_eq!(parse("<C-ab>").len(), 6);
        assert_eq!(parse("é"), [Key::Char('é')]);
    }

    #[test]
    fn alt_keys_reach_vim_as_esc_then_the_key() {
        assert_eq!(as_vim(Key::Alt('j')), (Some(Key::Esc), Key::Char('j')));
        assert_eq!(
            as_vim(Key::Mod(Mods::ALT, NamedKey::Backspace)),
            (Some(Key::Esc), Key::Backspace)
        );
        assert_eq!(
            as_vim(Key::Mod(Mods::CTRL, NamedKey::Left)),
            (None, Key::Mod(Mods::CTRL, NamedKey::Left))
        );
        assert_eq!(as_vim(Key::Chord(Mods::CTRL, '[')), (None, Key::Esc));
        assert_eq!(as_vim(Key::Ctrl('r')), (None, Key::Ctrl('r')));
        assert_eq!(as_vim(Key::BackTab), (None, Key::BackTab));
    }

    #[test]
    fn keys_only_kitty_sends_come_to_what_others_send() {
        assert!(told_apart(Key::Ctrl('i')) && told_apart(Key::Mod(Mods::SHIFT, NamedKey::Enter)));
        assert!(!told_apart(Key::Tab) && !told_apart(Key::Ctrl('r')));
        assert!(!told_apart(Key::Mod(Mods::ALT, NamedKey::Enter)));
        assert!(
            !told_apart(Key::Mod(Mods::CTRL, NamedKey::Left)),
            "any terminal sends Ctrl-←"
        );
        assert_eq!(plain(Key::Mod(Mods::SHIFT, NamedKey::Enter), false), Some(Key::Enter));
        assert_eq!(
            plain(Key::Chord(Mods::CTRL | Mods::SHIFT, 'a'), false),
            Some(Key::Ctrl('a'))
        );
        assert_eq!(plain(Key::Chord(Mods::CTRL, '1'), false), None);
        assert_eq!(plain(Key::Ctrl('m'), true), Some(Key::Enter));
        assert_eq!(plain(Key::Ctrl('i'), false), Some(Key::Tab));
        assert_eq!(plain(Key::Ctrl('i'), true), Some(Key::Ctrl('i')));
    }

    #[test]
    fn shows_keys() {
        assert_eq!(show(Key::Char('d')), "d");
        assert_eq!(show(Key::Ctrl('w')), "^W");
        assert_eq!(show(Key::Up), "<Up>");
    }
}
