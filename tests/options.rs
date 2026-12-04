mod common;
use common::ed;
use tvim::keys::parse;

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
