//! :shot, a picture of the code on the clipboard: the lines as tvim colours them, with their
//! numbers and the file's name, on a card with rounded corners. The coloured runs of text are
//! drawn by the system's own text engine: the Mac's through JavaScript for Automation, and
//! Windows' through PowerShell and System.Drawing. Anywhere else there's none to borrow yet.

use std::path::Path;

use tinsel::{ColorMode, Rgb, palette};

use super::{colors, file_name, styled_line};
use crate::editor::Editor;

// between the runs on a line, and between a run's colour, look and text
const RUN: char = '\x1e';
const PART: char = '\x1f';

/// Lines `from` to `to` of the file as runs for the script to draw: a line of text each, the
/// file's name first, each run its colour, its look (`b`, `i`, `u`) and its text.
pub(crate) fn page(e: &Editor, from: usize, to: usize) -> String {
    let c = colors();
    let buf = e.buffer();
    let digits = (to + 1).to_string().len();
    let ts = e.options.tab_stop;
    let name = file_name(e.file().path.as_deref(), "untitled");
    let mut out = String::new();
    push(&mut out, palette::ROSE, "", "✦ ");
    push(&mut out, palette::SOFT, "", &name);
    out.push_str("\n\n");
    let lines = tinsel::with_color_mode(ColorMode::TrueColor, || {
        (from..=to)
            .map(|row| styled_line(buf.line(row), e.highlight(row).as_deref(), ts, &c))
            .collect::<Vec<_>>()
    });
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        push(&mut out, palette::LINE, "", &format!("{:>digits$}   ", from + i + 1));
        runs(line, &mut out);
    }
    out
}

fn push(out: &mut String, color: Rgb, look: &str, text: &str) {
    let text: String = text.chars().filter(|&c| c != RUN && c != PART).collect();
    if !text.is_empty() {
        out.push_str(&format!("{}{PART}{look}{PART}{text}{RUN}", hex(color)));
    }
}

// what :shot would have drawn, in tests, which leave the clipboard alone
#[cfg(test)]
pub(crate) static DRAWN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Draws `page` on a card and puts the picture on the clipboard. Slow, so it's run on
/// another thread.
pub(crate) fn copy(page: &str) -> Result<(), String> {
    #[cfg(test)]
    {
        *DRAWN.lock().unwrap() = Some(page.to_string());
        return Ok(());
    }
    #[allow(unreachable_code)]
    let Some(engine) = ENGINE else {
        return Err(
            ":shot draws with the system's own text engine, so it only works on a Mac or Windows for now".into(),
        );
    };
    run(&engine, page)
}

fn run(engine: &Engine, page: &str) -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("tvim-shot-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't make a place for the picture: {e}"))?;
    let (runs, script) = (dir.join("shot.txt"), dir.join(engine.file));
    let written = std::fs::write(&runs, page).and_then(|()| std::fs::write(&script, engine.script));
    let result = written
        .map_err(|e| format!("can't write the picture's text: {e}"))
        .and_then(|()| draw(engine, &script, &runs));
    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// A system's own text engine: the command that runs a script with it, and the script, which
/// is given the runs' file, the card's colour as `r g b` and the text's colour in hex.
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
struct Engine {
    command: &'static [&'static str],
    script: &'static str,
    file: &'static str,
}

#[cfg(target_os = "macos")]
const ENGINE: Option<Engine> = Some(Engine {
    command: &["osascript", "-l", "JavaScript"],
    script: include_str!("shot/mac.js"),
    file: "shot.js",
});

// Bypass, as Windows won't run a script file at all by default
#[cfg(windows)]
const ENGINE: Option<Engine> = Some(Engine {
    command: &[
        "powershell.exe",
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
    ],
    script: include_str!("shot/windows.ps1"),
    file: "shot.ps1",
});

#[cfg(not(any(target_os = "macos", windows)))]
const ENGINE: Option<Engine> = None;

fn draw(engine: &Engine, script: &Path, runs: &Path) -> Result<(), String> {
    let card = colors().app;
    let out = std::process::Command::new(engine.command[0])
        .args(&engine.command[1..])
        .arg(script)
        .arg(runs)
        .arg(format!("{} {} {}", card.0, card.1, card.2))
        .arg(hex(palette::TEXT))
        .output()
        .map_err(|e| format!("can't run {}: {e}", engine.command[0]))?;
    if out.status.success() {
        Ok(())
    } else {
        let why = String::from_utf8_lossy(&out.stderr);
        Err(format!("couldn't draw the picture: {}", why.trim()))
    }
}

