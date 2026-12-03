mod common;
use common::ed;
use tinsel::app::{Frame, Key, Mods};
use tvim::Mode;
use tvim::keys::parse;
use tvim::ui::draw;

#[test]
fn space_p_finds_what_to_do_by_name_and_does_it() {
    let mut e = ed("text");
    e.keys(&parse(" p"));
    assert!(e.palette().is_some());
    e.keys(&parse("zen<CR>"));
    assert!(e.palette().is_none());
    assert!(e.zen(), "zen mode, as Space z does it");
    assert_eq!(e.text(), "text", "nothing typed went in the text");
}

#[test]
fn a_command_that_wants_more_leaves_the_line_open() {
    let mut e = ed("text");
    e.keys(&parse(" p:edit<CR>"));
    assert_eq!(e.mode(), Mode::Command);
    assert_eq!(e.cmdline().text, "edit ");
}

#[test]
fn esc_closes_it_and_ctrl_shift_p_opens_it() {
    let mut e = ed("text");
    e.key(Key::Chord(Mods::CTRL | Mods::SHIFT, 'p'));
    assert!(e.palette().is_some());
    e.keys(&parse("x<Esc>"));
    assert!(e.palette().is_none());
    assert_eq!((e.text(), e.mode()), ("text".to_string(), Mode::Normal));
}

#[test]
fn it_shows_each_with_its_key() {
    let mut e = ed("text");
    e.keys(&parse(" pgit menu"));
    let shown = tinsel::with_color_mode(tinsel::ColorMode::None, || {
        let mut frame = Frame::new(80, 20);
        draw(&e, &mut frame);
        frame.snapshot().plain()
    });
    let listed = shown
        .lines()
        .filter(|l| l.contains("git menu"))
        .nth(1)
        .expect("listed below the query");
    assert!(listed.contains("␣ G"), "{shown}");
}
