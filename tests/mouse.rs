mod common;
use common::ed;
use tinsel::app::{App, Event, Mouse, MouseKind};
use tvim::keys::parse;
use tvim::ui::Tvim;
use tvim::{Mode, Pos};

const W: usize = 80;
const H: usize = 20;

// draws the app, as each frame does before the mouse reaches it, and gives the screen
fn shown(t: &Tvim) -> Vec<String> {
    tinsel::with_color_mode(tinsel::ColorMode::None, || {
        tinsel::app::snapshot(t, W, H)
            .plain()
            .lines()
            .map(String::from)
            .collect()
    })
}

// the cell where `text` first shows, counted in columns, not bytes
fn find(screen: &[String], text: &str) -> (usize, usize) {
    for (y, line) in screen.iter().enumerate() {
        if let Some(at) = line.find(text) {
            return (line[..at].chars().count(), y);
        }
    }
    panic!("{text:?} isn't shown:\n{}", screen.join("\n"));
}

fn mouse(t: &mut Tvim, kind: MouseKind, (x, y): (usize, usize)) {
    t.event(&Event::Mouse(Mouse::new(kind, x, y)));
}

#[test]
fn a_click_puts_the_cursor_where_it_lands() {
    let mut t = Tvim::new(ed("one\ntwo\nthree"));
    let (x, y) = find(&shown(&t), "three");
    mouse(&mut t, MouseKind::Click, (x + 2, y));
    assert_eq!(t.editor.cursor(), Pos::new(2, 2));
    let (x, y) = find(&shown(&t), "one");
    mouse(&mut t, MouseKind::Click, (x + 30, y));
    assert_eq!(t.editor.cursor(), Pos::new(0, 2), "past the end of a line is its end");
}

#[test]
fn a_drag_selects() {
    let mut t = Tvim::new(ed("one\ntwo\nthree"));
    let screen = shown(&t);
    let (x, y) = find(&screen, "one");
    mouse(&mut t, MouseKind::Click, (x, y));
    let (x, y) = find(&screen, "two");
    mouse(&mut t, MouseKind::Drag, (x + 1, y));
    mouse(&mut t, MouseKind::Release, (x + 1, y));
    assert_eq!(t.editor.mode(), Mode::Visual);
    t.editor.keys(&parse("d"));
    assert_eq!(t.editor.text(), "o\nthree");
}

#[test]
fn a_click_in_insert_mode_leaves_what_was_offered_behind() {
    let mut t = Tvim::new(ed("fo\nfoobar\n\n\n\n\n\n\n\nzzz"));
    t.editor.keys(&parse("A<C-n>"));
    assert!(t.editor.completion().is_some(), "words offered");
    let (x, y) = find(&shown(&t), "zzz");
    mouse(&mut t, MouseKind::Click, (x + 1, y));
    assert_eq!(t.editor.mode(), Mode::Insert, "typing carries on from there");
    assert!(t.editor.completion().is_none());
    t.editor.keys(&parse("<C-n><Esc>"));
    assert!(
        t.editor.text().starts_with("foobar\nfoobar\n"),
        "nothing taken between the word and the click:\n{}",
        t.editor.text()
    );
}

#[test]
fn a_click_into_another_window_in_insert_mode_finishes_the_insert() {
    let mut e = ed("left");
    e.keys(&parse(":vs<CR>"));
    let mut t = Tvim::new(e);
    let screen = shown(&t);
    let (_, y) = find(&screen, "left");
    let right = screen[y]
        .match_indices("left")
        .nth(1)
        .map(|(i, _)| screen[y][..i].chars().count())
        .expect("two windows");
    t.editor.keys(&parse("Ahi"));
    mouse(&mut t, MouseKind::Click, (right + 1, y));
    assert_eq!(t.editor.window_index(), 1);
    assert_eq!(t.editor.mode(), Mode::Normal);
    assert_eq!(t.editor.text(), "lefthi");
    t.editor.keys(&parse("."));
    assert_eq!(t.editor.text(), "lefthihi", "the insert is there for . to repeat");
}
