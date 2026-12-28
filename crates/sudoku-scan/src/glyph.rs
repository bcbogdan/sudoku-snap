use crate::grid::{Bounds, CELL, Flat};
use crate::ink::{Component, Components, Ink};
use crate::style::{Style, Tint};

pub const PATCH: usize = 28;

/// Ink of one cell's digit, centred and scaled to a fixed size: 0 is paper, 1 is ink.
pub type Patch = [f32; PATCH * PATCH];

pub(crate) struct Glyph {
    pub patch: Patch,
    /// Gray levels between the digit and its cell.
    pub contrast: f32,
    /// Whether its ink runs into the edge of the cell.
    on_edge: bool,
    pub style: Style,
}

#[cfg(test)]
impl Glyph {
    pub fn new(patch: Patch, contrast: f32) -> Self {
        Self {
            patch,
            contrast,
            on_edge: false,
            style: Style::default(),
        }
    }
}

pub(crate) enum Content {
    Blank,
    /// Ink that is too substantial to ignore but has no digit-like shape.
    Unclear,
    Glyph(Box<Glyph>),
}

const FAINTEST_INK: f32 = 12.0;
/// Longest side, because the page may lie on its side.
const SMALLEST_DIGIT: usize = 20;

struct Cell {
    colours: Vec<[u8; 3]>,
    width: usize,
    height: usize,
    /// Difference from the paper, positive for ink.
    ink: Vec<f32>,
    noise: f32,
}

pub(crate) fn isolate(image: &Flat, bounds: Bounds, light_on_dark: bool) -> Content {
    let Some(mut cell) = Cell::cut(image, bounds, light_on_dark) else {
        return Content::Unclear;
    };
    let found = cell.content();
    if matches!(&found, Content::Glyph(glyph) if !glyph.on_edge) {
        return found;
    }
    // The edge of a shadow looks like ink that reaches out of the cell, or like noise.
    if cell.peak() > FAINTEST_INK {
        let levelled = cell.levelled().content();
        if matches!(&levelled, Content::Glyph(glyph) if !glyph.on_edge) {
            return levelled;
        }
    }
    if matches!(found, Content::Glyph(_)) {
        return found;
    }
    // A highlighted cell may use the opposite colours from the rest of the grid.
    for value in &mut cell.ink {
        *value = -*value;
    }
    match cell.content() {
        Content::Glyph(glyph) if glyph.contrast > 3.0 * FAINTEST_INK => Content::Glyph(glyph),
        _ => found,
    }
}

impl Cell {
    fn cut(flat: &Flat, bounds: Bounds, light_on_dark: bool) -> Option<Self> {
        let image = &flat.gray;
        const INSET: usize = 4;
        let (left, top) = (bounds.left + INSET, bounds.top + INSET);
        let (right, bottom) = (bounds.right - INSET, bounds.bottom - INSET);
        if right < left + CELL / 2 || bottom < top + CELL / 2 {
            return None;
        }
        let (width, height) = (right - left, bottom - top);
        let mut values = Vec::with_capacity(width * height);
        for y in top..bottom {
            values.extend(
                image.data[y * image.width..][left..right]
                    .iter()
                    .map(|&value| f32::from(value)),
            );
        }
        let (paper, noise) = Plane::fit(&values, width);
        let sign = if light_on_dark { 1.0 } else { -1.0 };
        let ink = (0..values.len())
            .map(|at| sign * (values[at] - paper.at(at % width, at / width)))
            .collect();
        let colours = if flat.colours.is_empty() {
            Vec::new()
        } else {
            (top..bottom)
                .flat_map(|y| &flat.colours[y * image.width..][left..right])
                .copied()
                .collect()
        };
        Some(Self {
            colours,
            width,
            height,
            ink,
            noise,
        })
    }

