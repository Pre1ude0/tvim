//! Outlines into coverage, how much of each pixel a glyph covers: each edge adds the area it
//! sweeps across a row, and a running sum along the rows fills in between.

use super::font::Point;

type Xy = (f32, f32);

/// How much of each pixel in a box something covers, from 0 to 1.
pub(super) struct Mask {
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) w: usize,
    pub(super) h: usize,
    pub(super) cover: Vec<f32>,
}

/// `contours`, already in pixels with y going down, as a mask over the pixels they touch.
pub(super) fn fill(contours: &[Vec<Point>]) -> Option<Mask> {
    let mut edges = Vec::new();
    for contour in contours {
        flatten(contour, &mut edges);
    }
    if edges.is_empty() {
        return None;
    }
    let points = edges.iter().flat_map(|&(a, b)| [a, b]);
    let (x0, y0) = points
        .clone()
        .fold((f32::MAX, f32::MAX), |(x, y), p| (x.min(p.0), y.min(p.1)));
    let (x1, y1) = points.fold((f32::MIN, f32::MIN), |(x, y), p| (x.max(p.0), y.max(p.1)));
    let (x, y) = (x0.floor() - 1.0, y0.floor() - 1.0);
    let (w, h) = ((x1 - x).ceil() as usize + 2, (y1 - y).ceil() as usize + 1);
    let mut cover = vec![0.0; w * h + 1];
    for (a, b) in edges {
        edge(&mut cover, w, (a.0 - x, a.1 - y), (b.0 - x, b.1 - y));
    }
    let mut sum = 0.0;
    for c in &mut cover {
        sum += *c;
        *c = f32::min(sum.abs(), 1.0);
    }
    cover.truncate(w * h);
    Some(Mask {
        x: x as i32,
        y: y as i32,
        w,
        h,
        cover,
    })
}

/// A contour of TrueType points as straight edges: between two points off the curve there's
/// one on it, halfway.
fn flatten(c: &[Point], edges: &mut Vec<(Xy, Xy)>) {
    let n = c.len();
    if n < 2 {
        return;
    }
    let xy = |p: Point| (p.0, p.1);
    let mid = |a: Xy, b: Xy| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let (first, from, count) = match c.iter().position(|p| p.2) {
        Some(i) => (xy(c[i]), i + 1, n - 1),
        None => (mid(xy(c[n - 1]), xy(c[0])), 0, n),
    };
    let mut pen = first;
    let mut control = None;
    for k in 0..count {
        let p = c[(from + k) % n];
        match (control, p.2) {
            (None, true) => {
                edges.push((pen, xy(p)));
                pen = xy(p);
            }
            (None, false) => control = Some(xy(p)),
            (Some(ctl), true) => {
                curve(pen, ctl, xy(p), edges);
                pen = xy(p);
                control = None;
            }
            (Some(ctl), false) => {
                let between = mid(ctl, xy(p));
                curve(pen, ctl, between, edges);
                pen = between;
                control = Some(xy(p));
            }
        }
    }
    match control {
        Some(ctl) => curve(pen, ctl, first, edges),
        None => edges.push((pen, first)),
    }
}

/// A quadratic curve in enough straight pieces to stay within a tenth of a pixel of it.
fn curve(a: Xy, ctl: Xy, b: Xy, edges: &mut Vec<(Xy, Xy)>) {
    let bend = (a.0 - 2.0 * ctl.0 + b.0).hypot(a.1 - 2.0 * ctl.1 + b.1);
    let pieces = (bend * 1.25).sqrt().ceil().clamp(1.0, 32.0) as usize;
    let mut from = a;
    for i in 1..=pieces {
        let t = i as f32 / pieces as f32;
        let (u, v, w) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
        let to = (u * a.0 + v * ctl.0 + w * b.0, u * a.1 + v * ctl.1 + w * b.1);
        edges.push((from, to));
        from = to;
    }
}

// font-rs's way of laying an edge into the sums: the share of each pixel to the right of
// the edge, row by row
fn edge(cover: &mut [f32], w: usize, a: Xy, b: Xy) {
    if a.1 == b.1 {
        return;
    }
    let (dir, (x0, y0), (x1, y1)) = if a.1 < b.1 { (1.0, a, b) } else { (-1.0, b, a) };
    let dxdy = (x1 - x0) / (y1 - y0);
    let mut x = x0;
    for row in y0 as usize..y1.ceil() as usize {
        let dy = ((row + 1) as f32).min(y1) - (row as f32).max(y0);
        let next = x + dxdy * dy;
        let d = dy * dir;
        let (left, right) = if x < next { (x, next) } else { (next, x) };
        let start = row * w;
        let (l, r) = (left.floor() as usize, right.ceil() as usize);
        if r <= l + 1 {
            let middle = (x + next) / 2.0 - l as f32;
            cover[start + l] += d - d * middle;
            cover[start + l + 1] += d * middle;
        } else {
            let s = (right - left).recip();
            let lf = left - l as f32;
            let first = s * (1.0 - lf) * (1.0 - lf) / 2.0;
            let rf = right - r as f32 + 1.0;
            let last = s * rf * rf / 2.0;
            cover[start + l] += d * first;
            if r == l + 2 {
                cover[start + l + 1] += d * (1.0 - first - last);
            } else {
                let second = s * (1.5 - lf);
                cover[start + l + 1] += d * (second - first);
                for col in l + 2..r - 1 {
                    cover[start + col] += d * s;
                }
                let before_last = second + (r - l - 3) as f32 * s;
                cover[start + r - 1] += d * (1.0 - before_last - last);
            }
            cover[start + r] += d * last;
        }
        x = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_covers_its_pixels_and_half_of_those_it_halves() {
        let square = vec![(1.0, 1.0, true), (3.5, 1.0, true), (3.5, 3.0, true), (1.0, 3.0, true)];
        let mask = fill(&[square]).unwrap();
        let at = |x: i32, y: i32| mask.cover[(y - mask.y) as usize * mask.w + (x - mask.x) as usize];
        assert!((at(1, 1) - 1.0).abs() < 1e-4 && (at(2, 2) - 1.0).abs() < 1e-4);
        assert!((at(3, 1) - 0.5).abs() < 1e-4, "{}", at(3, 1));
        assert!(at(0, 1).abs() < 1e-4 && at(1, 0).abs() < 1e-4 && at(4, 2).abs() < 1e-4);
    }

    #[test]
    fn a_curve_bends_between_its_points() {
        // a circle of four curves: off-curve corners with on-curve points between
        let circle = vec![
            (10.0, 0.0, false),
            (10.0, 10.0, false),
            (0.0, 10.0, false),
            (0.0, 0.0, false),
        ];
        let mask = fill(&[circle]).unwrap();
        let at = |x: i32, y: i32| mask.cover[(y - mask.y) as usize * mask.w + (x - mask.x) as usize];
        assert!((at(5, 5) - 1.0).abs() < 1e-4);
        assert!(at(0, 0) < 0.1, "a corner the curve rounds off: {}", at(0, 0));
    }
}
