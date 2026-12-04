mod common;
use common::{ed, temp};
use tvim::keys::parse;
use tvim::ui::Tvim;

// the settings' rows start with Look's first, number, then go in order
fn to(name: &str) -> String {
    let at = tvim::settings::SETTINGS.iter().position(|s| s.name == name).unwrap();
    "j".repeat(at)
}

#[test]
fn space_flips_and_arrows_step_as_you_watch() {
    let mut e = ed("text");
    e.ex("options");
    assert!(e.settings().is_some());
    e.keys(&parse(" "));
    assert!(!e.options.number, "straight away");
    e.keys(&parse(&format!("gg{}ll", to("tabstop"))));
    assert_eq!(e.options.tab_stop, 6);
    e.keys(&parse("h"));
    assert_eq!(e.options.tab_stop, 5);
    assert_eq!(e.text(), "text", "keys went to the options, not the text");
}

#[test]
fn leaving_without_changes_just_closes() {
    let mut e = ed("text");
    e.ex("options");
    e.keys(&parse("jjq"));
    assert!(e.settings().is_none());
}

#[test]
fn undo_puts_them_back_and_keep_keeps_them() {
    let mut e = ed("text");
    e.ex("options");
    e.keys(&parse(&format!(" gg{}l<Esc>", to("wrap"))));
    assert!(
        e.settings().is_some_and(|s| s.asking()),
        "something changed, so it asks"
    );
    e.keys(&parse("u"));
    assert!(e.settings().is_none());
    assert!(e.options.number && !e.options.wrap, "as they were");
    e.ex("options");
    e.keys(&parse(" qn"));
    assert!(!e.options.number, "kept for now");
}

#[test]
fn saving_writes_only_what_changed_to_the_config() {
    let path = temp("options-config");
    std::fs::write(&path, "\" mine\nset nu ts=8\nnnoremap Q dd\n").unwrap();
    let mut e = ed("text");
    e.set_config_path(path.clone());
    e.ex("options");
    e.keys(&parse(&format!(" gg{}l", to("wrap"))));
    e.keys(&parse("qy"));
    assert!(e.settings().is_none());
    let saved = std::fs::read_to_string(&path).unwrap();
    assert_eq!(saved, "\" mine\nset ts=8\nnnoremap Q dd\nset nonumber wrap\n");
    assert!(e.message().is_some_and(|m| m.text.starts_with("saved 2 options to")));
    // and it's read back as it was set
    let mut fresh = ed("text");
    assert!(fresh.apply_config(&saved).is_none());
    assert!(!fresh.options.number && fresh.options.wrap && fresh.options.tab_stop == 8);
}

fn screen(t: &Tvim) -> String {
    tinsel::with_color_mode(tinsel::ColorMode::None, || tinsel::app::snapshot(t, 100, 40).plain())
}

#[test]
fn numbers_stop_at_their_least_and_most() {
    let mut e = ed("text");
    e.ex("options");
    e.keys(&parse(&format!("gg{}h", to("textwidth"))));
    assert_eq!(e.options.text_width, 0, "already the least");
    e.keys(&parse(&format!("gg{}", to("scrolloff"))));
    e.keys(&parse(&"l".repeat(40)));
    assert_eq!(e.options.scroll_off, 30, "no further than the most");
    e.keys(&parse(&format!("gg{}", to("timeoutlen"))));
    let was = e.options.timeout_len;
    e.keys(&parse("l"));
    assert_eq!(e.options.timeout_len, was + 100, "a step of its own");
}

#[test]
fn esc_at_the_question_goes_back_to_the_options() {
    let mut e = ed("text");
    e.ex("options");
    e.keys(&parse(" q"));
    assert!(e.settings().is_some_and(|s| s.asking()));
    e.keys(&parse("<Esc>"));
    assert!(e.settings().is_some_and(|s| !s.asking()), "back to the list");
    assert!(!e.options.number, "with the change still made");
    e.keys(&parse(" q"));
    assert!(e.settings().is_none(), "changed back, so nothing to ask");
}

#[test]
fn the_question_says_what_changed_and_where_it_would_go() {
    let path = temp("options-ask");
    std::fs::write(&path, "").unwrap();
    let mut e = ed("text");
    e.set_config_path(path);
    e.ex("options");
    e.keys(&parse(" q"));
    let shown = screen(&Tvim::new(e));
    assert!(shown.contains("keep these?") && shown.contains("nonumber"), "{shown}");
    assert!(shown.contains("saving writes them to"), "{shown}");
    assert!(shown.contains("just for now") && shown.contains("undo them"), "{shown}");
}
