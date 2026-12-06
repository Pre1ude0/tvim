mod common;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use common::temp;
use tinsel::app::{App, Event, Mouse, MouseKind};
use tvim::Editor;
use tvim::keys::parse;
use tvim::ui::Tvim;

const DAY: u64 = 86_400;

fn git(dir: &Path, args: &[&str], days_ago: Option<u64>) {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).args(args);
    if let Some(n) = days_ago {
        let when = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() - n * DAY;
        let date = format!("@{when} +0000");
        cmd.env("GIT_AUTHOR_DATE", &date).env("GIT_COMMITTER_DATE", &date);
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// the day `n` days ago, as the log counts them
fn day(n: u64) -> i64 {
    ((SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() - n * DAY) / DAY) as i64
}

// a repo where a.txt was made 40 days ago, changed twice 3 days ago, then renamed to b.txt
// yesterday, with other.txt beside it
fn repo(name: &str) -> PathBuf {
    let dir = temp(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"], None);
    git(&dir, &["config", "user.name", "Ada"], None);
    git(&dir, &["config", "user.email", "ada@example.com"], None);
    let commit = |file: &str, text: &str, msg: &str, days: u64| {
        std::fs::write(dir.join(file), text).unwrap();
        git(&dir, &["add", "-A"], None);
        git(&dir, &["commit", "-q", "-m", msg], Some(days));
    };
    commit("a.txt", "one\n", "start a", 40);
    commit("other.txt", "x\n", "other", 20);
    commit("a.txt", "one\ntwo\n", "add two", 3);
    commit("a.txt", "one\ntwo\nthree\n", "add three", 3);
    git(&dir, &["mv", "a.txt", "b.txt"], None);
    git(&dir, &["commit", "-q", "-m", "rename to b"], Some(1));
    tvim::paths::canonical(&dir).unwrap()
}

fn subjects(e: &Editor) -> Vec<String> {
    e.glog().unwrap().commits().iter().map(|c| c.subject.clone()).collect()
}

#[test]
fn a_files_history_follows_it_through_a_rename() {
    let root = repo("glog-file");
    let mut e = Editor::open(&root.join("b.txt")).unwrap();
    e.ex("Glog");
    e.wait_for_glog();
    assert_eq!(subjects(&e), ["rename to b", "add three", "add two", "start a"]);
    let g = e.glog().unwrap();
    assert_eq!(g.name(), "b.txt");
    assert_eq!(g.commits()[3].path.as_deref(), Some("a.txt"), "where it was then");
    assert_eq!(g.days().get(&day(3)), Some(&2), "two commits that day");
    assert!(
        g.peek()
            .is_some_and(|(lines, _)| lines.iter().any(|l| l.contains("rename")))
    );
}

#[test]
fn a_file_whose_name_git_would_quote_shows_what_changed() {
    let dir = temp("glog-quoted");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"], None);
    git(&dir, &["config", "user.name", "Ada"], None);
    git(&dir, &["config", "user.email", "ada@example.com"], None);
    for text in ["one\n", "one\ntwo\n"] {
        std::fs::write(dir.join("café.txt"), text).unwrap();
        git(&dir, &["add", "-A"], None);
        git(&dir, &["commit", "-q", "-m", "change"], Some(1));
    }
    let root = tvim::paths::canonical(&dir).unwrap();
    let mut e = Editor::open(&root.join("café.txt")).unwrap();
    e.ex("Glog");
    e.wait_for_glog();
    let g = e.glog().unwrap();
    assert_eq!(g.commits()[0].path.as_deref(), Some("café.txt"));
    let (lines, _) = g.peek().expect("what the last change changed");
    assert!(lines.iter().any(|l| l == "+two"), "{lines:?}");
}

#[test]
fn a_commit_from_before_a_rename_shows_what_it_changed() {
    let root = repo("glog-peek-rename");
    let mut e = Editor::open(&root.join("b.txt")).unwrap();
    e.ex("Glog");
    e.wait_for_glog();
    e.keys(&parse("jj"));
    e.wait_for_glog();
    let (lines, _) = e.glog().unwrap().peek().expect("what add two changed");
    assert!(lines.iter().any(|l| l == "+two"), "{lines:?}");
}

#[test]
fn the_wheel_and_keys_move_through_commits_and_scroll_what_changed() {
    let root = repo("glog-wheel");
    let mut e = Editor::open(&root.join("b.txt")).unwrap();
    e.ex("Glog");
    e.wait_for_glog();
    let mut t = Tvim::new(e);
    let screen = tinsel::with_color_mode(tinsel::ColorMode::None, || tinsel::app::snapshot(&t, 130, 34).plain());
    let (y, line) = screen
        .lines()
        .enumerate()
        .find(|(_, l)| l.contains("add three"))
        .expect("listed");
    let x = line.find("add three").map(|b| line[..b].chars().count()).unwrap();
    let at = |t: &Tvim| t.editor.glog().unwrap().selected();
    let wheel = |t: &mut Tvim, kind| t.event(&Event::Mouse(Mouse::new(kind, x, y)));
    wheel(&mut t, MouseKind::ScrollDown);
    wheel(&mut t, MouseKind::ScrollDown);
    assert_eq!(at(&t), 2);
    wheel(&mut t, MouseKind::ScrollUp);
    assert_eq!(at(&t), 1);
    for _ in 0..3 {
        wheel(&mut t, MouseKind::ScrollUp);
    }
    assert_eq!(at(&t), 0, "no further than the newest");

    let e = &mut t.editor;
    e.keys(&parse("G"));
    assert_eq!(e.glog().unwrap().selected(), 3, "the oldest");
    e.keys(&parse("g"));
    assert_eq!(e.glog().unwrap().selected(), 0);
    e.wait_for_glog();
    let scroll = |e: &Editor| e.glog().unwrap().peek().map(|(_, s)| s);
    e.keys(&parse("J"));
    assert_eq!(scroll(e), Some(3));
    e.keys(&parse("<PageDown>"));
    assert_eq!(scroll(e), Some(13));
    e.keys(&parse("K<C-u>"));
    assert_eq!(scroll(e), Some(0));
    e.keys(&parse("K"));
    assert_eq!(scroll(e), Some(0), "no further than the top");
}

#[test]
fn keys_move_through_commits_and_days() {
    let root = repo("glog-keys");
    let mut e = Editor::open(&root.join("b.txt")).unwrap();
    e.ex("Glog");
    e.wait_for_glog();
    let at = |e: &Editor| e.glog().unwrap().selected();
    e.keys(&parse("j"));
    assert_eq!(at(&e), 1);
    e.keys(&parse("h"));
    assert_eq!(at(&e), 3, "the next older day with commits, past the second that day");
    e.keys(&parse("l"));
    assert_eq!(at(&e), 1, "the newest commit on the next newer day");
    e.keys(&parse("q"));
    assert!(e.glog().is_none());
}

#[test]
fn enter_compares_the_file_as_it_was_then() {
    let root = repo("glog-enter");
    let mut e = Editor::open(&root.join("b.txt")).unwrap();
    e.ex("Glog");
    e.wait_for_glog();
    e.keys(&parse("jj<CR>"));
    assert!(e.glog().is_none());
    assert_eq!(e.window_count(), 2, "beside it");
    e.keys(&parse("<C-w>h"));
    assert_eq!(e.text(), "one\ntwo", "a.txt as of add two");
    assert!(e.file().path.is_none(), "an old version, not a file to write");
}

#[test]
fn glog_bang_is_the_whole_repo() {
    let root = repo("glog-repo");
    let mut e = Editor::open(&root.join("b.txt")).unwrap();
    e.ex("Glog!");
    e.wait_for_glog();
    assert_eq!(subjects(&e).len(), 5);
    assert!(e.glog().unwrap().whole_repo());
    e.keys(&parse("<CR>"));
    assert!(e.glog().is_some(), "nothing to compare a whole commit with");
    let mut e = Editor::new();
    e.explore(&root);
    e.open_glog(true);
    e.wait_for_glog();
    assert_eq!(
        subjects(&e).len(),
        5,
        "the repo the sidebar's in, as tvim --glog folder opens"
    );
}

#[test]
fn outside_a_repo_it_says_so() {
    let dir = temp("glog-none");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("loose.txt"), "x\n").unwrap();
    let mut e = Editor::open(&dir.join("loose.txt")).unwrap();
    e.ex("Glog");
    assert!(e.glog().is_none());
    assert!(
        e.message()
            .is_some_and(|m| m.error && m.text.contains("not in a git repository"))
    );
}

#[test]
fn the_year_shows_the_days_and_a_click_picks_one() {
    let root = repo("glog-click");
    let mut e = Editor::open(&root.join("b.txt")).unwrap();
    e.ex("Glog");
    e.wait_for_glog();
    let mut t = Tvim::new(e);
    let shown =
        |t: &Tvim| tinsel::with_color_mode(tinsel::ColorMode::None, || tinsel::app::snapshot(t, 130, 34).plain());
    let screen = shown(&t);
    assert!(
        screen.contains("history of b.txt") && screen.contains("4 commits"),
        "{screen}"
    );
    assert_eq!(screen.matches('◆').count(), 1, "the chosen commit's day:\n{screen}");
    assert_eq!(screen.matches('■').count(), 2, "the other days with commits:\n{screen}");
    // the oldest commit's day: the first ■ to the left of the others
    let (y, x) = screen
        .lines()
        .enumerate()
        .flat_map(|(y, l)| {
            l.chars()
                .enumerate()
                .filter(|(_, c)| *c == '■')
                .map(move |(x, _)| (y, x))
        })
        .min_by_key(|&(_, x)| x)
        .unwrap();
    t.event(&Event::Mouse(Mouse::new(MouseKind::Click, x, y)));
    assert_eq!(t.editor.glog().unwrap().selected(), 3, "start a, 40 days ago");
    assert!(shown(&t).contains("start a"));
}
