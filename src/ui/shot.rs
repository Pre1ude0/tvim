//! :shot, a picture of the code on the clipboard: the lines as tvim colours them, with their
//! numbers and the file's name, on a card with rounded corners. The coloured runs of text are
//! drawn by the Mac's own text engine through JavaScript for Automation.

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
    if !cfg!(target_os = "macos") {
        return Err(":shot draws with the Mac's own text engine, so it only works on a Mac for now".into());
    }
    let dir = std::env::temp_dir().join(format!("tvim-shot-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't make a place for the picture: {e}"))?;
    let (runs, script) = (dir.join("shot.txt"), dir.join("shot.js"));
    let written = std::fs::write(&runs, page).and_then(|()| std::fs::write(&script, SCRIPT));
    let result = written
        .map_err(|e| format!("can't write the picture's text: {e}"))
        .and_then(|()| draw(&script, &runs));
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn draw(script: &Path, runs: &Path) -> Result<(), String> {
    let card = colors().app;
    let out = std::process::Command::new("osascript")
        .args(["-l", "JavaScript"])
        .arg(script)
        .arg(runs)
        .arg(format!("{} {} {}", card.0, card.1, card.2))
        .arg(hex(palette::TEXT))
        .output()
        .map_err(|e| format!("can't run osascript: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let why = String::from_utf8_lossy(&out.stderr);
        Err(format!("couldn't draw the picture: {}", why.trim()))
    }
}

// reads the runs, sets them in the first monospaced font the Mac has, draws them on a rounded
// card at twice the size for sharp screens, and puts the picture on the clipboard
const SCRIPT: &str = r#"
ObjC.import('Foundation');
ObjC.import('AppKit');
const SIZE = 14, PAD = 28, SCALE = 2;
const COLORS = {};
function color(hex) {
  if (hex in COLORS) return COLORS[hex];
  const n = parseInt(hex, 16);
  return COLORS[hex] = $.NSColor.colorWithSRGBRedGreenBlueAlpha((n >> 16 & 255) / 255, (n >> 8 & 255) / 255, (n & 255) / 255, 1);
}
function plainFont() {
  for (const name of ['JetBrainsMono-Regular', 'SFMono-Regular', 'Menlo-Regular']) {
    const f = $.NSFont.fontWithNameSize(name, SIZE);
    if (!f.isNil()) return f;
  }
  return $.NSFont.monospacedSystemFontOfSizeWeight(SIZE, 0);
}
function run(argv) {
  const spec = $.NSString.stringWithContentsOfFileEncodingError(argv[0], $.NSUTF8StringEncoding, null).js;
  const plain = plainFont();
  const fonts = { '': plain };
  const manager = $.NSFontManager.sharedFontManager;
  const fontFor = look => {
    const key = look.replace('u', '');
    if (!(key in fonts)) {
      let f = plain;
      if (key.includes('b')) f = manager.convertFontToHaveTrait(f, $.NSBoldFontMask);
      if (key.includes('i')) f = manager.convertFontToHaveTrait(f, $.NSItalicFontMask);
      fonts[key] = f;
    }
    return fonts[key];
  };
  let all = '';
  const runs = [];
  spec.split('\n').forEach((line, i) => {
    if (i > 0) all += '\n';
    for (const r of line.split('\x1e')) {
      if (!r) continue;
      const [hex, look, text] = r.split('\x1f');
      runs.push([all.length, text.length, hex, look]);
      all += text;
    }
  });
  const text = $.NSMutableAttributedString.new;
  text.replaceCharactersInRangeWithString($.NSMakeRange(0, 0), $(all));
  const whole = $.NSMakeRange(0, text.length);
  const lines = $.NSMutableParagraphStyle.new;
  lines.lineHeightMultiple = 1.3;
  text.addAttributeValueRange($.NSFontAttributeName, plain, whole);
  text.addAttributeValueRange($.NSForegroundColorAttributeName, color(argv[2]), whole);
  text.addAttributeValueRange($.NSParagraphStyleAttributeName, lines, whole);
  for (const [at, length, hex, look] of runs) {
    const range = $.NSMakeRange(at, length);
    text.addAttributeValueRange($.NSForegroundColorAttributeName, color(hex), range);
    if (look) text.addAttributeValueRange($.NSFontAttributeName, fontFor(look), range);
    if (look.includes('u')) text.addAttributeValueRange($.NSUnderlineStyleAttributeName, $(1), range);
  }
  const [r, g, b] = argv[1].split(' ').map(n => n / 255);
  const w = Math.ceil(text.size.width) + PAD * 2, h = Math.ceil(text.size.height) + PAD * 2;
  const rep = $.NSBitmapImageRep.alloc.initWithBitmapDataPlanesPixelsWidePixelsHighBitsPerSampleSamplesPerPixelHasAlphaIsPlanarColorSpaceNameBytesPerRowBitsPerPixel(
    null, w * SCALE, h * SCALE, 8, 4, true, false, $.NSDeviceRGBColorSpace, 0, 0);
  rep.size = $.NSMakeSize(w, h);
  $.NSGraphicsContext.saveGraphicsState;
  $.NSGraphicsContext.setCurrentContext($.NSGraphicsContext.graphicsContextWithBitmapImageRep(rep));
  $.NSColor.colorWithSRGBRedGreenBlueAlpha(r, g, b, 1).setFill;
  $.NSBezierPath.bezierPathWithRoundedRectXRadiusYRadius($.NSMakeRect(0, 0, w, h), 14, 14).fill;
  text.drawAtPoint($.NSMakePoint(PAD, PAD));
  $.NSGraphicsContext.restoreGraphicsState;
  // as it is, not squeezed into a PNG: the clipboard makes a PNG of it for whatever asks
  const board = $.NSPasteboard.generalPasteboard;
  board.clearContents;
  if (!board.setDataForType(rep.TIFFRepresentation, $.NSPasteboardTypeTIFF)) throw new Error('the clipboard said no');
}
"#;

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
