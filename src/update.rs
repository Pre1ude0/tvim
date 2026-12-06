//! Keeping tvim up to date: how it was installed, whether a newer release is available, and for an
//! install by install.sh, updating it in place: download, unpack and swap the binary, shown as
//! the TVIM logo turning from grey to pink a block at a time.
//!
//! A check runs in the background at most once a day and keeps what it found in the state
//! folder, so the next launch can offer it without waiting on the network. Checks ask GitHub
//! with curl, which install.sh needs too, so tvim itself needs no HTTP of its own.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tinsel::{Block, Card, Region, bold, mix, paint, palette};

const RELEASES: &str = "https://github.com/borhara/tvim/releases";
const DAY: u64 = 24 * 60 * 60;

/// How this tvim was installed, which decides how it's updated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Install {
    /// By install.sh, into this folder, where it can update itself.
    Script(PathBuf),
    Homebrew,
    Cargo,
    /// Some way tvim can't tell, in a folder it can't write to, like a package manager's.
    Elsewhere,
    /// Built from a checkout, which updates with the code.
    Dev,
}

impl Install {
    /// How the binary at `exe` was installed, given the folder cargo installs binaries into.
    pub fn of(exe: &Path, cargo_bin: Option<&Path>) -> Install {
        let has = |name: &str| exe.components().any(|c| c.as_os_str() == name);
        if has("Cellar") {
            Install::Homebrew
        } else if cargo_bin.is_some_and(|bin| exe.starts_with(bin)) {
            Install::Cargo
        } else if has("target") {
            Install::Dev
        } else if !cfg!(unix) {
            // install.sh doesn't run there, so cargo is the only other way in
            Install::Cargo
        } else {
            exe.parent()
                .map_or(Install::Dev, |dir| Install::Script(dir.to_path_buf()))
        }
    }

    /// This tvim's, from where its binary really is: Homebrew's `bin` links into its Cellar.
    pub fn current() -> Install {
        let real = |p: PathBuf| p.canonicalize().unwrap_or(p);
        let cargo_bin = std::env::var_os("CARGO_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo")))
            .map(|home| real(home.join("bin")));
        match std::env::current_exe() {
            Ok(exe) => match Install::of(&real(exe), cargo_bin.as_deref()) {
                Install::Script(dir) if !writable(&dir) => Install::Elsewhere,
                install => install,
            },
            Err(_) => Install::Dev,
        }
    }

    /// The news of a newer version, for an install tvim can't update itself.
    fn news(&self, latest: &str) -> String {
        match self {
            Install::Dev => {
                format!("tvim v{latest} is available; this one was built from a checkout, so pull and build again")
            }
            Install::Elsewhere => format!("tvim v{latest} is available: update it the way you installed it"),
            install => format!(
                "tvim v{latest} is available: run {}",
                install.command().unwrap_or_default()
            ),
        }
    }

    /// What to run to update, when tvim can't update itself.
    pub fn command(&self) -> Option<&'static str> {
        match self {
            Install::Homebrew => Some("brew upgrade tvim"),
            Install::Cargo => Some("cargo install tvim"),
            _ => None,
        }
    }
}

/// Whether tvim could put a new binary in `dir`.
fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".tvim-update-{}", std::process::id()));
    let wrote = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    wrote
}

/// The release archive for this machine, named as install.sh and the release script name them.
pub fn archive(arch: &str, os: &str) -> Option<String> {
    let arch = match arch {
        "aarch64" | "x86_64" => arch,
        _ => return None,
    };
    let os = match os {
        "macos" => "apple-darwin",
        "linux" => "unknown-linux-musl",
        _ => return None,
    };
    Some(format!("tvim-{arch}-{os}.tar.gz"))
}

/// Whether `latest` is a later version than `current`, both as in 1.4.0 or 1.5.0-rc.1, ordered
/// as semver orders them: 1.5.0-rc.1 comes before 1.5.0-rc.2, and both before 1.5.0, so a
/// pre-release is offered the release it led up to.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (Version::parse(latest), Version::parse(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

/// A part of a pre-release's tag, as rc or 1 in rc.1. Numbers come before words, as in semver,
/// which the order of the variants gives.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Tag<'a> {
    Number(u64),
    Word(&'a str),
}

#[derive(PartialEq, Eq)]
struct Version<'a> {
    numbers: Vec<u64>,
    /// Empty for a release.
    pre: Vec<Tag<'a>>,
}

