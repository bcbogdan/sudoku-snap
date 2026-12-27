use sudoku_scan::training::{CellEdges, Patch, prepare};

use crate::random::Random;
use crate::shapes::{Face, Shape};

/// The scanner's cell size, with enough around it to draw the neighbouring lines.
const CELL: usize = 100;
const BORDER: usize = 20;
const SIDE: usize = CELL + 2 * BORDER;

pub struct Sample {
    pub patch: Patch,
    /// 0 for anything that is not an upright digit.
    pub class: usize,
}

/// Draws one cell as a camera would see it and prepares it like the scanner does.
/// `None` when the scanner itself would find no digit there.
pub fn draw(faces: &[Face], random: &mut Random) -> Option<Sample> {
    let face = random.pick(faces);
    let mut page = Page {
        ink: vec![0.0; SIDE * SIDE],
    };
    let class = if random.chance(0.25) {
        page.draw_clutter(face, random);
        0
    } else {
        let digit = random.index(9);
        let placement = Placement::digit(random);
        page.stamp(&face.digits[digit], &placement, 1.0);
        if random.chance(0.05) {
            page.draw_specks(random);
        }
        digit + 1
    };
    if random.chance(0.15) {
        // Print showing through from the other side of thin paper.
        let mut placement = Placement::digit(random);
        placement.x += random.between(-40.0, 40.0);
        placement.y += random.between(-40.0, 40.0);
        placement.mirrored = true;
        let strength = random.between(0.05, 0.2);
        page.stamp(random.pick(&face.others), &placement, strength);
    }
    let edges = page.draw_lines(random);
    let light_on_dark = random.chance(0.2);
    let gray = page.photograph(light_on_dark, random);
    prepare(gray, SIDE, edges, light_on_dark).map(|patch| Sample { patch, class })
}

struct Placement {
    x: f32,
    y: f32,
    height: f32,
    stretch: f32,
    slant: f32,
    /// Radians, clockwise.
    turn: f32,
    mirrored: bool,
}

impl Placement {
    fn digit(random: &mut Random) -> Self {
        let height = random.between(28.0, 82.0);
        let slack = ((92.0 - height) / 2.0).min(13.0);
        let middle = SIDE as f32 / 2.0;
        Self {
            x: middle + random.between(-13.0, 13.0),
            y: middle + random.between(-slack, slack),
            height,
            stretch: random.between(0.8, 1.2),
            slant: if random.chance(0.25) {
                random.between(0.1, 0.3)
            } else {
                random.between(-0.08, 0.08)
            },
            turn: 0.05 * random.normal(),
            mirrored: false,
        }
    }
}

struct Page {
    ink: Vec<f32>,
}

