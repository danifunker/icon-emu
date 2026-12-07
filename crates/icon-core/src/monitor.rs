//! The picture as the ICON's monitor shows it.
//!
//! Programs mix their four colours with fine checkerboards of dots. On the
//! tube these run together: a checkerboard of yellow and dark blue is a
//! creamy white. This draws a 640 x 240 screen at 1280 x 960 that way, fitted
//! by eye and measurement to a photograph of an ICON2 running "Activities for
//! Children": each dot is a soft spot, bright spots swell over dark ones
//! (a 50/50 pattern is brighter than the average of its two colours), and
//! the colours are a little paler than pure red, green and blue. White and
//! black stay as they are: the photograph's haze is the room's light.

/// The picture's size.
pub const WIDTH: usize = 1280;
pub const HEIGHT: usize = 960;

const IN_W: usize = 640;
const IN_H: usize = 240;
/// A spot's standard deviation, in dots across and in lines down.
const SPREAD_X: f32 = 0.8;
const SPREAD_Y: f32 = 0.42;
/// How far each colour goes towards grey.
const PALE: f32 = 0.18;
/// Dots each side of a point that reach it.
const REACH: usize = 3;
/// Numbers in one filtered line (RGBA, the last unused: four at a time is fast).
const LINE: usize = WIDTH * 4;

pub struct Monitor {
    last: Vec<u8>,
    /// Each line of the screen, spread sideways, as light to the power `SWELL`.
    lines: Vec<f32>,
    out: Vec<u8>,
    across: [[f32; 2 * REACH + 1]; 2],
    down: [[f32; 3]; 4],
}

/// Averaging light to this power makes bright spots win. With a display
/// gamma of 2.2 the way back to a pixel is then a fourth root.
const SWELL: f32 = 4.0 / 2.2;

fn weights<const N: usize>(offset: f32, spread: f32) -> [f32; N] {
    let mut w = [0.0; N];
    for (i, w) in w.iter_mut().enumerate() {
        let d = (i as f32 - (N / 2) as f32 - offset) / spread;
        *w = (-0.5 * d * d).exp();
    }
    let sum: f32 = w.iter().sum();
    w.map(|w| w / sum)
}

fn spot(px: [u8; 4]) -> [f32; 4] {
    let light = [px[0], px[1], px[2]].map(|c| (c as f32 / 255.0).powf(2.2));
    let grey = light.iter().sum::<f32>() / 3.0;
    let [r, g, b] = light.map(|c| (c + (grey - c) * PALE).powf(SWELL));
    [r, g, b, 1.0]
}

impl Default for Monitor {
    fn default() -> Self {
        Self::new()
    }
}

impl Monitor {
    pub fn new() -> Self {
        Self {
            last: Vec::new(),
            lines: vec![0.0; IN_H * LINE],
            out: vec![0; WIDTH * HEIGHT * 4],
            // The two halves of a dot, and the four quarters of a line.
            across: [-0.25, 0.25].map(|o| weights(o, SPREAD_X)),
            down: [-0.375, -0.125, 0.125, 0.375].map(|o| weights(o, SPREAD_Y)),
        }
    }

    /// A screen (640 x 240 RGBA) as `WIDTH` x `HEIGHT` RGBA. Anything else
    /// leaves the last picture.
    pub fn draw(&mut self, rgba: &[u8]) -> &[u8] {
        const ROW: usize = IN_W * 4;
        if rgba.len() != ROW * IN_H {
            return &self.out;
        }
        let first = self.last.is_empty();
        let changed: Vec<bool> = (0..IN_H).map(|y| first || self.last[y * ROW..][..ROW] != rgba[y * ROW..][..ROW]).collect();
        for y in (0..IN_H).filter(|y| changed[*y]) {
            self.spread(y, &rgba[y * ROW..][..ROW]);
        }
        for y in 0..IN_H {
            let (above, below) = (y.saturating_sub(1), (y + 1).min(IN_H - 1));
            if changed[above] || changed[y] || changed[below] {
                self.compose(above, y, below);
            }
        }
        self.last.clear();
        self.last.extend_from_slice(rgba);
        &self.out
    }

