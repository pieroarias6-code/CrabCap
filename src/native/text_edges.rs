//! Reduce horizontal RGB subpixel fringes before H.264 chroma subsampling.
type Pixel = [u8; 4];

#[inline]
fn neutral([b, g, r, _]: Pixel) -> bool {
    r.max(g).max(b) - r.min(g).min(b) <= 16
}

// A small monochrome glyph has paired blue and red fringes between
// neutral pixels. A colored glyph generally has a consistent hue instead.
fn is_stroke(left: Pixel, run: &[Pixel], right: Pixel) -> bool {
    if !neutral(left) || !neutral(right) {
        return false;
    }
    let mut lo = left[1].min(right[1]);
    let mut hi = left[1].max(right[1]);
    let mut blue = 0i32;
    let mut red = 0i32;
    for &[b, g, r, _] in run {
        lo = lo.min(g);
        hi = hi.max(g);
        blue += i32::from(b.saturating_sub(r));
        red += i32::from(r.saturating_sub(b));
    }
    if hi - lo < 36 {
        return false;
    }
    if blue.max(red) >= 16 && blue.min(red) * 4 >= blue.max(red) {
        return true;
    }
    // A single transition can end on a solid white/black stem.
    if left[1].abs_diff(right[1]) < 90 || run.len() > 2 {
        return false;
    }
    let brighter = right[1] > left[1];
    run.iter().all(|&[b, g, r, _]| {
        (b > r) == brighter && g >= b.min(r).saturating_sub(6) && g <= b.max(r).saturating_add(6)
    })
}

// One flag per pixel. The fixed-size map lets LLVM vectorize the scan.
#[inline]
fn color_mask(block: &[Pixel; 16]) -> u16 {
    let mut mask = 0;
    for (i, p) in block.iter().enumerate() {
        mask |= u16::from(!neutral(*p)) << i;
    }
    mask
}

// Sample only the tightly packed CPU copy, never the mapped GPU surface.
// UI backgrounds tend to repeat the same gray, unlike shaded game surfaces.
const COLS: usize = 32;
const ROWS: usize = 18;
const SAMPLES: usize = ROWS * COLS;
#[derive(Default)]
pub(super) struct Filter {
    active: bool,
    previous: Option<[[u8; COLS]; ROWS]>,
    cooldown: u8,
}

impl Filter {
    pub(super) fn apply(&mut self, data: &mut [u8], row: usize) {
        let height = data.len() / row;
        let width = row / 4;
        if width < 4 || height == 0 {
            return;
        }
        let mut tones = [0u16; 256];
        let mut changed = 0;
        let initialized = self.previous.is_some();
        let previous = self.previous.get_or_insert([[0; COLS]; ROWS]);
        for (y, samples) in previous.iter_mut().enumerate() {
            let offset = ((2 * y + 1) * height / (2 * ROWS)) * row;
            let line = data[offset..offset + row].as_chunks::<4>().0;
            for (x, last) in samples.iter_mut().enumerate() {
                let i = (2 * x + 1) * (width - 3) / (2 * COLS);
                let p = line[i];
                let brightness =
                    ((u16::from(p[0]) + 2 * u16::from(p[1]) + u16::from(p[2])) >> 2) as u8;
                changed += usize::from(brightness.abs_diff(*last) > 16);
                *last = brightness;
                if p == line[i + 1] && p == line[i + 2] && p == line[i + 3] && neutral(p) {
                    tones[brightness as usize] += 1;
                }
            }
        }
        // A short hold and separate thresholds keep the filter from flickering.
        // A light panel over a dark desktop may repaint between capture
        // callbacks. Treat two large, flat background tones as a stable UI.
        let (mut dominant, mut second) = (0usize, 0usize);
        for n in tones.map(usize::from) {
            if n > dominant {
                second = dominant;
                dominant = n;
            } else {
                second = second.max(n);
            }
        }
        if dominant * 2 >= SAMPLES || (dominant + second) * 3 >= 2 * SAMPLES {
            self.cooldown = 0;
        } else if initialized && changed * 100 >= 15 * SAMPLES {
            self.cooldown = 4;
        }
        let threshold = if self.active { 12 } else { 20 };
        self.active = dominant * 100 >= SAMPLES * threshold && self.cooldown == 0;
        self.cooldown = self.cooldown.saturating_sub(1);
        if self.active {
            for line in data.chunks_exact_mut(row) {
                filter_row(line.as_chunks_mut::<4>().0);
            }
        }
    }
}

