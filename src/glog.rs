//! :Glog, a file's history: every commit that touched it, newest first, what each changed,
//! and a year of days tinted by how many commits there were. Without a file, the whole
//! repo's. Git runs on another thread so it opens straight away and fills in.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tinsel::app::{Date, Job, Key};

use crate::git::git;

// the most commits read, and the most lines of a commit's diff kept
const MOST: usize = 2000;
const MAX_LINES: usize = 3000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub subject: String,
    pub author: String,
    // when, as git says it: 3 days ago
    pub ago: String,
    // the day it was made, counted from 1970-01-01
    pub day: i64,
    // where the file was in it, which a rename since changes
    pub path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Want {
    Nothing,
    Close,
    // the file as it was in this commit, beside it and compared
    Compare { id: String, path: String },
}

pub struct Glog {
    root: PathBuf,
    // the file's path in the repo, or None for the whole repo
    path: Option<String>,
    commits: Vec<Commit>,
    loaded: bool,
    selected: usize,
    peek_scroll: usize,
    job: Option<Job<Vec<Commit>>>,
    peeks: HashMap<String, Vec<String>>,
    peek: Option<Job<(String, Vec<String>)>>,
    today: i64,
}

impl Glog {
    /// The history of `file`, or of the repo `dir` is in. An error if it isn't in one.
    pub fn open(file: Option<&Path>, dir: &Path, today: i64) -> Result<Glog, String> {
        let top = match git(dir, &["rev-parse", "--show-toplevel"]) {
            Some((0, out)) => PathBuf::from(String::from_utf8_lossy(&out).trim()),
            _ => return Err("not in a git repository".into()),
        };
        let root = crate::paths::canonical(&top).unwrap_or(top);
        let path = file.and_then(|f| crate::paths::canonical(f).ok()).and_then(|f| {
            f.strip_prefix(&root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
        });
        if file.is_some() && path.is_none() {
            return Err("this file isn't in the repository".into());
        }
        let (r, p) = (root.clone(), path.clone());
        Ok(Glog {
            root,
            path,
            commits: Vec::new(),
            loaded: false,
            selected: 0,
            peek_scroll: 0,
            job: Some(Job::spawn(move || read(&r, p.as_deref()))),
            peeks: HashMap::new(),
            peek: None,
            today,
        })
    }

    /// The file's name, or the repo's.
    pub fn name(&self) -> String {
        let whole = self
            .path
            .as_deref()
            .unwrap_or_else(|| self.root.file_name().and_then(|n| n.to_str()).unwrap_or("repository"));
        whole.rsplit('/').next().unwrap_or(whole).to_string()
    }

    pub fn whole_repo(&self) -> bool {
        self.path.is_none()
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    pub fn commits(&self) -> &[Commit] {
        &self.commits
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn today(&self) -> i64 {
        self.today
    }

    /// How many commits there were on each day.
    pub fn days(&self) -> HashMap<i64, usize> {
        let mut out = HashMap::new();
        for c in &self.commits {
            *out.entry(c.day).or_insert(0) += 1;
        }
        out
    }

    /// What the chosen commit changed, once git's said, and how far it's scrolled.
    pub fn peek(&self) -> Option<(&[String], usize)> {
        let c = self.commits.get(self.selected)?;
        self.peeks.get(&c.id).map(|l| (l.as_slice(), self.peek_scroll))
    }

    /// Picks up what git has found. True if anything changed.
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        if let Some(found) = self.job.as_mut().and_then(Job::poll) {
            self.commits = found;
            self.loaded = true;
            self.job = None;
            changed = true;
        }
        if let Some((id, lines)) = self.peek.as_mut().and_then(Job::poll) {
            self.peeks.insert(id, lines);
            self.peek = None;
            changed = true;
        }
        self.ask_peek();
        changed
    }

    // asks git what the chosen commit changed, unless it's known or being asked
    fn ask_peek(&mut self) {
        let Some(c) = self.commits.get(self.selected) else {
            return;
        };
        if self.peek.is_some() || self.peeks.contains_key(&c.id) {
            return;
        }
        // where the file was in that commit, which a rename since changes
        let path = self.path.as_ref().map(|p| c.path.clone().unwrap_or_else(|| p.clone()));
        let (root, id) = (self.root.clone(), c.id.clone());
        self.peek = Some(Job::spawn(move || {
            let lines = show(&root, &id, path.as_deref());
            (id, lines)
        }));
    }

    pub fn select(&mut self, index: usize) {
        if index < self.commits.len() && index != self.selected {
            self.selected = index;
            self.peek_scroll = 0;
            self.ask_peek();
        }
    }

    /// The newest commit on `day`, if there was one.
    pub fn select_day(&mut self, day: i64) {
        if let Some(i) = self.commits.iter().position(|c| c.day == day) {
            self.select(i);
        }
    }

    // the newest commit on the next day with any, older (further down) or newer
    fn step_day(&mut self, older: bool) {
        let Some(day) = self.commits.get(self.selected).map(|c| c.day) else {
            return;
        };
        let found = if older {
            self.commits.iter().position(|c| c.day < day)
        } else {
            let newer = self.commits[..self.selected].iter().rposition(|c| c.day > day);
            newer.map(|i| {
                self.commits
                    .iter()
                    .position(|c| c.day == self.commits[i].day)
                    .unwrap_or(i)
            })
        };
        if let Some(i) = found {
            self.select(i);
        }
    }

    pub fn key(&mut self, key: Key) -> Want {
        let last = self.commits.len().saturating_sub(1);
        match key {
            Key::Esc | Key::Char('q') | Key::Ctrl('c') => return Want::Close,
            Key::Char('j') | Key::Down | Key::Ctrl('n') => self.select((self.selected + 1).min(last)),
            Key::Char('k') | Key::Up | Key::Ctrl('p') => self.select(self.selected.saturating_sub(1)),
            Key::Char('g') | Key::Home => self.select(0),
            Key::Char('G') | Key::End => self.select(last),
            Key::Char('h') | Key::Left => self.step_day(true),
            Key::Char('l') | Key::Right => self.step_day(false),
            Key::Char('J') => self.peek_scroll += 3,
            Key::Char('K') => self.peek_scroll = self.peek_scroll.saturating_sub(3),
            Key::PageDown | Key::Ctrl('d') => self.peek_scroll += 10,
            Key::PageUp | Key::Ctrl('u') => self.peek_scroll = self.peek_scroll.saturating_sub(10),
            Key::Enter => {
                if let (Some(c), Some(path)) = (self.commits.get(self.selected), &self.path) {
                    let path = c.path.clone().unwrap_or_else(|| path.clone());
                    return Want::Compare { id: c.id.clone(), path };
                }
            }
            _ => {}
        }
        Want::Nothing
    }

    /// The file as it was in commit `id`, at `path` in the repo.
    pub fn file_at(&self, id: &str, path: &str) -> Result<Vec<String>, String> {
        match plain_git(&self.root, &["show", &format!("{id}:{path}")]) {
            Some((0, out)) => Ok(String::from_utf8_lossy(&out).lines().map(str::to_string).collect()),
            _ => Err(format!("git couldn't show {path} as of {id}")),
        }
    }
}

// every commit to `path` (following it through renames), or to the repo, newest first
fn read(root: &Path, path: Option<&str>) -> Vec<Commit> {
    let most = format!("-n{MOST}");
    let format = "--format=%x1e%h%x1f%an%x1f%ar%x1f%ad%x1f%s";
    let mut args = vec!["log", &most, format, "--date=short"];
    if let Some(p) = path {
        args.extend(["--follow", "--name-only", "--", p]);
    }
    let out = plain_git(root, &args).map(|(_, o)| String::from_utf8_lossy(&o).into_owned());
    parse(&out.unwrap_or_default())
}

// paths as they are, not quoted, and no colours, whatever the user's git config says
fn plain_git(root: &Path, args: &[&str]) -> Option<(i32, Vec<u8>)> {
    let plain = [
        "-c",
        "core.quotepath=false",
        "-c",
        "color.ui=never",
        "-c",
        "color.diff=never",
    ];
    git(root, &[&plain[..], args].concat())
}

/// git log's output, each commit after a record separator, its fields after unit
/// separators, and with --name-only the file's path on a line after.
pub fn parse(out: &str) -> Vec<Commit> {
    out.split('\x1e')
        .filter_map(|record| {
            let mut lines = record.lines();
            let mut f = lines.next()?.split('\x1f');
            let (id, author, ago, date) = (f.next()?, f.next()?, f.next()?, f.next()?);
            let subject = f.next().unwrap_or("");
            let path = lines.map(str::trim).find(|l| !l.is_empty()).map(str::to_string);
            Some(Commit {
                id: id.to_string(),
                subject: subject.to_string(),
                author: author.to_string(),
                ago: ago.to_string(),
                day: day_of(date)?,
                path,
            })
        })
        .collect()
}

// what commit `id` changed in `path`, following it back through renames, or all it changed
fn show(root: &Path, id: &str, path: Option<&str>) -> Vec<String> {
    let out = match path {
        Some(p) => plain_git(
            root,
            &["log", "-1", "--follow", "-p", "--format=", "--no-ext-diff", id, "--", p],
        ),
        None => plain_git(root, &["show", "--stat", "--format=medium", "--no-ext-diff", id]),
    };
    let text = out
        .map(|(_, o)| String::from_utf8_lossy(&o).into_owned())
        .unwrap_or_default();
    text.lines()
        .filter(|l| !l.starts_with("diff --git") && !l.starts_with("index "))
        .map(|l| l.replace('\t', "    "))
        .take(MAX_LINES)
        .collect()
}

/// `2026-12-04` as days from 1970-01-01.
pub fn day_of(date: &str) -> Option<i64> {
    date.trim().parse::<Date>().ok().map(Date::unix_days)
}

/// Today, as days from 1970-01-01.
pub fn today() -> i64 {
    Date::today().unix_days()
}

/// The date `day` days from 1970-01-01.
pub fn date_of(day: i64) -> Date {
    Date::from_unix_days(day).unwrap_or_else(Date::today)
}

/// The month (1 to 12) day `day` is in.
pub fn month_of(day: i64) -> u32 {
    u32::from(date_of(day).month())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_count_from_1970() {
        assert_eq!(day_of("1970-01-01"), Some(0));
        assert_eq!(day_of("2000-03-01"), Some(11_017));
        assert_eq!(day_of("2026-12-04"), Some(20_791));
        assert_eq!(day_of("2026-13-01"), None);
        assert_eq!(day_of("2026-02-30"), None, "no such day");
        assert_eq!(date_of(20_791), Date::new(2026, 12, 4).unwrap());
        assert_eq!(month_of(20_791), 12);
        assert_eq!(month_of(day_of("2024-02-29").unwrap()), 2);
    }

    #[test]
    fn the_log_is_read_with_each_commits_path() {
        let out = "\x1e4b1a02a\x1fshiv\x1f1 day ago\x1f2026-12-04\x1ffeat: tutor\n\nsrc/tutor.rs\n\
                   \x1e2f5883a\x1fshiv\x1f2 days ago\x1f2026-12-03\x1ffix: help\n\nsrc/old.rs\n";
        let commits = parse(out);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].subject, "feat: tutor");
        assert_eq!(commits[0].day, 20_791);
        assert_eq!(commits[1].path.as_deref(), Some("src/old.rs"), "where it was then");
        assert_eq!(parse("\x1eabc\x1fme\x1fnow\x1f2026-01-01\x1fno path\n")[0].path, None);
    }
}