impl<'a> Version<'a> {
    fn parse(text: &'a str) -> Option<Self> {
        // build metadata, after a +, has no say in the order
        let text = text.split_once('+').map_or(text, |(v, _)| v);
        let (numbers, pre) = match text.split_once('-') {
            Some((numbers, pre)) => (numbers, Some(pre)),
            None => (text, None),
        };
        let numbers = numbers
            .split('.')
            .map(|n| n.parse::<u64>().ok())
            .collect::<Option<Vec<_>>>()?;
        let pre = match pre {
            None => Vec::new(),
            Some(pre) => pre
                .split('.')
                .map(|part| match part.parse::<u64>() {
                    Ok(n) => Some(Tag::Number(n)),
                    Err(_) if !part.is_empty() => Some(Tag::Word(part)),
                    Err(_) => None,
                })
                .collect::<Option<Vec<_>>>()?,
        };
        Some(Version { numbers, pre })
    }
}

impl PartialOrd for Version<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version<'_> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // a release comes after its pre-releases; between two pre-releases, part by part
        let pre = match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => std::cmp::Ordering::Equal,
            (true, false) => std::cmp::Ordering::Greater,
            (false, true) => std::cmp::Ordering::Less,
            (false, false) => self.pre.cmp(&other.pre),
        };
        self.numbers.cmp(&other.numbers).then(pre)
    }
}

/// The version a link to the latest release lands on, as in `…/releases/tag/v1.4.0`.
pub fn version_in(url: &str) -> Option<String> {
    let version = url.trim().rsplit_once("/releases/tag/v")?.1;
    let numbers = version
        .split('.')
        .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    numbers.then(|| version.to_string())
}

/// The latest release's version, from GitHub, or None offline or without curl.
pub fn latest() -> Option<String> {
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let out = Command::new("curl")
        .args(["-fsSL", "--max-time", "10", "-o", null, "-w", "%{url_effective}"])
        .arg(format!("{RELEASES}/latest"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| version_in(&String::from_utf8_lossy(&out.stdout)))?
}

/// What the checks have found, kept in the state folder between launches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// When GitHub was last asked, in seconds since 1970.
    pub checked: u64,
    pub latest: Option<String>,
    /// A version already offered and turned down, or told about, so it isn't brought up again.
    pub skipped: Option<String>,
}

impl State {
    fn path(dir: &Path) -> PathBuf {
        dir.join("update")
    }

    pub fn parse(text: &str) -> State {
        let mut state = State::default();
        for line in text.lines() {
            match line.split_once(' ') {
                Some(("checked", v)) => state.checked = v.parse().unwrap_or(0),
                Some(("latest", v)) => state.latest = Some(v.to_string()),
                Some(("skipped", v)) => state.skipped = Some(v.to_string()),
                _ => {}
            }
        }
        state
    }

    pub fn text(&self) -> String {
        let mut text = format!("checked {}\n", self.checked);
        for (key, value) in [("latest", &self.latest), ("skipped", &self.skipped)] {
            if let Some(v) = value {
                text.push_str(&format!("{key} {v}\n"));
            }
        }
        text
    }

    pub fn read(dir: &Path) -> State {
        std::fs::read_to_string(State::path(dir)).map_or_else(|_| State::default(), |t| State::parse(&t))
    }

    /// Written whole and then moved into place, so a tvim quitting midway leaves the old one.
    pub fn write(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let partial = dir.join(format!("update.{}", std::process::id()));
        std::fs::write(&partial, self.text())?;
        std::fs::rename(&partial, State::path(dir))
    }