fn hex(c: Rgb) -> String {
    format!("{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Look {
    fg: Option<Rgb>,
    bold: bool,
    italic: bool,
    underline: bool,
}

impl Look {
    fn flags(&self) -> String {
        [(self.bold, 'b'), (self.italic, 'i'), (self.underline, 'u')]
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, f)| *f)
            .collect()
    }

    // the SGR codes of one escape, as tinsel writes them
    fn apply(&mut self, codes: &str) {
        let mut parts = codes.split(';').map(|p| p.parse::<u8>().unwrap_or(0));
        while let Some(code) = parts.next() {
            match code {
                0 => *self = Look::default(),
                1 => self.bold = true,
                3 => self.italic = true,
                4 => self.underline = true,
                22 => self.bold = false,
                23 => self.italic = false,
                24 => self.underline = false,
                39 => self.fg = None,
                // a background, which the card's own colour stands in for
                48 if parts.next() == Some(2) => {
                    parts.nth(2);
                }
                38 if parts.next() == Some(2) => {
                    let rgb = Rgb(
                        parts.next().unwrap_or(0),
                        parts.next().unwrap_or(0),
                        parts.next().unwrap_or(0),
                    );
                    self.fg = Some(rgb);
                }
                _ => {}
            }
        }
    }
}

/// `s`, coloured with escapes, as runs of the same colour and look.
fn runs(s: &str, out: &mut String) {
    let mut look = Look::default();
    let mut rest = s;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("\x1b[") {
            let end = after.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(after.len());
            if after[end..].starts_with('m') {
                look.apply(&after[..end]);
            }
            rest = after.get(end + 1..).unwrap_or("");
            continue;
        }
        let end = rest.find('\x1b').unwrap_or(rest.len());
        push(out, look.fg.unwrap_or(palette::TEXT), &look.flags(), &rest[..end]);
        rest = &rest[end..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_become_runs() {
        let mut out = String::new();
        runs("\x1b[38;2;255;0;8mfn\x1b[39m a<b \x1b[1;3mx\x1b[0m", &mut out);
        let text = hex(palette::TEXT);
        assert_eq!(
            out,
            format!("ff0008\x1f\x1ffn\x1e{text}\x1f\x1f a<b \x1e{text}\x1fbi\x1fx\x1e")
        );
    }

    #[test]
    fn looks_go_on_and_off_and_backgrounds_are_left_to_the_card() {
        let mut out = String::new();
        runs(
            "\x1b[3;4mx\x1b[23my\x1b[24;48;2;1;2;3mz\x1b[1mw\x1b[22mv\x1b[48;2;9;9;9;38;2;0;0;255mq",
            &mut out,
        );
        let t = hex(palette::TEXT);
        assert_eq!(
            out,
            format!(
                "{t}\x1fiu\x1fx\x1e{t}\x1fu\x1fy\x1e{t}\x1f\x1fz\x1e{t}\x1fb\x1fw\x1e{t}\x1f\x1fv\x1e0000ff\x1f\x1fq\x1e"
            )
        );
    }

    #[test]
    fn the_windows_script_is_ascii() {
        // Windows PowerShell reads a script without a byte-order mark in the old code page
        assert!(include_str!("shot/windows.ps1").is_ascii());
    }

    #[test]
    fn typed_it_is_shot_not_a_substitute() {
        let mut e = Editor::with_text("one\ntwo\nthree\nfour");
        e.keys(&crate::keys::parse(":2,3shot<CR>"));
        e.wait_for_shot();
        assert_eq!(
            e.message().map(|m| m.text.as_str()),
            Some("a picture of lines 2–3 copied")
        );
        assert_eq!(e.text(), "one\ntwo\nthree\nfour");
        let page = DRAWN.lock().unwrap().take().expect("drawn");
        assert!(page.contains("two") && page.contains("three") && !page.contains("four"));
        e.keys(&crate::keys::parse(":shot<CR>"));
        e.wait_for_shot();
        assert!(e.message().is_some_and(|m| !m.error), "{:?}", e.message());
    }

    #[test]
    fn the_page_has_the_name_the_numbers_and_the_lines() {
        let e = Editor::with_text("one\ntwo < three\nfour");
        let page = page(&e, 1, 2);
        let lines: Vec<&str> = page.lines().collect();
        assert!(lines[0].contains("untitled"), "{page}");
        assert_eq!(lines[1], "", "a blank line under the name");
        assert!(
            lines[2].contains("2   \x1e") && lines[2].contains("two < three"),
            "{page}"
        );
        assert!(lines[3].contains("four") && !page.contains("one"), "{page}");
    }
}