    /// The same cell with ink measured against its neighbourhood instead of the whole cell.
    fn levelled(&self) -> Self {
        const REACH: usize = 22;
        let ink = |x: usize, y: usize| self.ink[y * self.width + x];
        let around = |at: usize, end: usize| at.saturating_sub(REACH)..(at + REACH + 1).min(end);
        let mut across = Vec::with_capacity(self.ink.len());
        for y in 0..self.height {
            across.extend((0..self.width).map(|x| {
                let near = around(x, self.width);
                let count = near.len() as f32;
                near.map(|x| ink(x, y)).sum::<f32>() / count
            }));
        }
        let mut levelled = Vec::with_capacity(self.ink.len());
        for y in 0..self.height {
            levelled.extend((0..self.width).map(|x| {
                let near = around(y, self.height);
                let count = near.len() as f32;
                let mean = near.map(|y| across[y * self.width + x]).sum::<f32>() / count;
                ink(x, y) - mean
            }));
        }
        Self {
            colours: self.colours.clone(),
            ink: levelled,
            ..*self
        }
    }

    fn content(&self) -> Content {
        let peak = self.peak();
        let threshold = (0.45 * peak).max(3.0 * self.noise).max(FAINTEST_INK);
        if peak < threshold {
            return Content::Blank;
        }
        let mut mask = Ink {
            width: self.width,
            height: self.height,
            data: self.ink.iter().map(|&value| value > threshold).collect(),
        };
        erase_lines(&mut mask);
        let components = Components::find(&mask);
        let Some((members, extent, on_edge)) = self.digit(&components.items) else {
            let central = (self.height / 4..self.height * 3 / 4)
                .flat_map(|y| &mask.data[y * self.width..][self.width / 4..self.width * 3 / 4])
                .filter(|&&ink| ink)
                .count();
            return if central > 100 {
                Content::Unclear
            } else {
                Content::Blank
            };
        };
        let is_digit = |at: usize| match components.labels[at] {
            0 => false,
            label => members[label as usize - 1],
        };
        Content::Glyph(Box::new(Glyph {
            style: self.style(is_digit, extent),
            patch: self.patch(&components.labels, &members, extent, peak),
            contrast: peak,
            on_edge,
        }))
    }

    /// The darkest ink away from the cell's lines, ignoring isolated specks.
    fn peak(&self) -> f32 {
        let (x, y) = (self.width / 6, self.height / 6);
        let mut middle: Vec<f32> = (y..self.height - y)
            .flat_map(|row| &self.ink[row * self.width..][x..self.width - x])
            .copied()
            .collect();
        let rank = middle.len() * 98 / 100;
        *middle.select_nth_unstable_by(rank, f32::total_cmp).1
    }