    /// A version to bring up: later than `current`, and not turned down already.
    pub fn pending(&self, current: &str) -> Option<&str> {
        let latest = self.latest.as_deref()?;
        (is_newer(latest, current) && self.skipped.as_deref() != Some(latest)).then_some(latest)
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Asks GitHub for the latest version on another thread, unless it was asked in the last day,
/// and keeps the answer in `dir` for the next launch.
pub fn check_in_background(dir: &Path) {
    if now().saturating_sub(State::read(dir).checked) < DAY {
        return;
    }
    let dir = dir.to_path_buf();
    std::thread::spawn(move || {
        let Some(latest) = latest() else { return };
        let mut state = State::read(&dir);
        state.checked = now();
        state.latest = Some(latest);
        let _ = state.write(&dir);
    });
}

const LOGO: [&str; 5] = [
    "█████ █   █ ███ █   █",
    "  █   █   █  █  ██ ██",
    "  █   █   █  █  █ █ █",
    "  █    █ █   █  █   █",
    "  █     █   ███ █   █",
];

// the fastest a block turns pink, about a second for the whole logo
const BLOCK_STEP: Duration = Duration::from_millis(25);

/// The logo's blocks as (row, column), in the order they turn pink: column by column from the
/// left, top to bottom in each.
fn blocks() -> Vec<(usize, usize)> {
    let rows: Vec<Vec<char>> = LOGO.iter().map(|l| l.chars().collect()).collect();
    (0..rows[0].len())
        .flat_map(|x| (0..rows.len()).map(move |y| (y, x)))
        .filter(|&(y, x)| rows[y][x] == '█')
        .collect()
}

/// The logo's rows with the first `lit` blocks pink and the rest grey, the newest brightened
/// by `flash`, from 0 to 1. Blocks are two cells wide, or one on a narrow terminal.
fn logo(lit: usize, flash: f32) -> Vec<String> {
    let rows: Vec<Vec<char>> = LOGO.iter().map(|l| l.chars().collect()).collect();
    let mut order = vec![vec![None; rows[0].len()]; rows.len()];
    for (i, &(y, x)) in blocks().iter().enumerate() {
        order[y][x] = Some(i);
    }
    let wide = tinsel::terminal_width() >= 48;
    let (block, gap) = if wide { ("██", "  ") } else { ("█", " ") };
    let grey = mix(palette::TRACK, palette::MUTED, 0.35);
    order
        .iter()
        .map(|row| {
            let blocks: String = row
                .iter()
                .map(|at| match *at {
                    None => gap.to_string(),
                    Some(i) if i + 1 == lit => paint(mix(palette::ROSE, palette::SHINE, 0.7 * flash), block),
                    Some(i) if i < lit => paint(palette::ROSE, block),
                    Some(_) => paint(grey, block),
                })
                .collect();
            format!("  {blocks}")
        })
        .collect()
}

/// What's out, after a mark.
fn news(mark: &str, latest: &str, current: &str) -> String {
    format!(
        "  {mark} {}  {}",
        bold(&format!("tvim v{latest} is available")),
        paint(palette::MUTED, &format!("you have v{current}"))
    )
}

/// The news, for when nothing's asked.
fn announce(latest: &str, current: &str) {
    println!();
    println!("{}", news(&paint(palette::ROSE, "✦"), latest, current));
    println!();
}

/// Asks whether to update, under the grey logo. y or Enter is yes, n is no, and Esc, Ctrl-C or
/// no terminal is None.
fn ask(latest: &str, current: &str) -> Option<bool> {
    let terminal = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let Some(keys) = terminal.then(Keys::raw).flatten() else {
        announce(latest, current);
        return tinsel::prompt::confirm("Update now?", true).ok();
    };
    let (latest, current) = (latest.to_string(), current.to_string());
    println!();
    let region = Region::new(move || {
        let mut frame = Block::new();
        for row in logo(0, 0.0) {
            frame.push(row);
        }
        frame.push(String::new());
        frame.push(news(&paint(palette::ROSE, "✦"), &latest, &current));
        frame.push(format!(
            "  {} {}  {}",
            paint(palette::ROSE, "?"),
            bold("Update now?"),
            paint(palette::MUTED, "Y/n")
        ));
        frame
    });
    let choice = keys.answer();
    drop(keys);
    // cleared, so the update draws the logo in the same place
    region.finish();
    choice
}

/// The terminal taken out of line mode to read single keys, and put back when dropped.
struct Keys {
    saved: String,
}

impl Keys {
    /// Keys one at a time, unechoed, with Ctrl-C read as a key rather than ending tvim; None
    /// when stty can't do it.
    fn raw() -> Option<Keys> {
        let stty = |args: &[&str]| Command::new("stty").args(args).stdin(Stdio::inherit()).output().ok();
        let saved = stty(&["-g"]).filter(|o| o.status.success())?;
        let saved = String::from_utf8_lossy(&saved.stdout).trim().to_string();
        stty(&["-icanon", "-echo", "-isig", "min", "1"])
            .filter(|o| o.status.success())
            .map(|_| Keys { saved })
    }

    fn answer(&self) -> Option<bool> {
        use std::io::Read;
        let mut byte = [0u8];
        while std::io::stdin().read_exact(&mut byte).is_ok() {
            match byte[0] {
                b'y' | b'Y' | b'\r' | b'\n' => return Some(true),
                b'n' | b'N' => return Some(false),
                // Esc (and anything starting with it, like an arrow key), Ctrl-C, Ctrl-D, q
                0x1b | 0x03 | 0x04 | b'q' => return None,
                _ => {}
            }
        }
        None
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        let _ = Command::new("stty").arg(&self.saved).stdin(Stdio::inherit()).status();
    }
}

/// What the update is doing at `progress` thousandths.
fn doing(progress: u32, version: &str) -> String {
    if progress < 900 {
        format!("downloading tvim v{version}  {}%", progress / 9)
    } else if progress < 930 {
        "unpacking".into()
    } else if progress < 1000 {
        "installing".into()
    } else {
        format!("installed tvim v{version}")
    }
}

/// Runs `work` under the logo, turning blocks pink as the progress it reports goes up. On
/// success it waits for the last block before returning. The last frame stays.
fn building<T>(version: &str, work: impl FnOnce(&AtomicU32) -> Result<T, String>) -> Result<T, String> {
    let total = blocks().len();
    let (progress, drawn) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicUsize::new(0)));
    let (told, shown_out, version) = (progress.clone(), drawn.clone(), version.to_string());
    // blocks shown, when the last one turned, and the pacing clock, which runs while the
    // update is ahead so a late frame catches up
    let (mut shown, mut lit_at, mut paced) = (0, Instant::now(), Instant::now());
    let region = Region::new(move || {
        let p = told.load(Ordering::Relaxed).min(1000);
        let target = total * p as usize / 1000;
        if shown >= target {
            paced = Instant::now();
        }
        let due = (paced.elapsed().as_millis() / BLOCK_STEP.as_millis()) as usize;
        let turned = due.min(target.saturating_sub(shown));
        if turned > 0 {
            shown += turned;
            paced += BLOCK_STEP * turned as u32;
            lit_at = Instant::now();
            shown_out.store(shown, Ordering::Relaxed);
        }
        let flash = 1.0 - (lit_at.elapsed().as_secs_f32() / 0.2).min(1.0);
        let mut frame = Block::new();
        for row in logo(shown, flash) {
            frame.push(row);
        }
        frame.push(String::new());
        let mark = if shown == total { "✦" } else { "✧" };
        frame.push(format!(
            "  {} {}",
            paint(palette::ROSE, mark),
            paint(
                palette::SOFT,
                &doing(if shown == total { p } else { p.min(999) }, &version)
            )
        ));
        frame
    })
    .fps(60)
    .keep();
    let done = work(&progress);
    if done.is_ok() {
        progress.store(1000, Ordering::Relaxed);
        let began = Instant::now();
        while drawn.load(Ordering::Relaxed) < total && began.elapsed() < Duration::from_secs(4) {
            std::thread::sleep(Duration::from_millis(15));
        }
        // a beat for the last block's flash
        std::thread::sleep(Duration::from_millis(200));
    }
    region.finish();
    println!();
    done
}

