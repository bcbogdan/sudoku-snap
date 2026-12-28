use crate::geometry::Point;
use crate::pixels::GrayImage;

/// A binary image: which pixels are clearly darker than their surroundings.
#[derive(Clone, Debug)]
pub(crate) struct Ink {
    pub width: usize,
    pub height: usize,
    pub data: Vec<bool>,
}

impl Ink {
    /// Compares each pixel with the mean of a `window`-sized square around it.
    pub fn darker_than_surroundings(image: &GrayImage, window: usize, margin: f32) -> Self {
        let (width, height) = (image.width, image.height);
        let smooth = smooth(image);
        let sums = summed_area(&smooth, width, height);
        let radius = window / 2;
        let mut data = Vec::with_capacity(width * height);
        for y in 0..height {
            let (top, bottom) = (y.saturating_sub(radius), (y + radius + 1).min(height));
            for x in 0..width {
                let (left, right) = (x.saturating_sub(radius), (x + radius + 1).min(width));
                let at = |x: usize, y: usize| sums[y * (width + 1) + x];
                let sum = at(right, bottom) + at(left, top) - at(right, top) - at(left, bottom);
                let mean = sum as f32 / (16 * (right - left) * (bottom - top)) as f32;
                data.push(f32::from(smooth[y * width + x]) / 16.0 < mean - margin);
            }
        }
        Self {
            width,
            height,
            data,
        }
    }
}

impl Ink {
    /// Adds strokes thinner than `width`, however dark their surroundings are. A large
    /// dark box lowers the mean around it, which hides thin lines beside it.
    pub fn with_thin_strokes(mut self, image: &GrayImage, width: usize, margin: f32) -> Self {
        let smooth = smooth(image);
        let lightest = spread(&smooth, image.width, width, u16::max);
        let filled = spread(&lightest, image.width, width, u16::min);
        for ((ink, filled), value) in self.data.iter_mut().zip(filled).zip(smooth) {
            *ink |= f32::from(filled - value) > margin * 16.0;
        }
        self
    }
}

/// The largest or smallest value in a square of about `size` around every pixel.
fn spread(values: &[u16], width: usize, size: usize, best: fn(u16, u16) -> u16) -> Vec<u16> {
    let radius = size / 2;
    let height = values.len() / width;
    let mut across = Vec::with_capacity(values.len());
    for row in values.chunks_exact(width) {
        across.extend((0..width).map(|x| {
            let near = &row[x.saturating_sub(radius)..(x + radius + 1).min(width)];
            near.iter().copied().reduce(best).unwrap_or(row[x])
        }));
    }
    let mut result = across.clone();
    for (y, result) in result.chunks_exact_mut(width).enumerate() {
        for near in y.saturating_sub(radius)..(y + radius + 1).min(height) {
            for (result, value) in result.iter_mut().zip(&across[near * width..]) {
                *result = best(*result, *value);
            }
        }
    }
    result
}

/// A 3x3 binomial blur, scaled by 16 to stay exact.
fn smooth(image: &GrayImage) -> Vec<u16> {
    let (width, height) = (image.width, image.height);
    let mut across = Vec::with_capacity(width * height);
    for line in image.data.chunks_exact(width) {
        for x in 0..width {
            let at = |x: usize| u16::from(line[x]);
            across.push(at(x.saturating_sub(1)) + 2 * at(x) + at((x + 1).min(width - 1)));
        }
    }
    let mut data = Vec::with_capacity(width * height);
    for y in 0..height {
        let line = |y: usize| &across[y * width..][..width];
        let (above, here, below) = (
            line(y.saturating_sub(1)),
            line(y),
            line((y + 1).min(height - 1)),
        );
        data.extend((0..width).map(|x| above[x] + 2 * here[x] + below[x]));
    }
    data
}

