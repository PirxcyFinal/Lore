//! The mark: a broken pi drawn in scanlines, in a purple gradient that drifts across it.
//!
//! `bars` is the only description of the shape. The window paints those bars as they are, and `icon` fills the
//! same bars into pixels for the app icon, so the two cannot drift apart.

/// One scanline's worth of the mark, in a unit square with y pointing down.
pub struct Bar {
    pub x0: f32,
    pub x1: f32,
    pub y0: f32,
    pub y1: f32,
    /// Which broken-off piece it belongs to, 0 to 3: the pieces are what the intro flies in.
    pub piece: usize,
}

/// The pi before it broke: the top bar, a short left leg and a long right one, as (x0, x1, y0, y1).
const STROKES: [(f32, f32, f32, f32); 3] = [(0.11, 0.89, 0.17, 0.33), (0.25, 0.41, 0.33, 0.62), (0.57, 0.73, 0.33, 0.80)];

/// How far each piece has slid from where it belongs: the left half, the right half (a hairline, so the bar still
/// reads as one), the foot snapped off the right leg, and a chip off the bar's top corner.
const SLID: [(f32, f32); 4] = [(0.0, 0.0), (0.02, 0.0), (-0.02, 0.07), (0.04, -0.035)];

/// Every piece where it rests, for `bars`.
pub const BROKEN: [f32; 4] = [1.0; 4];

/// The mark as `rows` scanlines down the square, with each piece `open` of the way along its slide: at 0 the
/// pi is whole, at 1 the piece is where it rests, and past 1 it has been thrown further than that.
pub fn bars(rows: usize, open: [f32; 4]) -> Vec<Bar> {
    let mut bars = Vec::new();
    let row = 1.0 / rows as f32;
    for r in 0..rows {
        let (y0, mid) = (r as f32 * row, (r as f32 + 0.5) * row);
        for (i, &(x0, x1, top, bottom)) in STROKES.iter().enumerate() {
            if mid < top || mid >= bottom {
                continue;
            }
            // Where this row meets the cracks, and which piece lies before each. Two cross the top bar, one
            // between the legs and one near its end; one crosses the right leg. They all lean, so each row is
            // cut at a different place.
            let (cuts, pieces): (&[f32], &[usize]) = match i {
                0 => (&[0.50 - (mid - 0.17) * 0.55, 0.80 + (mid - 0.17) * 0.9], &[0, 1, 3]),
                2 => (&[0.57 + (mid - 0.57) / 0.6], &[2, 1]),
                _ => (&[], &[0]),
            };
            let mut from = x0;
            for (n, &piece) in pieces.iter().enumerate() {
                let to = cuts.get(n).map_or(x1, |cut| cut.clamp(from, x1));
                let (dx, dy) = (SLID[piece].0 * open[piece], SLID[piece].1 * open[piece]);
                // In short lengths, so the gradient can bend along a long bar.
                let parts = ((to - from) / 0.04).ceil() as usize;
                for p in 0..parts {
                    let at = |p: usize| from + (to - from) * p as f32 / parts as f32 + dx;
                    bars.push(Bar { x0: at(p), x1: at(p + 1), y0: y0 + dy, y1: y0 + dy + row * 0.64, piece });
                }
                from = to;
            }
        }
    }
    bars
}

const STOPS: [[f32; 3]; 4] = [[0.38, 0.16, 1.0], [0.67, 0.22, 0.98], [0.98, 0.33, 0.90], [0.60, 0.42, 1.0]];

/// The colour at a point of the unit square, `t` seconds in. The gradient runs corner to corner and comes
/// round every eight seconds.
pub fn color(x: f32, y: f32, t: f32) -> [f32; 3] {
    let at = (x * 0.55 + y * 0.4 - t / 8.0).rem_euclid(1.0) * STOPS.len() as f32;
    let (from, to) = (STOPS[at as usize % STOPS.len()], STOPS[(at as usize + 1) % STOPS.len()]);
    let f = at.fract() * at.fract() * (3.0 - 2.0 * at.fract());
    [0, 1, 2].map(|c| from[c] + (to[c] - from[c]) * f)
}

/// The app icon as RGBA, transparent between the scanlines and around the mark.
pub fn icon(size: u32) -> Vec<u8> {
    // Drawn three times the size and averaged down, which is all the smoothing the edges get.
    const FINE: u32 = 3;
    let n = size * FINE;
    let mut fine = vec![[0.0f32; 4]; (n * n) as usize];
    for bar in bars(20, BROKEN) {
        let px = |v: f32| ((v * n as f32).round() as u32).min(n);
        for y in px(bar.y0)..px(bar.y1) {
            for x in px(bar.x0)..px(bar.x1) {
                let [r, g, b] = color((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32, 0.0);
                fine[(y * n + x) as usize] = [r, g, b, 1.0];
            }
        }
    }
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let mut sum = [0.0f32; 4];
            for (fy, fx) in (0..FINE).flat_map(|fy| (0..FINE).map(move |fx| (fy, fx))) {
                let p = fine[((y * FINE + fy) * n + x * FINE + fx) as usize];
                // Colour weighted by cover, so the bars don't pick up a dark fringe.
                sum = [sum[0] + p[0] * p[3], sum[1] + p[1] * p[3], sum[2] + p[2] * p[3], sum[3] + p[3]];
            }
            let cover = sum[3].max(1e-6);
            rgba.extend([sum[0] / cover, sum[1] / cover, sum[2] / cover, sum[3] / (FINE * FINE) as f32].map(|v| (v * 255.0).round() as u8));
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_stays_inside_its_square() {
        // Whole, at rest, and thrown twice as far as it rests, which is further than the cracks ever open.
        for open in [0.0, 1.0, 2.0] {
            let bars = bars(26, [open; 4]);
            assert!(bars.len() > 50);
            assert!(bars.iter().all(|b| b.x0 >= 0.0 && b.x1 <= 1.0 && b.y0 >= 0.0 && b.y1 <= 1.0 && b.x0 < b.x1), "open {open}");
        }
        assert_eq!(icon(32).len(), 32 * 32 * 4);
    }

    #[test]
    fn only_the_scanlines_are_opaque() {
        let pixels = icon(100);
        let alpha = |x: usize, y: usize| pixels[(y * 100 + x) * 4 + 3];
        assert_eq!(alpha(50, 50), 0);
        assert_eq!(alpha(30, 21), 255);
        assert_eq!(alpha(30, 24), 0);
    }
}