impl Page {
    fn stamp(&mut self, shape: &Shape, placement: &Placement, strength: f32) {
        let scale = shape.height as f32 / placement.height;
        let (sin, cos) = placement.turn.sin_cos();
        let reach = placement.height * (0.6 + shape.width as f32 / shape.height as f32);
        let near = |at: usize, middle: f32| (at as f32 - middle).abs() < reach;
        for (at, ink) in self.ink.iter_mut().enumerate() {
            if !near(at % SIDE, placement.x) || !near(at / SIDE, placement.y) {
                continue;
            }
            let mut covered = 0.0;
            for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let x = (at % SIDE) as f32 + dx - placement.x;
                let y = (at / SIDE) as f32 + dy - placement.y;
                let (x, y) = (cos * x + sin * y, cos * y - sin * x);
                let across = (x + placement.slant * y) / placement.stretch * scale;
                let across = if placement.mirrored { -across } else { across };
                covered += shape.at(
                    across + shape.width as f32 / 2.0,
                    y * scale + shape.height as f32 / 2.0,
                );
            }
            *ink = ink.max(covered / 4.0 * strength);
        }
    }

    fn stroke(&mut self, from: (f32, f32), to: (f32, f32), thickness: f32) {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let length = (dx * dx + dy * dy).max(1e-3);
        for (at, ink) in self.ink.iter_mut().enumerate() {
            let x = (at % SIDE) as f32 + 0.5 - from.0;
            let y = (at / SIDE) as f32 + 0.5 - from.1;
            let along = ((x * dx + y * dy) / length).clamp(0.0, 1.0);
            let (x, y) = (x - along * dx, y - along * dy);
            let distance = (x * x + y * y).sqrt();
            *ink = ink.max((thickness / 2.0 - distance + 0.5).clamp(0.0, 1.0));
        }
    }

    fn draw_specks(&mut self, random: &mut Random) {
        for _ in 0..1 + random.index(5) {
            let (x, y) = (random.between(25.0, 115.0), random.between(25.0, 115.0));
            let end = (x + random.between(-4.0, 4.0), y + random.between(-4.0, 4.0));
            self.stroke((x, y), end, random.between(1.0, 6.0));
        }
    }

    fn draw_clutter(&mut self, face: &Face, random: &mut Random) {
        let middle = SIDE as f32 / 2.0;
        match random.index(7) {
            0 => self.draw_specks(random),
            1 => {
                for _ in 0..1 + random.index(4) {
                    let x = middle + random.between(-20.0, 20.0);
                    let y = middle + random.between(-20.0, 20.0);
                    // Upright bars are left out: some fonts draw 1 that way.
                    let turn = random.between(0.35, std::f32::consts::PI - 0.35);
                    let reach = random.between(10.0, 45.0);
                    let (dx, dy) = (turn.sin() * reach, turn.cos() * reach);
                    self.stroke(
                        (x - dx, y - dy),
                        (x + dx, y + dy),
                        random.between(1.5, 14.0),
                    );
                }
            }
            2 | 3 => self.stamp(random.pick(&face.others), &Placement::digit(random), 1.0),
            4 => {
                // Digits of a page lying on its side, or upside down where that matters.
                let quarter = std::f32::consts::FRAC_PI_2;
                let mut placement = Placement::digit(random);
                let digit = if random.chance(0.75) {
                    placement.turn += if random.chance(0.5) {
                        quarter
                    } else {
                        -quarter
                    };
                    random.index(9)
                } else {
                    placement.turn += 2.0 * quarter;
                    *random.pick(&[2, 3, 6])
                };
                self.stamp(&face.digits[digit], &placement, 1.0);
            }
            5 => {
                // Pencil marks or a two-digit number.
                let height = random.between(18.0, 45.0);
                let gap = height * random.between(0.5, 0.65);
                for side in [-0.5, 0.5] {
                    let mut placement = Placement::digit(random);
                    placement.x = middle + side * gap;
                    placement.y = middle;
                    placement.height = height;
                    self.stamp(random.pick(&face.digits), &placement, 1.0);
                }
            }
            _ => {
                let mut placement = Placement::digit(random);
                self.stamp(random.pick(&face.digits), &placement, 1.0);
                // Hide more than half of the digit.
                let kept = placement.height * random.between(0.1, 0.4);
                placement.y -= placement.height / 2.0;
                for (at, ink) in self.ink.iter_mut().enumerate() {
                    if (at / SIDE) as f32 > placement.y + kept {
                        *ink = 0.0;
                    }
                }
            }
        }
    }

    /// Draws the cell's four lines and returns where the scanner would believe they are.
    fn draw_lines(&mut self, random: &mut Random) -> CellEdges {
        let mut edges = [0; 4];
        let slope = 0.02 * random.normal();
        for (index, edge) in edges.iter_mut().enumerate() {
            let ideal = if index < 2 { BORDER } else { BORDER + CELL };
            let position = ideal as f32 + 2.0 * random.normal();
            *edge = (position + random.normal()).round() as usize;
            if random.chance(0.08) {
                continue;
            }
            let thickness = if random.chance(0.3) {
                random.between(4.0, 13.0)
            } else {
                random.between(1.0, 4.0)
            };
            let end = SIDE as f32;
            let bend = slope * end / 2.0;
            if index % 2 == 0 {
                self.stroke((position - bend, 0.0), (position + bend, end), thickness);
            } else {
                self.stroke((0.0, position + bend), (end, position - bend), thickness);
            }
        }
        CellEdges {
            left: edges[0],
            top: edges[1],
            right: edges[2],
            bottom: edges[3],
        }
    }

    fn photograph(self, light_on_dark: bool, random: &mut Random) -> Vec<u8> {
        // Photos range from about 18 pixels per cell to more than the scanner uses.
        let ratio = (random.between(18f32.ln(), 130f32.ln()).exp() / CELL as f32).min(1.0);
        let side = (SIDE as f32 * ratio).round() as usize;
        let focus = if random.chance(0.7) {
            random.between(0.0, 0.9)
        } else {
            random.between(0.9, 2.0)
        };
        let spread = (0.5 / ratio * (1.0 - ratio)).hypot(focus / ratio.max(0.4));
        let blurred = blur(&self.ink, SIDE, spread);

        let paper = random.between(110.0, 250.0);
        let contrast = random.between(0.25, 0.97) * paper;
        let (across, down) = (random.between(-0.15, 0.15), random.between(-0.15, 0.15));
        let shadow = random.chance(0.12).then(|| {
            let turn = random.between(0.0, std::f32::consts::TAU);
            (
                turn.sin_cos(),
                random.between(-40.0, 40.0),
                random.between(0.5, 0.9),
            )
        });
        let grain = if random.chance(0.7) {
            random.between(0.0, 5.0)
        } else {
            random.between(5.0, 14.0)
        };
        let step = SIDE as f32 / side as f32;
        let mut photo: Vec<f32> = (0..side * side)
            .map(|at| {
                let x = ((at % side) as f32 + 0.5) * step - 0.5;
                let y = ((at / side) as f32 + 0.5) * step - 0.5;
                let mut light = paper - contrast * bilinear(&blurred, SIDE, x, y);
                let (x, y) = (x - SIDE as f32 / 2.0, y - SIDE as f32 / 2.0);
                light *= 1.0 + (across * x + down * y) / SIDE as f32;
                if let Some(((sin, cos), offset, strength)) = shadow {
                    let depth = ((sin * x + cos * y - offset) / 12.0 + 0.5).clamp(0.0, 1.0);
                    light *= 1.0 - (1.0 - strength) * depth;
                }
                light + grain * random.normal()
            })
            .collect();
        if random.chance(0.3) {
            // Phones sharpen, which leaves halos around strokes.
            let soft = blur(&photo, side, 1.0);
            let amount = random.between(0.3, 1.2);
            for (value, soft) in photo.iter_mut().zip(soft) {
                *value += amount * (*value - soft);
            }
        }
        (0..SIDE * SIDE)
            .map(|at| {
                let x = ((at % SIDE) as f32 + 0.5) / step - 0.5;
                let y = ((at / SIDE) as f32 + 0.5) / step - 0.5;
                let value = bilinear(&photo, side, x, y);
                let value = if light_on_dark { 255.0 - value } else { value };
                value.round().clamp(0.0, 255.0) as u8
            })
            .collect()
    }
}