    /// The largest digit-sized component near the centre and the pieces belonging to it.
    fn digit(&self, items: &[Component]) -> Option<(Vec<bool>, Component, bool)> {
        let central = |item: &Component| {
            (item.left + item.right).abs_diff(self.width) <= self.width / 2
                && (item.top + item.bottom).abs_diff(self.height) <= self.height / 2
        };
        let on_edge = |item: &Component| {
            item.left == 0
                || item.top == 0
                || item.right == self.width
                || item.bottom == self.height
        };
        let (main, &(mut extent)) = items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                central(item)
                    && item.width().max(item.height()) >= SMALLEST_DIGIT
                    && item.width().min(item.height()) >= 4
                    && item.width() <= self.width * 4 / 5
                    && item.area >= 60
            })
            .max_by_key(|(_, item)| (!on_edge(item), item.area))?;
        let main_on_edge = on_edge(&extent);
        let mut members = vec![false; items.len()];
        members[main] = true;
        // Worn or thresholded strokes leave gaps; collect nearby pieces until none are left.
        loop {
            let next = items.iter().enumerate().find(|(at, item)| {
                !members[*at]
                    && item.area >= 15
                    && !on_edge(item)
                    && distance(item, &extent) <= 8
                    && union(item, &extent).width() <= self.width * 17 / 20
                    && union(item, &extent).height() <= self.height * 9 / 10
            });
            let Some((at, item)) = next else { break };
            members[at] = true;
            extent = union(item, &extent);
        }
        Some((members, extent, main_on_edge))
    }

    fn style(&self, is_digit: impl Fn(usize) -> bool, extent: Component) -> Style {
        let (mut area, mut outline) = (0usize, 0usize);
        for y in extent.top..extent.bottom {
            for x in extent.left..extent.right {
                let at = y * self.width + x;
                if !is_digit(at) {
                    continue;
                }
                area += 1;
                let inside = x > 0
                    && y > 0
                    && x + 1 < self.width
                    && y + 1 < self.height
                    && [at - 1, at + 1, at - self.width, at + self.width]
                        .into_iter()
                        .all(&is_digit);
                outline += usize::from(!inside);
            }
        }
        let across = |x: usize| x as f32 / self.width as f32;
        let down = |y: usize| y as f32 / self.height as f32;
        Style {
            extent: [
                across(extent.left),
                down(extent.top),
                across(extent.right),
                down(extent.bottom),
            ],
            stroke: 2.0 * area as f32 / outline.max(1) as f32 / CELL as f32,
            tint: self.tint(is_digit),
        }
    }

    fn tint(&self, is_digit: impl Fn(usize) -> bool) -> Option<Tint> {
        let peak = self.peak();
        let (mut ink, mut paper) = ([0f32; 3], [0f32; 3]);
        let (mut ink_count, mut paper_count) = (0f32, 0f32);
        for (at, colour) in self.colours.iter().enumerate() {
            // Blurred edges mix both, so only clear cases count.
            let (sum, count) = if is_digit(at) && self.ink[at] > 0.75 * peak {
                (&mut ink, &mut ink_count)
            } else if self.ink[at].abs() < 0.15 * peak {
                (&mut paper, &mut paper_count)
            } else {
                continue;
            };
            *count += 1.0;
            for (sum, value) in sum.iter_mut().zip(colour) {
                *sum += f32::from(*value);
            }
        }
        if ink_count < 5.0 || paper_count < 5.0 {
            return None;
        }
        // Dividing by the paper cancels the colour of the light.
        let dimmed: [f32; 3] = std::array::from_fn(|channel| {
            let (ink, paper) = (ink[channel] / ink_count, paper[channel] / paper_count);
            (paper - ink) / paper.max(ink).max(1.0)
        });
        let mean = dimmed.iter().sum::<f32>() / 3.0;
        let brightness = paper.iter().sum::<f32>().max(1.0);
        Some(Tint {
            ink: dimmed.map(|channel| channel - mean),
            paper: paper.map(|channel| channel / brightness),
        })
    }

    fn patch(&self, labels: &[u32], members: &[bool], extent: Component, peak: f32) -> Patch {
        const SAMPLES: usize = 3;
        let side = extent.width().max(extent.height()) as f32 * 1.25;
        let step = side / (PATCH * SAMPLES) as f32;
        let left = (extent.left + extent.right) as f32 / 2.0 - side / 2.0;
        let top = (extent.top + extent.bottom) as f32 / 2.0 - side / 2.0;
        let mut patch = [0.0; PATCH * PATCH];
        for sample_y in 0..PATCH * SAMPLES {
            let y = top + (sample_y as f32 + 0.5) * step;
            for sample_x in 0..PATCH * SAMPLES {
                let x = left + (sample_x as f32 + 0.5) * step;
                if x < 0.0 || y < 0.0 || x >= self.width as f32 || y >= self.height as f32 {
                    continue;
                }
                let at = y as usize * self.width + x as usize;
                let label = labels[at] as usize;
                if label == 0 || members[label - 1] {
                    patch[sample_y / SAMPLES * PATCH + sample_x / SAMPLES] +=
                        (self.ink[at] / peak).clamp(0.0, 1.0) / (SAMPLES * SAMPLES) as f32;
                }
            }
        }
        patch
    }
}