/// Downloads `version` for this machine, unpacks it, and swaps it in for the tvim in `dir`.
/// The new binary goes beside the old one and is renamed over it, so a failure at any point
/// leaves the old one as it was.
pub fn update_in(dir: &Path, version: &str) -> Option<PathBuf> {
    // debug builds can update from a local folder of releases, for trying it end to end
    let releases = std::env::var("TVIM_RELEASES")
        .ok()
        .filter(|_| cfg!(debug_assertions))
        .unwrap_or_else(|| RELEASES.to_string());
    update_from(&releases, dir, version)
}

/// As update_in, downloading from `releases`, which tests point at a folder of their own.
fn update_from(releases: &str, dir: &Path, version: &str) -> Option<PathBuf> {
    match building(version, |progress| fetch(releases, dir, version, progress)) {
        Ok(tvim) => {
            let shown = crate::paths::tilde(dir);
            Card::success(&format!("updated to tvim v{version}"))
                .kv("in", &shown)
                .print();
            Some(tvim)
        }
        Err(why) => {
            tinsel::error(&why);
            None
        }
    }
}

/// A new folder in `parent` that only this user can get into, to unpack a download in. It's
/// made fresh, never one found there already: in a temp folder others share, one made first
/// by someone else could have its tvim swapped for theirs before it's installed.
fn private_dir(parent: &Path, prefix: &str) -> std::io::Result<PathBuf> {
    // only unix sets a mode on it, so elsewhere the `mut` goes unused
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let mut tries = 0;
    loop {
        let dir = parent.join(format!("{prefix}-{}-{nanos}-{tries}", std::process::id()));
        match builder.create(&dir) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && tries < 100 => tries += 1,
            made => return made.map(|()| dir),
        }
    }
}

