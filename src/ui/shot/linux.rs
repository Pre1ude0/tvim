//! :shot where there's no text engine to borrow, as on Linux: tvim reads the system's
//! monospaced fonts itself, draws the card, and hands wl-copy or xclip a PNG.

mod font;
mod png;
mod raster;

use std::collections::HashSet;
use std::io::Write;
use std::process::{Command, Stdio};

use tinsel::Rgb;

use super::{PART, RUN};
use font::Font;
use raster::Mask;

// 14 pixel text at twice the size, for sharp screens
const SIZE: f32 = 28.0;
const PAD: f32 = 56.0;
const RADIUS: f32 = 28.0;
const LEAD: f32 = 1.3;

pub(super) fn copy(page: &str, card: Rgb) -> Result<(), String> {
    let mut fonts = Fonts::find().ok_or("can't find a monospaced TrueType font through fc-match")?;
    let (w, h, pixels) = draw(page, card, &mut fonts);
    clip(&png::encode(w, h, &pixels))
}

struct Fonts {
    all: Vec<Font>,
    // which of `all` is plain, bold, italic and bold italic
    styles: [usize; 4],
    asked: HashSet<char>,
    // the fc-match lines of fonts already read, so none is read twice
    tried: HashSet<String>,
}

impl Fonts {
    fn find() -> Option<Fonts> {
        let mut tried = HashSet::new();
        let mut all = vec![matching("monospace", 'a', &mut tried)?];
        let mut styles = [0; 4];
        for (i, style) in [(1, ":bold"), (2, ":italic"), (3, ":bold:italic")] {
            if let Some(font) = matching(&format!("monospace{style}"), 'a', &mut tried) {
                all.push(font);
                styles[i] = all.len() - 1;
            }
        }
        Some(Fonts {
            all,
            styles,
            asked: HashSet::new(),
            tried,
        })
    }

    /// The font to draw `c` with in `style`, and its glyph there: another font when the
    /// style's own hasn't got it, asking fontconfig for one the first time.
    fn glyph(&mut self, c: char, style: usize) -> (usize, u16) {
        let own = self.styles[style];
        let find = |all: &[Font]| {
            std::iter::once(own)
                .chain(0..all.len())
                .map(|i| (i, all[i].glyph(c)))
                .find(|&(_, g)| g != 0)
        };
        if let Some(found) = find(&self.all) {
            return found;
        }
        if self.asked.insert(c) {
            let pattern = format!("monospace:charset={:x}", c as u32);
            self.all.extend(matching(&pattern, c, &mut self.tried));
        }
        find(&self.all).unwrap_or((own, 0))
    }
}

/// The first font fontconfig gives for `pattern` that tvim can read and that has `c`,
/// leaving out those already `tried`.
fn matching(pattern: &str, c: char, tried: &mut HashSet<String>) -> Option<Font> {
    let out = Command::new("fc-match")
        .args(["-s", "-f", "%{file}\t%{index}\n", pattern])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).lines().take(10).find_map(|line| {
        if !tried.insert(line.to_string()) {
            return None;
        }
        let (file, index) = line.split_once('\t')?;
        // the top half of the index picks a variable font's instance, which isn't read
        let index = index.parse::<u32>().unwrap_or(0) & 0xffff;
        Font::read(file.as_ref(), index).filter(|f| f.glyph(c) != 0)
    })
}

struct Glyph {
    font: usize,
    id: u16,
    x: f32,
    baseline: f32,
    color: Rgb,
}