/// Removes what is left of the cell's own lines along its edges.
fn erase_lines(mask: &mut Ink) {
    const DEPTH: usize = 16;
    let (width, height) = (mask.width, mask.height);
    let is_line = |mask: &Ink, start: usize, step: usize, count: usize| {
        let ink = (0..count).filter(|at| mask.data[start + at * step]).count();
        ink * 9 > count * 5
    };
    let sides = [
        (0, width, 1, width),
        ((height - 1) * width, width.wrapping_neg(), 1, width),
        (0, 1, width, height),
        (width - 1, 1usize.wrapping_neg(), width, height),
    ];
    for (edge, inwards, step, count) in sides {
        let start = |depth: usize| edge.wrapping_add(inwards.wrapping_mul(depth));
        let deepest = (0..DEPTH)
            .rev()
            .find(|&depth| is_line(mask, start(depth), step, count));
        for depth in 0..deepest.map_or(0, |depth| depth + 2) {
            for at in 0..count {
                mask.data[start(depth) + at * step] = false;
            }
        }
    }
}

fn distance(a: &Component, b: &Component) -> usize {
    let across = a
        .left
        .saturating_sub(b.right)
        .max(b.left.saturating_sub(a.right));
    let down = a
        .top
        .saturating_sub(b.bottom)
        .max(b.top.saturating_sub(a.bottom));
    across.max(down)
}

fn union(a: &Component, b: &Component) -> Component {
    Component {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
        area: a.area + b.area,
    }
}

/// Paper brightness across a cell, assumed to change evenly.
#[derive(Clone, Copy)]
struct Plane {
    base: f32,
    across: f32,
    down: f32,
}

impl Plane {
    fn at(&self, x: usize, y: usize) -> f32 {
        self.base + self.across * x as f32 + self.down * y as f32
    }

    /// Fits the majority brightness and returns the typical deviation from it.
    fn fit(values: &[f32], width: usize) -> (Self, f32) {
        const STRIDE: usize = 3;
        let height = values.len() / width;
        let samples: Vec<(f32, f32, f32)> = (0..height)
            .step_by(STRIDE)
            .flat_map(|y| (0..width).step_by(STRIDE).map(move |x| (x, y)))
            .map(|(x, y)| (x as f32, y as f32, values[y * width + x]))
            .collect();
        let (base, mut noise) = densest_half(samples.iter().map(|sample| sample.2).collect());
        let mut plane = Self {
            base,
            across: 0.0,
            down: 0.0,
        };
        for _ in 0..4 {
            let error = |&(x, y, value): &(f32, f32, f32)| {
                value - plane.base - plane.across * x - plane.down * y
            };
            // Growing would let the fit drift towards the digit and take it for paper.
            let typical = median(samples.iter().map(|sample| error(sample).abs()).collect());
            noise = noise.min(1.48 * typical);
            let limit = (2.5 * noise).max(4.0);
            let paper: Vec<_> = samples
                .iter()
                .filter(|sample| error(sample).abs() <= limit)
                .copied()
                .collect();
            let Some(better) = Self::least_squares(&paper) else {
                break;
            };
            plane = better;
        }
        (plane, noise)
    }

    fn least_squares(samples: &[(f32, f32, f32)]) -> Option<Self> {
        let count = samples.len() as f32;
        let mean =
            |part: fn(&(f32, f32, f32)) -> f32| samples.iter().map(part).sum::<f32>() / count;
        let (mean_x, mean_y, mean_value) = (mean(|s| s.0), mean(|s| s.1), mean(|s| s.2));
        let (mut xx, mut xy, mut yy, mut xv, mut yv) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (x, y, value) in samples {
            let (x, y, value) = (x - mean_x, y - mean_y, value - mean_value);
            xx += x * x;
            xy += x * y;
            yy += y * y;
            xv += x * value;
            yv += y * value;
        }
        let determinant = xx * yy - xy * xy;
        if determinant.is_nan() || determinant <= 1.0 {
            return None;
        }
        let across = (xv * yy - yv * xy) / determinant;
        let down = (yv * xx - xv * xy) / determinant;
        Some(Self {
            base: mean_value - across * mean_x - down * mean_y,
            across,
            down,
        })
    }
}

/// Centre and spread of the closest-packed half of the values. Unlike the median, this
/// stays on the paper when ink covers much of a cell. The spread is comparable to a
/// standard deviation.
fn densest_half(mut values: Vec<f32>) -> (f32, f32) {
    values.sort_unstable_by(f32::total_cmp);
    let half = values.len() / 2;
    let (low, high) = values
        .iter()
        .zip(&values[half..])
        .min_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
        .map_or((0.0, 0.0), |(low, high)| (*low, *high));
    ((low + high) / 2.0, 0.74 * (high - low))
}