fn bilinear(values: &[f32], side: usize, x: f32, y: f32) -> f32 {
    let last = (side - 1) as f32;
    let (x, y) = (x.clamp(0.0, last), y.clamp(0.0, last));
    let (left, top) = (x as usize, y as usize);
    let (right, bottom) = ((left + 1).min(side - 1), (top + 1).min(side - 1));
    let (dx, dy) = (x - left as f32, y - top as f32);
    let mix = |row: usize| {
        let (a, b) = (values[row * side + left], values[row * side + right]);
        a + (b - a) * dx
    };
    let (upper, lower) = (mix(top), mix(bottom));
    upper + (lower - upper) * dy
}

fn blur(values: &[f32], side: usize, sigma: f32) -> Vec<f32> {
    if sigma < 0.2 {
        return values.to_vec();
    }
    let radius = (2.5 * sigma).ceil() as usize;
    let mut kernel: Vec<f32> = (0..=2 * radius)
        .map(|at| (-0.5 * ((at as f32 - radius as f32) / sigma).powi(2)).exp())
        .collect();
    let total: f32 = kernel.iter().sum();
    kernel.iter_mut().for_each(|weight| *weight /= total);
    // Each pass blurs along rows and transposes, so two passes restore the layout.
    let pass = |values: &[f32]| {
        let mut output = vec![0.0; side * side];
        let mut padded = vec![0.0; side + 2 * radius];
        let mut blurred = vec![0.0; side];
        for (y, row) in values.chunks_exact(side).enumerate() {
            padded[..radius].fill(row[0]);
            padded[radius..radius + side].copy_from_slice(row);
            padded[radius + side..].fill(row[side - 1]);
            blurred.fill(0.0);
            for (offset, weight) in kernel.iter().enumerate() {
                for (sum, value) in blurred.iter_mut().zip(&padded[offset..]) {
                    *sum += weight * value;
                }
            }
            for (x, value) in blurred.iter().enumerate() {
                output[x * side + y] = *value;
            }
        }
        output
    };
    pass(&pass(values))
}