fn filter_row(pixels: &mut [Pixel]) {
    let mut start = None;
    let mut transition = |dst: &mut [Pixel], x: usize| {
        if let Some(from) = start.take() {
            if from > 0 && x - from <= 24 && is_stroke(dst[from - 1], &dst[from..x], dst[x]) {
                for pixel in &mut dst[from..x] {
                    let [b, g, r, a] = *pixel;
                    let y = ((54 * u16::from(r) + 183 * u16::from(g) + 19 * u16::from(b) + 128)
                        >> 8) as u8;
                    *pixel = [y, y, y, a];
                }
            }
        } else {
            start = Some(x);
        }
    };
    // Scan each block before editing. A completed run never includes the
    // neutral boundary pixel that may start the next stroke.
    let blocks = pixels.len() / 16;
    let mut prev = 0u16;
    for i in 0..blocks {
        let mask = color_mask(&pixels.as_chunks::<16>().0[i]);
        let mut edges = mask ^ ((mask << 1) | prev);
        prev = mask >> 15;
        while edges != 0 {
            transition(pixels, 16 * i + edges.trailing_zeros() as usize);
            edges &= edges - 1;
        }
    }
    for i in 16 * blocks..pixels.len() {
        let current = u16::from(!neutral(pixels[i]));
        if current != prev {
            transition(pixels, i);
            prev = current;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypasses_color_and_reactivates_for_text() {
        let mut filter = Filter::default();
        let gray = [26, 26, 26, 255];
        let stroke = [[210, 120, 40, 255], [40, 120, 210, 255]];
        let mut scene = vec![[180, 90, 25, 255]; 320 * 180];
        scene[43..47].copy_from_slice(&[gray, stroke[0], stroke[1], gray]);
        let mut ui = vec![gray; 320 * 180];
        ui[44..46].copy_from_slice(&stroke);
        for _ in 0..2 {
            let mut desktop = ui.clone();
            filter.apply(desktop.as_flattened_mut(), 320 * 4);
            assert!(filter.active && neutral(desktop[44]) && neutral(desktop[45]));
            let mut game = scene.clone();
            filter.apply(game.as_flattened_mut(), 320 * 4);
            assert_eq!(game, scene);
            assert!(!filter.active);
        }
    }

    #[test]
    fn keeps_previous_decision_in_threshold_band() {
        for active in [true, false] {
            let mut filter = Filter {
                active,
                ..Default::default()
            };
            let mut frame = vec![[180, 90, 25, 255]; 320 * 180];
            frame[..320 * 30].fill([18, 18, 18, 255]);
            filter.apply(frame.as_flattened_mut(), 320 * 4);
            assert_eq!(filter.active, active);
        }
    }

    #[test]
    fn pauses_during_motion_and_recovers_on_a_still_scene() {
        let mut filter = Filter::default();
        let mut frame = vec![[20, 20, 20, 255]; 320 * 180];
        frame[320 * 60..].fill([120, 180, 210, 255]);
        filter.apply(frame.as_flattened_mut(), 320 * 4);
        assert!(filter.active);
        for value in [10, 120, 20, 150] {
            frame[320 * 60..].fill([0, value, 90, 255]);
            filter.apply(frame.as_flattened_mut(), 320 * 4);
            assert!(!filter.active);
        }
        for _ in 0..4 {
            filter.apply(frame.as_flattened_mut(), 320 * 4);
        }
        assert!(filter.active);
    }

    #[test]
    fn repainting_two_neutral_panels_does_not_suspend_text() {
        let mut filter = Filter::default();
        let mut frame = vec![[24, 24, 24, 255]; 320 * 180];
        filter.apply(frame.as_flattened_mut(), 320 * 4);
        for tone in [255, 32, 220, 16] {
            frame[320 * 90..].fill([tone, tone, tone, 255]);
            frame[..320 * 18].fill([100, 61, 24, 255]);
            frame[320 * 160..].fill([100, 61, 24, 255]);
            filter.apply(frame.as_flattened_mut(), 320 * 4);
            assert!(filter.active);
        }
    }

    #[test]
    fn handles_small_and_unaligned_widths() {
        for w in [4, 16, 18, 126, 133, 1922] {
            let mut data = vec![24; w * 16 * 4];
            Filter::default().apply(&mut data, w * 4);
            assert!(data.iter().all(|&b| b == 24));
        }
    }

    #[test]
    fn catches_strokes_across_blocks_and_tail_without_changing_colored_ink() {
        let bg = [24, 24, 24, 255];
        let blue = [250, 140, 28, 255];
        for offset in 1..=34 {
            let mut input = [bg; 39];
            input[offset..offset + 3].copy_from_slice(&[
                [122, 24, 24, 255],
                [193, 255, 193, 255],
                [24, 24, 122, 255],
            ]);
            input[offset + 4] = blue;
            let mut out = input;
            filter_row(&mut out);
            assert!(out[offset..offset + 3].iter().all(|p| neutral(*p)));
            assert_eq!(out[offset + 4], blue);
        }
    }

    #[test]
    fn neutralizes_both_sides_of_thin_strokes() {
        let dark = [22, 22, 22, 255];
        let white = [255; 4];
        for bg in [dark, white] {
            for (p, q) in [
                ([240, 155, 60, 205], [65, 135, 230, 255]),
                ([65, 135, 230, 255], [240, 155, 60, 205]),
            ] {
                let input = [bg, p, q, bg];
                let mut out = input;
                filter_row(&mut out);
                assert_eq!(out[0], bg);
                assert_eq!(out[3], bg);
                for i in [1, 2] {
                    assert!(neutral(out[i]));
                    assert_eq!(input[i][3], out[i][3]);
                    assert!(out[i][0].abs_diff(input[i][1]) < 22);
                }
            }
        }
    }
    #[test]
    fn preserves_colored_blocks_gray_edges_and_alpha() {
        let bg = [24, 24, 24, 255];
        let red = [0, 0, 255, 255];
        let green = [0, 220, 10, 224];
        let input = [bg, red, red, bg, green, bg, [235; 4], bg];
        let mut out = input;
        filter_row(&mut out);
        assert_eq!(input, out);
    }
}