    fn spread(&mut self, y: usize, row: &[u8]) {
        let mut dots = [[0.0f32; 4]; IN_W + 2 * REACH];
        let (mut was, mut light) = ([0u8; 4], spot([0; 4]));
        for (d, px) in dots[REACH..].iter_mut().zip(row.as_chunks::<4>().0) {
            if *px != was {
                (was, light) = (*px, spot(*px));
            }
            *d = light;
        }
        // The edge dots go on past the edge, so it does not darken.
        let (l, r) = (dots[REACH], dots[REACH + IN_W - 1]);
        dots[..REACH].fill(l);
        dots[REACH + IN_W..].fill(r);
        let out = &mut self.lines[y * LINE..][..LINE];
        for (x, two) in out.as_chunks_mut::<8>().0.iter_mut().enumerate() {
            for (half, w) in two.as_chunks_mut::<4>().0.iter_mut().zip(&self.across) {
                let mut sum = [0.0f32; 4];
                for (d, w) in dots[x..x + 2 * REACH + 1].iter().zip(w) {
                    for c in 0..4 {
                        sum[c] += d[c] * w;
                    }
                }
                *half = sum;
            }
        }
    }

    fn compose(&mut self, above: usize, y: usize, below: usize) {
        let line = |y: usize| &self.lines[y * LINE..][..LINE];
        let (a, m, b) = (line(above), line(y), line(below));
        for (q, w) in self.down.iter().enumerate() {
            let out = &mut self.out[(y * 4 + q) * LINE..][..LINE];
            for (((o, a), m), b) in out.iter_mut().zip(a).zip(m).zip(b) {
                let light = a * w[0] + m * w[1] + b * w[2];
                *o = (light.sqrt().sqrt() * 255.0 + 0.5) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(f: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
        (0..IN_H).flat_map(|y| (0..IN_W).map(move |x| (x, y))).flat_map(|(x, y)| { let [r, g, b] = f(x, y); [r, g, b, 255] }).collect()
    }

    fn at(p: &[u8], x: usize, y: usize) -> [u8; 4] {
        p[(y * WIDTH + x) * 4..][..4].try_into().unwrap()
    }

    #[test]
    fn black_and_white_stay_and_colours_pale() {
        let mut m = Monitor::new();
        assert_eq!(at(m.draw(&screen(|_, _| [255; 3])), 0, 0), [255; 4]);
        assert_eq!(at(m.draw(&screen(|_, _| [0; 3])), 1279, 959), [0, 0, 0, 255]);
        let red = at(m.draw(&screen(|_, _| [255, 0, 0])), 640, 480);
        assert!(red[0] > 220 && red[1] == red[2] && (40..90).contains(&red[1]), "{red:?}");
    }

    /// The clown's face: yellow and dark blue dots (320 mode: two of ours
    /// across) make a light, nearly neutral colour, not a dull average.
    #[test]
    fn a_checkerboard_runs_together_into_a_lighter_colour() {
        let mut m = Monitor::new();
        let p = m.draw(&screen(|x, y| if (x / 2 + y) % 2 == 0 { [255, 255, 0] } else { [0, 0, 0xBB] }));
        let (mut sum, mut least, mut most) = ([0u32; 3], 255, 0);
        for y in 400..408 {
            for x in 600..608 {
                let px = at(p, x, y);
                (0..3).for_each(|c| sum[c] += px[c] as u32);
                (least, most) = (px[0].min(least), px[0].max(most));
            }
        }
        let mean = sum.map(|s| s / 64);
        assert!(mean[0] > 195, "brighter than the plain average, 186: {mean:?}");
        assert!(mean[2] > 120 && mean[0] - mean[2] < 90, "nearly white: {mean:?}");
        assert!(most - least < 90, "the dots hardly show: {least} to {most}");
    }

    #[test]
    fn a_changed_line_gives_the_same_picture_as_drawing_it_all() {
        let one = screen(|x, y| [(x * 3) as u8, (y * 5) as u8, (x ^ y) as u8]);
        let mut two = one.clone();
        two[100 * 640 * 4..][..4000].fill(200);
        two[..8].fill(9);
        let mut m = Monitor::new();
        m.draw(&one);
        assert!(m.draw(&two) == Monitor::new().draw(&two));
        assert!(m.draw(&[]) == Monitor::new().draw(&two), "no screen: the last picture stays");
    }
}