/// Puts `new` where `old` is: copied in beside it first, then renamed over it in one go.
fn swap(new: &Path, old: &Path) -> std::io::Result<()> {
    let beside = old.with_file_name(format!(".tvim-new-{}", std::process::id()));
    std::fs::copy(new, &beside)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&beside, std::fs::Permissions::from_mode(0o755))?;
    }
    std::fs::rename(&beside, old).inspect_err(|_| {
        let _ = std::fs::remove_file(&beside);
    })
}

/// Whether the binary at `tvim` says it's `version`.
fn is_ok_version(tvim: &Path, version: &str) -> bool {
    Command::new(tvim)
        .arg("--version")
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == format!("tvim {version}"))
}

/// What a launch should do about a newer version an earlier check found.
#[derive(Debug, PartialEq, Eq)]
pub enum Offer {
    Nothing,
    /// Updated in place: start this binary instead.
    Restart(PathBuf),
    /// Say this in the editor.
    Tell(String),
}

/// At launch: asks whether to update an install.sh install, or for the others says what to
/// run, once for each new version.
pub fn offer(dir: &Path) -> Offer {
    let current = env!("CARGO_PKG_VERSION");
    let mut state = State::read(dir);
    let Some(latest) = state.pending(current).map(str::to_string) else {
        return Offer::Nothing;
    };
    let install = Install::current();
    let offer = match &install {
        Install::Dev => return Offer::Nothing,
        Install::Script(bin) => {
            match ask(&latest, current) {
                Some(true) => {
                    return match update_in(bin, &latest) {
                        Some(tvim) => {
                            // a moment to see the card before the editor takes the screen
                            std::thread::sleep(Duration::from_millis(900));
                            Offer::Restart(tvim)
                        }
                        None => Offer::Nothing,
                    };
                }
                Some(false) => Offer::Nothing,
                // Esc, or no terminal to ask on: ask again next time
                None => return Offer::Nothing,
            }
        }
        _ => Offer::Tell(install.news(&latest)),
    };
    state.skipped = Some(latest);
    let _ = state.write(dir);
    offer
}

/// `tvim --update`: checks now, and updates or says how.
pub fn now_or_say() -> bool {
    let current = env!("CARGO_PKG_VERSION");
    let Some(latest) = tinsel::spin("Asking GitHub for the latest tvim", latest) else {
        tinsel::error("couldn't reach GitHub to check for a newer tvim");
        return false;
    };
    if let Some(dir) = crate::session::state_dir() {
        let mut state = State::read(&dir);
        state.checked = now();
        state.latest = Some(latest.clone());
        let _ = state.write(&dir);
    }
    if !is_newer(&latest, current) {
        tinsel::success(&format!("tvim v{current} is the latest"));
        return true;
    }
    match Install::current() {
        Install::Script(dir) => {
            announce(&latest, current);
            update_in(&dir, &latest).is_some()
        }
        install => {
            tinsel::info(&install.news(&latest));
            true
        }
    }
}

/// Downloads, unpacks and swaps in `version`, keeping `progress` in thousandths: up to 900
/// while downloading, 930 once unpacked, and 1000 when it's in.
fn fetch(releases: &str, dir: &Path, version: &str, progress: &AtomicU32) -> Result<PathBuf, String> {
    let name = archive(std::env::consts::ARCH, std::env::consts::OS)
        .ok_or("there's no prebuilt tvim for this machine: use cargo install tvim")?;
    let work = private_dir(&std::env::temp_dir(), "tvim-update")
        .map_err(|e| format!("couldn't make a folder to update in: {e}"))?;
    let tvim = dir.join("tvim");
    let url = format!("{releases}/download/v{version}/{name}");
    let done = download(&url, &work.join(&name), progress)
        .map_err(|why| format!("couldn't download tvim v{version}{why}"))
        .and_then(|()| {
            let unpacked = Command::new("tar")
                .arg("xzf")
                .arg(work.join(&name))
                .arg("-C")
                .arg(&work)
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if !unpacked {
                return Err(format!("couldn't unpack tvim v{version}"));
            }
            progress.store(930, Ordering::Relaxed);
            let new = work.join("tvim");
            if !is_ok_version(&new, version) {
                return Err(format!("the download isn't tvim v{version}"));
            }
            swap(&new, &tvim).map_err(|e| format!("couldn't put tvim v{version} in {}: {e}", dir.display()))
        });
    let _ = std::fs::remove_dir_all(&work);
    done?;
    progress.store(1000, Ordering::Relaxed);
    Ok(tvim)
}

