mod common;
use common::{ed, temp};
use tinsel::app::{App, Event, Mouse, MouseKind};
use tvim::keys::parse;
use tvim::ui::Tvim;
use tvim::{Editor, Mode, Pos};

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
fn a_click_and_the_wheel_work_in_zen() {
    let text: String = (0..60).map(|i| format!("line {i}\n")).collect();
    let mut t = Tvim::new(ed(&text));
    t.editor.keys(&parse(":zen<CR>"));
    assert!(t.editor.zen());
    let (x, y) = find(&shown(&t), "line 3");
    mouse(&mut t, MouseKind::Click, (x + 2, y));
    assert_eq!(t.editor.cursor(), Pos::new(3, 2));
    mouse(&mut t, MouseKind::ScrollDown, (x, y));
    assert!(t.editor.top() > 0, "the wheel scrolls");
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
fn the_wheel_scrolls() {
    let lines: Vec<String> = (1..=100).map(|n| format!("line {n}")).collect();
    let mut t = Tvim::new(ed(&lines.join("\n")));
    let at = find(&shown(&t), "line 1");
    for _ in 0..5 {
        mouse(&mut t, MouseKind::ScrollDown, at);
    }
    let screen = shown(&t);
    assert!(!screen.iter().any(|l| l.contains("line 2 ")), "{}", screen.join("\n"));
    assert!(t.editor.cursor().row > 0, "the cursor kept in view");
}

#[test]
fn windows_are_clicked_into_and_the_line_between_dragged() {
    let mut e = ed("left\n");
    e.keys(&parse(":vs<CR>"));
    let mut t = Tvim::new(e);
    assert_eq!(t.editor.window_index(), 0);
    let screen = shown(&t);
    let (x, y) = find(&screen, "left");
    let right = screen[y][..]
        .chars()
        .skip(x + 4)
        .collect::<String>()
        .find("left")
        .unwrap()
        + x
        + 4;
    mouse(&mut t, MouseKind::Click, (right, y));
    assert_eq!(t.editor.window_index(), 1, "the right window has the keys");

    // the line between them, on the row where the text is
    let line = screen[y].chars().position(|c| c == '│').expect("a line between");
    mouse(&mut t, MouseKind::Click, (line, y));
    mouse(&mut t, MouseKind::Drag, (line - 10, y));
    mouse(&mut t, MouseKind::Release, (line - 10, y));
    let after = shown(&t);
    assert_eq!(
        after[y].chars().position(|c| c == '│'),
        Some(line - 10),
        "{}",
        after.join("\n")
    );
}

#[test]
fn a_click_on_a_tab_switches_to_that_file() {
    let dir = temp("mouse-tabs");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("first.txt"), "1\n").unwrap();
    std::fs::write(dir.join("second.txt"), "2\n").unwrap();
    let mut e = Editor::open(&dir.join("first.txt")).unwrap();
    e.keys(&parse(&format!(":e {}<CR>", dir.join("second.txt").display())));
    let mut t = Tvim::new(e);
    assert_eq!(t.editor.text(), "2");
    let at = find(&shown(&t), "first.txt");
    mouse(&mut t, MouseKind::Click, at);
    assert_eq!(t.editor.text(), "1");
}

#[test]
fn a_click_in_the_sidebar_opens_what_it_lands_on() {
    let root = temp("mouse-side");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(root.join("sub/inner.txt"), "inside\n").unwrap();
    let mut e = Editor::new();
    e.explore(&tvim::paths::canonical(&root).unwrap());
    let mut t = Tvim::new(e);
    let at = find(&shown(&t), "sub");
    mouse(&mut t, MouseKind::Click, at);
    let at = find(&shown(&t), "inner.txt");
    mouse(&mut t, MouseKind::Click, at);
    assert_eq!(t.editor.text(), "inside");
    assert!(!t.editor.explorer_focused(), "the file has the keys");
}

#[test]
fn the_sidebar_is_as_wide_as_its_edge_is_dragged() {
    let root = temp("mouse-edge");
    std::fs::create_dir_all(&root).unwrap();
    let mut e = Editor::new();
    e.explore(&root);
    let mut t = Tvim::new(e);
    let screen = shown(&t);
    let edge = screen[2].chars().position(|c| c == '┊').expect("ruled off");
    mouse(&mut t, MouseKind::Click, (edge, 2));
    mouse(&mut t, MouseKind::Drag, (edge + 6, 2));
    mouse(&mut t, MouseKind::Release, (edge + 6, 2));
    let after = shown(&t);
    assert_eq!(after[2].chars().position(|c| c == '┊'), Some(edge + 6));
}