fn median(mut values: Vec<f32>) -> f32 {
    let middle = values.len() / 2;
    *values.select_nth_unstable_by(middle, f32::total_cmp).1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixels::GrayImage;

    const SIDE: usize = 120;
    const BOUNDS: Bounds = Bounds {
        left: 10,
        top: 10,
        right: 110,
        bottom: 110,
    };

    fn isolate_drawn(light_on_dark: bool, pixel: impl Fn(usize, usize) -> u8) -> Content {
        let gray = GrayImage {
            width: SIDE,
            height: SIDE,
            data: (0..SIDE * SIDE)
                .map(|at| pixel(at % SIDE, at / SIDE))
                .collect(),
        };
        let image = Flat {
            gray,
            colours: Vec::new(),
        };
        isolate(&image, BOUNDS, light_on_dark)
    }

    fn is_bar(x: usize, y: usize) -> bool {
        (54..66).contains(&x) && (35..85).contains(&y)
    }

    fn is_line(x: usize, y: usize) -> bool {
        [x, y]
            .iter()
            .any(|at| at.abs_diff(10) < 3 || at.abs_diff(110) < 3)
    }

    /// A bar fills the patch from top to bottom and nothing else.
    fn assert_is_bar(content: Content) {
        let Content::Glyph(glyph) = content else {
            panic!("no glyph was found");
        };
        let ink = |x: usize, y: usize| glyph.patch[y * PATCH + x];
        assert!(ink(14, 14) > 0.8 && ink(14, 5) > 0.8 && ink(14, 22) > 0.8);
        assert!(ink(3, 14) < 0.4 && ink(24, 14) < 0.4 && ink(14, 0) < 0.4);
    }

    #[test]
    fn separates_a_digit_from_grid_lines() {
        assert_is_bar(isolate_drawn(false, |x, y| {
            if is_bar(x, y) || is_line(x, y) {
                30
            } else {
                220
            }
        }));
    }

    #[test]
    fn reads_either_polarity_within_one_grid() {
        for light_on_dark in [false, true] {
            assert_is_bar(isolate_drawn(light_on_dark, |x, y| {
                if is_bar(x, y) { 230 } else { 40 }
            }));
        }
    }

    #[test]
    fn a_shadow_edge_across_the_cell_is_not_part_of_the_digit() {
        assert_is_bar(isolate_drawn(false, |x, y| {
            let light = if x + y > 135 { 0.65 } else { 1.0 };
            (light * if is_bar(x, y) { 40.0 } else { 230.0 }) as u8
        }));
    }

    #[test]
    fn a_large_soft_digit_beside_a_thick_line_is_not_mistaken_for_paper() {
        // A blurred ring, as in a 6 or 0, next to one of the grid's thick lines.
        let found = isolate_drawn(false, |x, y| {
            let (across, down) = (x as f32 - 62.0, y as f32 - 58.0);
            let distance = ((across / 0.75).hypot(down) - 26.0).abs();
            let ring = (1.0 - (distance - 4.0) / 12.0).clamp(0.0, 1.0);
            let line = (1.0 - (x as f32 - 14.0) / 16.0).clamp(0.0, 1.0);
            (118.0 + 0.12 * x as f32 - 80.0 * ring.max(line)) as u8
        });
        assert!(matches!(found, Content::Glyph(_)));
    }

    #[test]
    fn lines_and_specks_are_blank() {
        let speck = |x: usize, y: usize| x.abs_diff(60) < 3 && y.abs_diff(60) < 3;
        for ink in [is_line, |_, _| false] {
            let found = isolate_drawn(false, |x, y| {
                if ink(x, y) || speck(x, y) {
                    40
                } else {
                    200 + (x / 8) as u8
                }
            });
            assert!(matches!(found, Content::Blank));
        }
    }
}
