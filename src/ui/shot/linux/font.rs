//! Just enough of a TrueType font to draw with: which glyph a character is, how far it moves
//! the pen, and its outline. Fonts with CFF outlines aren't read.

use std::path::Path;

/// A point on an outline in font units, and whether the curve passes through it.
pub(super) type Point = (f32, f32, bool);

pub(super) struct Font {
    data: Vec<u8>,
    glyf: usize,
    loca: usize,
    long_loca: bool,
    glyphs: u16,
    hmtx: usize,
    metrics: u16,
    cmap: usize,
    pub(super) em: f32,
    pub(super) ascent: f32,
    pub(super) descent: f32,
    pub(super) gap: f32,
}

impl Font {
    pub(super) fn read(path: &Path, index: u32) -> Option<Font> {
        Font::parse(std::fs::read(path).ok()?, index)
    }

    pub(super) fn parse(data: Vec<u8>, index: u32) -> Option<Font> {
        let start = match data.get(..4)? {
            b"ttcf" => u32_at(&data, 12 + 4 * index as usize)? as usize,
            _ => 0,
        };
        let tables = u16_at(&data, start + 4)? as usize;
        let table = |tag: &[u8]| {
            let record = (0..tables)
                .map(|i| start + 12 + 16 * i)
                .find(|&r| data.get(r..r + 4) == Some(tag))?;
            u32_at(&data, record + 8).map(|at| at as usize)
        };
        let (head, hhea) = (table(b"head")?, table(b"hhea")?);
        Some(Font {
            glyf: table(b"glyf")?,
            loca: table(b"loca")?,
            long_loca: u16_at(&data, head + 50)? == 1,
            glyphs: u16_at(&data, table(b"maxp")? + 4)?,
            hmtx: table(b"hmtx")?,
            metrics: u16_at(&data, hhea + 34)?.max(1),
            cmap: cmap(&data, table(b"cmap")?)?,
            em: u16_at(&data, head + 18)? as f32,
            ascent: u16_at(&data, hhea + 4)? as i16 as f32,
            descent: u16_at(&data, hhea + 6)? as i16 as f32,
            gap: u16_at(&data, hhea + 8)? as i16 as f32,
            data,
        })
    }

    /// The glyph for `c`, or 0, the font's missing glyph, when it hasn't one.
    pub(super) fn glyph(&self, c: char) -> u16 {
        self.lookup(c as u32).filter(|&g| g < self.glyphs).unwrap_or(0)
    }

    fn lookup(&self, c: u32) -> Option<u16> {
        let t = self.cmap;
        if self.u16(t)? == 12 {
            for i in 0..self.u32(t + 12)? as usize {
                let group = t + 16 + 12 * i;
                let first = self.u32(group)?;
                if (first..=self.u32(group + 4)?).contains(&c) {
                    return u16::try_from(self.u32(group + 8)?.checked_add(c - first)?).ok();
                }
            }
            return None;
        }
        let c = u16::try_from(c).ok()?;
        let segments = self.u16(t + 6)? as usize;
        for i in (0..segments).step_by(2) {
            if self.u16(t + 14 + i)? < c {
                continue;
            }
            let first = self.u16(t + 16 + segments + i)?;
            if first > c {
                return None;
            }
            let delta = self.u16(t + 16 + 2 * segments + i)?;
            let range_at = t + 16 + 3 * segments + i;
            let range = self.u16(range_at)? as usize;
            if range == 0 {
                return Some(c.wrapping_add(delta));
            }
            let g = self.u16(range_at + range + 2 * (c - first) as usize)?;
            return Some(if g == 0 { 0 } else { g.wrapping_add(delta) });
        }
        None
    }

    pub(super) fn advance(&self, g: u16) -> f32 {
        self.u16(self.hmtx + 4 * g.min(self.metrics - 1) as usize).unwrap_or(0) as f32
    }

    /// The contours of glyph `g`, its parts put together if it's made of others.
    pub(super) fn outline(&self, g: u16) -> Vec<Vec<Point>> {
        let mut contours = Vec::new();
        self.add(g, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0, &mut contours);
        contours
    }