fn summed_area(values: &[u16], width: usize, height: usize) -> Vec<u64> {
    let mut sums = vec![0u64; (width + 1) * (height + 1)];
    for y in 0..height {
        let mut line = 0;
        for x in 0..width {
            line += u64::from(values[y * width + x]);
            sums[(y + 1) * (width + 1) + x + 1] = sums[y * (width + 1) + x + 1] + line;
        }
    }
    sums
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Component {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
    pub area: usize,
}

impl Component {
    pub fn width(&self) -> usize {
        self.right - self.left
    }

    pub fn height(&self) -> usize {
        self.bottom - self.top
    }

    pub fn centre(&self) -> Point {
        Point {
            x: (self.left + self.right - 1) as f32 / 2.0,
            y: (self.top + self.bottom - 1) as f32 / 2.0,
        }
    }
}

/// 8-connected regions of ink. Labels start at 1; 0 means no ink.
pub(crate) struct Components {
    pub labels: Vec<u32>,
    pub items: Vec<Component>,
}

impl Components {
    pub fn find(ink: &Ink) -> Self {
        let (width, height) = (ink.width, ink.height);
        let mut labels = vec![0u32; width * height];
        let mut items = Vec::new();
        let mut pending = Vec::new();
        for start in 0..labels.len() {
            if !ink.data[start] || labels[start] != 0 {
                continue;
            }
            let label = items.len() as u32 + 1;
            let mut item = Component {
                left: width,
                top: height,
                right: 0,
                bottom: 0,
                area: 0,
            };
            labels[start] = label;
            pending.push(start);
            while let Some(at) = pending.pop() {
                let (x, y) = (at % width, at / width);
                item.left = item.left.min(x);
                item.right = item.right.max(x + 1);
                item.top = item.top.min(y);
                item.bottom = item.bottom.max(y + 1);
                item.area += 1;
                for near_y in y.saturating_sub(1)..(y + 2).min(height) {
                    for near_x in x.saturating_sub(1)..(x + 2).min(width) {
                        let near = near_y * width + near_x;
                        if ink.data[near] && labels[near] == 0 {
                            labels[near] = label;
                            pending.push(near);
                        }
                    }
                }
            }
            items.push(item);
        }
        Self { labels, items }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shadow_is_not_ink_but_a_line_inside_it_is() {
        let (width, height) = (120, 60);
        let data = (0..width * height)
            .map(|at| match at % width {
                90 => 40,
                x => 230 - x as u8,
            })
            .collect();
        let image = GrayImage {
            width,
            height,
            data,
        };
        let ink = Ink::darker_than_surroundings(&image, 25, 9.0);
        let row = &ink.data[30 * width..][..width];
        assert!(row[90]);
        assert!(row[15..85].iter().all(|ink| !ink));
    }

    #[test]
    fn a_large_dark_box_does_not_hide_a_line_beside_it() {
        let (width, height) = (120, 60);
        let data = (0..width * height)
            .map(|at| match at % width {
                0..60 => 20,
                66 | 67 => 170,
                _ => 230,
            })
            .collect();
        let image = GrayImage {
            width,
            height,
            data,
        };
        let plain = Ink::darker_than_surroundings(&image, 41, 9.0);
        let ink = |ink: &Ink, x: usize| ink.data[30 * width + x];
        assert!(!ink(&plain, 66));
        let both = plain.with_thin_strokes(&image, 13, 9.0);
        assert!(ink(&both, 66) && !ink(&both, 63) && !ink(&both, 75) && !ink(&both, 100));
    }

    #[test]
    fn components_join_diagonally() {
        let ink = Ink {
            width: 4,
            height: 2,
            data: [1, 0, 0, 1, 0, 1, 0, 1].map(|value| value == 1).to_vec(),
        };
        let found = Components::find(&ink);
        assert_eq!(
            found.items.iter().map(|item| item.area).collect::<Vec<_>>(),
            [2, 2]
        );
        assert_eq!(found.labels, [1, 0, 0, 2, 0, 1, 0, 2]);
    }
}