/// Downloads `url` to `to` with curl, setting `progress` up to 900. The error is curl's
/// message after a colon, or empty.
fn download(url: &str, to: &Path, progress: &AtomicU32) -> Result<(), String> {
    use std::io::Read;
    let mut curl = Command::new("curl")
        .args(["-fL", "--progress-bar", "--max-time", "120", "-o"])
        .arg(to)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!(": couldn't run curl: {e}"))?;
    let mut said = String::new();
    if let Some(mut err) = curl.stderr.take() {
        let mut chunk = [0u8; 512];
        while let Ok(n) = err.read(&mut chunk) {
            if n == 0 {
                break;
            }
            said.push_str(&String::from_utf8_lossy(&chunk[..n]));
            if let Some(p) = percent_in(&said) {
                progress.store((p * 9.0) as u32, Ordering::Relaxed);
            }
            // keep only the bar's last redraw
            if let Some(i) = said.rfind('\r') {
                said.drain(..i);
            }
        }
    }
    let ok = curl.wait().is_ok_and(|s| s.success());
    if ok {
        return Ok(());
    }
    let why = said
        .lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix("curl: ").map(str::to_string));
    Err(why.map(|w| format!(": {w}")).unwrap_or_default())
}

/// The percent at the end of curl's last progress bar, as in `#####     42.5%`.
fn percent_in(said: &str) -> Option<f32> {
    said.rsplit(['\r', '\n']).find_map(|part| {
        let share = part.trim().strip_suffix('%')?;
        share.rsplit(' ').next()?.parse().ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_install_is_told_by_where_the_binary_is() {
        let cargo = Path::new("/home/me/.cargo/bin");
        let of = |exe: &str| Install::of(Path::new(exe), Some(cargo));
        assert_eq!(of("/opt/homebrew/Cellar/tvim/1.3.0/bin/tvim"), Install::Homebrew);
        assert_eq!(
            of("/home/linuxbrew/.linuxbrew/Cellar/tvim/1.3.0/bin/tvim"),
            Install::Homebrew
        );
        assert_eq!(of("/home/me/.cargo/bin/tvim"), Install::Cargo);
        assert_eq!(of("/home/me/code/tvim/target/release/tvim"), Install::Dev);
        if cfg!(unix) {
            assert_eq!(
                of("/home/me/.local/bin/tvim"),
                Install::Script("/home/me/.local/bin".into())
            );
        }
        assert_eq!(Install::Homebrew.command(), Some("brew upgrade tvim"));
        assert_eq!(Install::Cargo.command(), Some("cargo install tvim"));
        assert_eq!(Install::Elsewhere.command(), None);
        assert!(Install::Elsewhere.news("1.4.0").contains("the way you installed it"));
    }

    #[test]
    fn the_news_says_how_each_install_is_updated() {
        assert_eq!(
            Install::Homebrew.news("1.4.1"),
            "tvim v1.4.1 is available: run brew upgrade tvim"
        );
        assert_eq!(
            Install::Cargo.news("1.4.1"),
            "tvim v1.4.1 is available: run cargo install tvim"
        );
        assert!(Install::Dev.news("1.4.1").contains("pull and build again"));
        assert_eq!(Install::Dev.command(), None);
        assert_eq!(Install::Script("/home/me/.local/bin".into()).command(), None);
    }

    #[test]
    fn the_new_binary_is_swapped_in_whole_and_runnable() {
        let dir = std::env::temp_dir().join(format!("tvim-swap-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (new, old) = (dir.join("new"), dir.join("tvim"));
        std::fs::write(&new, "new").unwrap();
        std::fs::write(&old, "old").unwrap();
        swap(&new, &old).unwrap();
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "new");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&old).unwrap().permissions().mode() & 0o777, 0o755);
        }
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left.len(), 2, "nothing left beside it: {left:?}");
        assert!(swap(&dir.join("missing"), &old).is_err());
        assert_eq!(
            std::fs::read_to_string(&old).unwrap(),
            "new",
            "a failed swap leaves it be"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn downloads_unpack_in_a_folder_of_their_own() {
        let parent = std::env::temp_dir().join(format!("tvim-private-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&parent);
        std::fs::create_dir_all(&parent).unwrap();
        let a = private_dir(&parent, "work").unwrap();
        let b = private_dir(&parent, "work").unwrap();
        assert_ne!(a, b, "never one already there");
        assert_eq!(std::fs::read_dir(&a).unwrap().count(), 0);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&a).unwrap().permissions().mode() & 0o777,
                0o700,
                "nor open to others"
            );
        }
        assert!(private_dir(&parent.join("missing"), "work").is_err());
        let _ = std::fs::remove_dir_all(&parent);
    }

    #[cfg(unix)]
    #[test]
    fn a_download_is_only_trusted_when_it_says_its_the_version_asked_for() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("tvim-version-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let tvim = dir.join("tvim");
        std::fs::write(&tvim, "#!/bin/sh\necho 'tvim 1.4.1'\n").unwrap();
        std::fs::set_permissions(&tvim, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(is_ok_version(&tvim, "1.4.1"));
        assert!(!is_ok_version(&tvim, "1.4.0"));
        assert!(!is_ok_version(&dir.join("missing"), "1.4.1"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_release_is_downloaded_unpacked_and_swapped_in() {
        use std::os::unix::fs::PermissionsExt;
        let Some(name) = archive(std::env::consts::ARCH, std::env::consts::OS) else {
            return;
        };
        let root = std::env::temp_dir().join(format!("tvim-release-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (releases, bin, build) = (root.join("releases"), root.join("bin"), root.join("build"));
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&build).unwrap();
        let tvim = bin.join("tvim");
        std::fs::write(&tvim, "old").unwrap();
        // a release on disk as GitHub lays one out, holding a tvim that says it's `says`
        let release = |version: &str, says: &str| {
            let new = build.join("tvim");
            std::fs::write(&new, format!("#!/bin/sh\necho 'tvim {says}'\n")).unwrap();
            std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755)).unwrap();
            let at = releases.join(format!("download/v{version}"));
            std::fs::create_dir_all(&at).unwrap();
            let tar = Command::new("tar")
                .arg("czf")
                .arg(at.join(&name))
                .arg("-C")
                .arg(&build)
                .arg("tvim")
                .status()
                .unwrap();
            assert!(tar.success());
        };
        let url = format!("file://{}", releases.display());

        release("9.0.1", "9.0.0");
        assert_eq!(update_from(&url, &bin, "9.0.1"), None, "not the version it says");
        assert_eq!(std::fs::read_to_string(&tvim).unwrap(), "old");
        assert_eq!(update_from(&url, &bin, "9.0.2"), None, "no such release");
        assert_eq!(std::fs::read_to_string(&tvim).unwrap(), "old");

        release("9.0.3", "9.0.3");
        assert_eq!(update_from(&url, &bin, "9.0.3"), Some(tvim.clone()));
        assert!(is_ok_version(&tvim, "9.0.3"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn curls_bar_says_how_far_the_download_has_got() {
        assert_eq!(percent_in("\r####          12.5%\r########      42.0%"), Some(42.0));
        let failed = "\r#####   55.1%\ncurl: (22) The requested URL returned error: 404\n";
        assert_eq!(percent_in(failed), Some(55.1));
        assert_eq!(percent_in(""), None);
    }

    #[test]
    fn the_archive_is_named_for_the_machine() {
        assert_eq!(
            archive("aarch64", "macos").as_deref(),
            Some("tvim-aarch64-apple-darwin.tar.gz")
        );
        assert_eq!(
            archive("x86_64", "linux").as_deref(),
            Some("tvim-x86_64-unknown-linux-musl.tar.gz")
        );
        assert_eq!(archive("x86_64", "windows"), None);
        assert_eq!(archive("riscv64", "linux"), None);
    }

    #[test]
    fn a_folder_that_cant_be_written_to_isnt_updated_in() {
        let dir = std::env::temp_dir().join(format!("tvim-writable-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(writable(&dir));
        assert!(!writable(&dir.join("missing")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_logo_turns_pink_a_column_at_a_time_from_the_left() {
        let order = blocks();
        assert_eq!(order.len(), LOGO.iter().map(|l| l.matches('█').count()).sum::<usize>());
        assert_eq!(order[..2], [(0, 0), (0, 1)], "the T's bar first");
        assert!(order.windows(2).all(|w| w[0].1 <= w[1].1), "never back to the left");
        tinsel::with_color_mode(tinsel::ColorMode::None, || {
            let rows = logo(0, 0.0);
            assert_eq!(rows.len(), LOGO.len());
            assert!(rows.iter().all(|r| r.starts_with("  ")));
        });
        tinsel::with_color_mode(tinsel::ColorMode::TrueColor, || {
            assert_ne!(logo(3, 0.0), logo(0, 0.0), "lit blocks are drawn otherwise");
            assert_eq!(logo(0, 0.0), logo(0, 1.0), "with none lit, nothing flashes");
        });
    }

    #[test]
    fn what_an_update_is_doing_follows_its_progress() {
        assert_eq!(doing(450, "9.0.0"), "downloading tvim v9.0.0  50%");
        assert_eq!(doing(910, "9.0.0"), "unpacking");
        assert_eq!(doing(930, "9.0.0"), "installing");
        assert_eq!(doing(1000, "9.0.0"), "installed tvim v9.0.0");
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(is_newer("1.4.0", "1.3.0"));
        assert!(is_newer("1.10.0", "1.9.2"));
        assert!(is_newer("2.0.0", "1.99.99"));
        assert!(!is_newer("1.3.0", "1.3.0"));
        assert!(!is_newer("1.2.9", "1.3.0"));
        assert!(!is_newer("nonsense", "1.3.0"));
    }

    #[test]
    fn a_pre_release_comes_before_its_release() {
        assert!(is_newer("1.6.0", "1.6.0-rc.1"));
        assert!(is_newer("1.6.0-rc.2", "1.6.0-rc.1"));
        assert!(is_newer("1.6.0-rc.10", "1.6.0-rc.9"));
        assert!(is_newer("1.6.0-rc.1", "1.6.0-beta.2"));
        assert!(is_newer("1.6.0-rc.1", "1.5.1"));
        assert!(is_newer("1.6.0-rc.1.1", "1.6.0-rc.1"));
        // numbers come before words
        assert!(is_newer("1.6.0-rc", "1.6.0-1"));
        assert!(!is_newer("1.6.0-rc.1", "1.6.0"));
        assert!(!is_newer("1.5.1", "1.6.0-rc.1"));
        assert!(!is_newer("1.6.0-rc.1", "1.6.0-rc.1"));
        assert!(!is_newer("1.6.0+build", "1.6.0"));
        assert!(!is_newer("1.6.0-", "1.5.0"));
        assert!(!is_newer("1.6.0-rc..1", "1.5.0"));
    }

    #[test]
    fn the_version_is_read_from_where_the_latest_release_link_lands() {
        let url = "https://github.com/borhara/tvim/releases/tag/v1.4.0";
        assert_eq!(version_in(url).as_deref(), Some("1.4.0"));
        assert_eq!(version_in(&format!("{url}\n")).as_deref(), Some("1.4.0"));
        // no releases yet: the link stays on the releases page
        assert_eq!(version_in("https://github.com/borhara/tvim/releases"), None);
        assert_eq!(version_in("https://github.com/borhara/tvim/releases/tag/vnext"), None);
    }

    #[test]
    fn what_was_found_is_kept_between_launches() {
        let state = State {
            checked: 1_764_100_000,
            latest: Some("1.4.0".into()),
            skipped: None,
        };
        assert_eq!(state.text(), "checked 1764100000\nlatest 1.4.0\n");
        assert_eq!(State::parse(&state.text()), state);
        assert_eq!(State::parse("nonsense\n"), State::default());

        let dir = std::env::temp_dir().join(format!("tvim-update-test-{}", std::process::id()));
        state.write(&dir).unwrap();
        assert_eq!(State::read(&dir), state);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_newer_version_is_brought_up_until_turned_down() {
        let mut state = State {
            latest: Some("1.4.0".into()),
            ..State::default()
        };
        assert_eq!(state.pending("1.3.0"), Some("1.4.0"));
        assert_eq!(state.pending("1.4.0"), None, "already on it");
        state.skipped = Some("1.4.0".into());
        assert_eq!(state.pending("1.3.0"), None, "turned down");
        state.latest = Some("1.5.0".into());
        assert_eq!(state.pending("1.3.0"), Some("1.5.0"), "a later one is brought up again");
        assert_eq!(State::default().pending("1.3.0"), None, "never checked");
    }
}