    // `m` maps a point (x, y) to (m0 x + m2 y + m4, m1 x + m3 y + m5)
    fn add(&self, g: u16, m: [f32; 6], depth: u8, out: &mut Vec<Vec<Point>>) -> Option<()> {
        let (at, end) = (self.offset(g as usize)?, self.offset(g as usize + 1)?);
        if at >= end || depth > 8 {
            return Some(());
        }
        let at = self.glyf + at;
        let contours = self.u16(at)? as i16;
        if contours < 0 {
            return self.add_parts(at + 10, m, depth, out);
        }
        let ends: Vec<usize> = (0..contours as usize)
            .map(|i| self.u16(at + 10 + 2 * i).map(usize::from))
            .collect::<Option<_>>()?;
        let points = ends.last().map_or(0, |e| e + 1);
        let mut p = at + 10 + 2 * ends.len();
        p += 2 + self.u16(p)? as usize;
        let mut flags = Vec::with_capacity(points);
        while flags.len() < points {
            let f = *self.data.get(p)?;
            let repeat = if f & 8 != 0 { *self.data.get(p + 1)? } else { 0 };
            p += 1 + (f & 8 != 0) as usize;
            flags.extend(std::iter::repeat_n(f, 1 + repeat as usize));
        }
        flags.truncate(points);
        let xs = self.coords(&flags, &mut p, 2, 16)?;
        let ys = self.coords(&flags, &mut p, 4, 32)?;
        let mut start = 0;
        for end in ends {
            let contour = (start..=end).map(|i| {
                let (x, y) = (*xs.get(i)?, *ys.get(i)?);
                Some((
                    m[0] * x + m[2] * y + m[4],
                    m[1] * x + m[3] * y + m[5],
                    flags[i] & 1 != 0,
                ))
            });
            out.push(contour.collect::<Option<_>>()?);
            start = end + 1;
        }
        Some(())
    }

    fn add_parts(&self, mut p: usize, m: [f32; 6], depth: u8, out: &mut Vec<Vec<Point>>) -> Option<()> {
        let f2dot14 = |at| self.u16(at).map(|v| v as i16 as f32 / 16384.0);
        loop {
            let (flags, part) = (self.u16(p)?, self.u16(p + 2)?);
            p += 4;
            let (dx, dy) = if flags & 1 != 0 {
                p += 4;
                (self.u16(p - 4)? as i16 as f32, self.u16(p - 2)? as i16 as f32)
            } else {
                p += 2;
                (*self.data.get(p - 2)? as i8 as f32, *self.data.get(p - 1)? as i8 as f32)
            };
            let [a, b, c, d] = if flags & 8 != 0 {
                p += 2;
                let s = f2dot14(p - 2)?;
                [s, 0.0, 0.0, s]
            } else if flags & 0x40 != 0 {
                p += 4;
                [f2dot14(p - 4)?, 0.0, 0.0, f2dot14(p - 2)?]
            } else if flags & 0x80 != 0 {
                p += 8;
                [f2dot14(p - 8)?, f2dot14(p - 6)?, f2dot14(p - 4)?, f2dot14(p - 2)?]
            } else {
                [1.0, 0.0, 0.0, 1.0]
            };
            // without ARGS_ARE_XY_VALUES the arguments are points to match, which fonts rarely use
            let (dx, dy) = if flags & 2 != 0 { (dx, dy) } else { (0.0, 0.0) };
            let joined = [
                m[0] * a + m[2] * b,
                m[1] * a + m[3] * b,
                m[0] * c + m[2] * d,
                m[1] * c + m[3] * d,
                m[0] * dx + m[2] * dy + m[4],
                m[1] * dx + m[3] * dy + m[5],
            ];
            self.add(part, joined, depth + 1, out)?;
            if flags & 0x20 == 0 {
                return Some(());
            }
        }
    }

    fn coords(&self, flags: &[u8], p: &mut usize, short: u8, same: u8) -> Option<Vec<f32>> {
        let mut v = 0i32;
        let mut out = Vec::with_capacity(flags.len());
        for &f in flags {
            if f & short != 0 {
                let d = *self.data.get(*p)? as i32;
                *p += 1;
                v += if f & same != 0 { d } else { -d };
            } else if f & same == 0 {
                v += self.u16(*p)? as i16 as i32;
                *p += 2;
            }
            out.push(v as f32);
        }
        Some(out)
    }

    fn offset(&self, g: usize) -> Option<usize> {
        if self.long_loca {
            self.u32(self.loca + 4 * g).map(|o| o as usize)
        } else {
            self.u16(self.loca + 2 * g).map(|o| o as usize * 2)
        }
    }

    fn u16(&self, at: usize) -> Option<u16> {
        u16_at(&self.data, at)
    }

    fn u32(&self, at: usize) -> Option<u32> {
        u32_at(&self.data, at)
    }
}

/// The cmap subtable for Unicode, preferring format 12, which reaches past the first 65536.
fn cmap(data: &[u8], cmap: usize) -> Option<usize> {
    let unicode: Vec<usize> = (0..u16_at(data, cmap + 2)? as usize)
        .filter_map(|i| {
            let record = cmap + 4 + 8 * i;
            let (platform, encoding) = (u16_at(data, record)?, u16_at(data, record + 2)?);
            let at = cmap + u32_at(data, record + 4)? as usize;
            (platform == 0 || platform == 3 && matches!(encoding, 1 | 10)).then_some(at)
        })
        .collect();
    let format = |f| unicode.iter().copied().find(|&t| u16_at(data, t) == Some(f));
    format(12).or_else(|| format(4))
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}