/// The card with `page` on it, as its width, height and RGBA pixels.
fn draw(page: &str, card: Rgb, fonts: &mut Fonts) -> (usize, usize, Vec<u8>) {
    let plain = &fonts.all[0];
    let scale = SIZE / plain.em;
    let text = (plain.ascent - plain.descent) * scale;
    let height = (text + plain.gap * scale) * LEAD;
    let ascent = (height - text) / 2.0 + plain.ascent * scale;
    let lines: Vec<&str> = page.split('\n').collect();
    let (mut glyphs, mut underlines) = (Vec::new(), Vec::new());
    let mut width: f32 = 0.0;
    for (row, line) in lines.iter().enumerate() {
        let baseline = PAD + row as f32 * height + ascent;
        let mut x = PAD;
        for run in line.split(RUN).filter(|r| !r.is_empty()) {
            let mut parts = run.split(PART);
            let (Some(hex), Some(look), Some(text)) = (parts.next(), parts.next(), parts.next()) else {
                continue;
            };
            let n = u32::from_str_radix(hex, 16).unwrap_or(0xffffff);
            let color = Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8);
            let style = look.contains('b') as usize + 2 * look.contains('i') as usize;
            let start = x;
            for c in text.chars() {
                let (font, id) = fonts.glyph(c, style);
                glyphs.push(Glyph {
                    font,
                    id,
                    x,
                    baseline,
                    color,
                });
                let font = &fonts.all[font];
                x += font.advance(id) * SIZE / font.em;
            }
            if look.contains('u') {
                underlines.push((start, x, baseline, color));
            }
        }
        width = width.max(x);
    }
    let w = (width + PAD).ceil() as usize;
    let h = (lines.len() as f32 * height + 2.0 * PAD).ceil() as usize;
    let mut pixels = rounded(w, h, card);
    for g in glyphs {
        let font = &fonts.all[g.font];
        let s = SIZE / font.em;
        let outline: Vec<Vec<font::Point>> = font
            .outline(g.id)
            .into_iter()
            .map(|c| {
                c.into_iter()
                    .map(|(x, y, on)| (g.x + x * s, g.baseline - y * s, on))
                    .collect()
            })
            .collect();
        if let Some(mask) = raster::fill(&outline) {
            blend(&mut pixels, w, &mask, g.color);
        }
    }
    let thickness = (SIZE / 14.0).round() as usize;
    for (start, end, baseline, color) in underlines {
        let (x, y) = (start.round() as i32, (baseline + SIZE * 0.12).round() as i32);
        let w_line = (end - start).round() as usize;
        let mask = Mask {
            x,
            y,
            w: w_line,
            h: thickness,
            cover: vec![1.0; w_line * thickness],
        };
        blend(&mut pixels, w, &mask, color);
    }
    (w, h, pixels)
}

/// A `w` by `h` card of `color` with rounded corners, clear outside them.
fn rounded(w: usize, h: usize, color: Rgb) -> Vec<u8> {
    let past_corner = |at: usize, size: usize| {
        let at = at as f32 + 0.5;
        (RADIUS - at).max(at - (size as f32 - RADIUS)).max(0.0)
    };
    let mut pixels = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let off = past_corner(x, w).hypot(past_corner(y, h));
            let alpha = (RADIUS - off + 0.5).clamp(0.0, 1.0);
            pixels.extend([color.0, color.1, color.2, (alpha * 255.0).round() as u8]);
        }
    }
    pixels
}

fn blend(pixels: &mut [u8], w: usize, mask: &Mask, color: Rgb) {
    let h = pixels.len() / 4 / w;
    for my in 0..mask.h {
        for mx in 0..mask.w {
            let (x, y) = (mask.x + mx as i32, mask.y + my as i32);
            if x < 0 || y < 0 || x as usize >= w || y as usize >= h {
                continue;
            }
            let a = mask.cover[my * mask.w + mx];
            let i = (y as usize * w + x as usize) * 4;
            for (k, to) in [color.0, color.1, color.2].into_iter().enumerate() {
                let from = pixels[i + k] as f32;
                pixels[i + k] = (from + (to as f32 - from) * a).round() as u8;
            }
        }
    }
}

const TOOLS: [&[&str]; 2] = [
    &["wl-copy", "--type", "image/png"],
    &["xclip", "-selection", "clipboard", "-t", "image/png"],
];

// both fork to keep the picture on the clipboard, so they're not waited on for output
fn clip(png: &[u8]) -> Result<(), String> {
    for tool in TOOLS {
        if tool[0] == "wl-copy" && std::env::var_os("WAYLAND_DISPLAY").is_none() {
            continue;
        }
        let Ok(mut child) = Command::new(tool[0])
            .args(&tool[1..])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        let wrote = child.stdin.take().is_some_and(|mut stdin| stdin.write_all(png).is_ok());
        if child.wait().is_ok_and(|s| s.success()) && wrote {
            return Ok(());
        }
    }
    Err("copying a picture needs wl-copy on Wayland or xclip on X".into())
}