#[test]
fn the_wheel_stops_with_the_last_line_at_the_bottom() {
    let lines: Vec<String> = (1..=100).map(|n| format!("line {n}")).collect();
    let mut t = Tvim::new(ed(&lines.join("\n")));
    let at = find(&shown(&t), "line 1");
    for _ in 0..60 {
        mouse(&mut t, MouseKind::ScrollDown, at);
    }
    let screen = shown(&t);
    let last = screen
        .iter()
        .position(|l| l.contains("line 100"))
        .expect("the last line shows");
    assert!(
        screen[last + 1..].iter().all(|l| !l.contains("line ")),
        "nothing under it"
    );
    assert!(
        screen.iter().any(|l| l.ends_with("line 90")),
        "a window of lines, not one:\n{}",
        screen.join("\n")
    );
    let short = ed("one\ntwo");
    let mut t = Tvim::new(short);
    let at = find(&shown(&t), "one");
    mouse(&mut t, MouseKind::ScrollDown, at);
    assert!(
        shown(&t).iter().any(|l| l.contains("one")),
        "a file that fits doesn't scroll"
    );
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
fn a_click_on_a_tab_in_insert_mode_finishes_the_insert() {
    let dir = temp("mouse-tabs-insert");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("first.txt"), "1\n").unwrap();
    std::fs::write(dir.join("second.txt"), "2\n").unwrap();
    let mut e = Editor::open(&dir.join("first.txt")).unwrap();
    e.keys(&parse(&format!(":e {}<CR>", dir.join("second.txt").display())));
    let mut t = Tvim::new(e);
    t.editor.keys(&parse("ihi "));
    let at = find(&shown(&t), "first.txt");
    mouse(&mut t, MouseKind::Click, at);
    assert_eq!(t.editor.mode(), Mode::Normal);
    t.editor.keys(&parse("."));
    assert_eq!(t.editor.text(), "hi 1", "the insert is there for . to repeat");
}

#[test]
fn the_wheel_scrolls_the_window_under_it_while_the_sidebar_has_the_keys() {
    let root = temp("mouse-wheel-side");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let lines: Vec<String> = (1..=100).map(|n| format!("L{n:03}")).collect();
    std::fs::write(root.join("long.txt"), lines.join("\n")).unwrap();
    let root = tvim::paths::canonical(&root).unwrap();
    let mut e = Editor::open(&root.join("long.txt")).unwrap();
    e.keys(&parse(":vs<CR>"));
    e.explore(&root);
    let mut t = Tvim::new(e);
    assert!(t.editor.explorer_focused());
    let screen = shown(&t);
    let (_, y) = find(&screen, "L001");
    let xs: Vec<usize> = screen[y]
        .match_indices("L001")
        .map(|(i, _)| screen[y][..i].chars().count())
        .collect();
    assert_eq!(xs.len(), 2, "both windows at the top:\n{}", screen.join("\n"));
    for _ in 0..5 {
        mouse(&mut t, MouseKind::ScrollDown, (xs[1], y));
    }
    let after = shown(&t);
    let row: &str = &after[y];
    assert_eq!(
        row.match_indices("L001")
            .map(|(i, _)| row[..i].chars().count())
            .collect::<Vec<_>>(),
        [xs[0]],
        "the right window scrolled and the left didn't:\n{}",
        after.join("\n")
    );
    assert!(t.editor.explorer_focused(), "the sidebar keeps the keys");
}

#[test]
fn the_wheel_over_another_window_scrolls_it_and_typing_carries_on() {
    let lines: Vec<String> = (1..=100).map(|n| format!("L{n:03}")).collect();
    let mut e = ed(&lines.join("\n"));
    e.keys(&parse(":vs<CR>ihi "));
    let mut t = Tvim::new(e);
    let screen = shown(&t);
    let (_, y) = find(&screen, "L002");
    let right = screen[y].rfind("L002").map(|i| screen[y][..i].chars().count()).unwrap();
    for _ in 0..5 {
        mouse(&mut t, MouseKind::ScrollDown, (right, y));
    }
    let after = shown(&t);
    assert_eq!(
        after[y].matches("L002").count(),
        1,
        "the right window scrolled:\n{}",
        after.join("\n")
    );
    assert_eq!(t.editor.mode(), Mode::Insert);
    t.editor.keys(&parse("there<Esc>"));
    assert!(t.editor.text().starts_with("hi thereL001\n"), "{}", t.editor.text());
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

#[test]
fn the_title_of_the_lower_window_drags_the_line_between() {
    let mut e = ed("top");
    e.keys(&parse(":sp<CR>"));
    let mut t = Tvim::new(e);
    let rows = |screen: &[String]| -> Vec<usize> {
        screen
            .iter()
            .enumerate()
            .filter(|(_, l)| l.contains("top"))
            .map(|(y, _)| y)
            .collect()
    };
    let before = rows(&shown(&t));
    assert_eq!(before.len(), 2, "two windows");
    let title = before[1] - 1;
    mouse(&mut t, MouseKind::Click, (10, title));
    mouse(&mut t, MouseKind::Drag, (10, title - 3));
    mouse(&mut t, MouseKind::Release, (10, title - 3));
    let screen = shown(&t);
    assert_eq!(rows(&screen), [before[0], before[1] - 3], "{}", screen.join("\n"));
}
