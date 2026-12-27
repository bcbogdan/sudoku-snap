use crate::ScanError;
use crate::geometry::{Homography, Point, Quad, convex_hull, enclosing_quad, tilt};
use crate::ink::{Component, Components, Ink};
use crate::pixels::{GrayImage, Pixels};

pub(crate) const CELL: usize = 100;
/// Room around the flattened grid, so its outer lines can be followed too.
const BORDER: usize = 30;
const FLAT: usize = 9 * CELL + 2 * BORDER;
/// How far a line may stray from its ideal position on curved paper.
const REACH: usize = 22;

const DETECTION_SIZE: usize = 1000;
/// Share of the 144 inner cell edges that must be visible. Kept low because faint
/// rules break up; frames, tables and text show almost none.
const MINIMUM_SUPPORT: f32 = 0.4;
/// Share of cells that may have a line right through their middle. A grid with another
/// number of rows has many.
const MAXIMUM_EXTRA_LINES: f32 = 0.1;
const CONVINCING: f32 = 0.9;

/// A photo seen straight from above, with the grid at a fixed place and size.
pub(crate) struct Flat {
    pub gray: GrayImage,
    /// Row by row like `gray`; empty when the photo has no colours.
    pub colours: Vec<[u8; 3]>,
}

/// The part of a flattened image that one cell occupies, between its lines.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bounds {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
}

pub(crate) struct Grid {
    pub flat: Flat,
    pub light_on_dark: bool,
    pub tilt: f32,
    lattice: Lattice,
}

struct Candidate {
    /// From the flattened grid to the photo.
    view: Homography,
    lattice: Lattice,
    score: f32,
    light_on_dark: bool,
    tilt: f32,
}

impl Grid {
    /// `image` may be a reduced copy of `original`, whose size is `width` by `height`.
    pub fn find(
        image: &GrayImage,
        original: Pixels,
        (width, height): (usize, usize),
        mut proceed: impl FnMut() -> Result<(), ScanError>,
    ) -> Result<Self, ScanError> {
        let small = image.shrink_to(DETECTION_SIZE);
        let inverted = small.inverted();
        let window = (small.width.min(small.height) / 24).max(15);
        let mut best: Option<Candidate> = None;
        'search: for margin in [9.0, 4.0] {
            for (source, light_on_dark) in [(&small, false), (&inverted, true)] {
                proceed()?;
                let mut ink = Ink::darker_than_surroundings(source, window, margin);
                for (attempt, views) in [frames, cell_blocks].into_iter().enumerate() {
                    if attempt == 1 {
                        proceed()?;
                        ink = ink.with_thin_strokes(source, window / 3, margin);
                    }
                    for view in views(&ink) {
                        proceed()?;
                        let Some(found) = Candidate::examine(&ink, view, light_on_dark) else {
                            continue;
                        };
                        if best.as_ref().is_none_or(|best| found.score > best.score) {
                            best = Some(found);
                        }
                    }
                    if best.as_ref().is_some_and(|best| best.score >= CONVINCING) {
                        break 'search;
                    }
                }
            }
        }
        let best = best.ok_or(ScanError::NoGrid)?;
        // Fractions of the size line up between all copies of the photo.
        let place = |point| {
            let Point { x, y } = best.view.apply(point);
            let (across, down) = (small.width as f32, small.height as f32);
            ((x + 0.5) / across, (y + 0.5) / down)
        };
        let gray = flatten(|point| {
            let (x, y) = place(point);
            let (across, down) = (image.width as f32, image.height as f32);
            image.sample(x * across - 0.5, y * down - 0.5) as u8
        });
        let colours = match original {
            Pixels::Gray(_) => Vec::new(),
            Pixels::Rgba(_) => flatten(|point| {
                let (x, y) = place(point);
                original.colour_at(x, y, width, height).unwrap_or_default()
            }),
        };
        Ok(Self {
            flat: Flat {
                gray: GrayImage {
                    width: FLAT,
                    height: FLAT,
                    data: gray,
                },
                colours,
            },
            light_on_dark: best.light_on_dark,
            tilt: best.tilt,
            lattice: best.lattice,
        })
    }

    pub fn cell(&self, row: usize, column: usize) -> Bounds {
        Bounds {
            left: self.lattice.vertical.position(column, row),
            top: self.lattice.horizontal.position(row, column),
            right: self.lattice.vertical.position(column + 1, row),
            bottom: self.lattice.horizontal.position(row + 1, column),
        }
    }
}

/// Four-sided shapes large enough to be the grid, largest first. Includes shapes inside
/// others: a photographed page encloses the grid printed on it.
fn frames(ink: &Ink) -> Vec<Homography> {
    let found = Components::find(ink);
    let smallest = ink.width * ink.height / 12;
    let mut large: Vec<_> = (1u32..)
        .zip(&found.items)
        .filter(|(_, item)| item.width() * item.height() >= smallest)
        .collect();
    large.sort_by_key(|(_, item)| std::cmp::Reverse(item.width() * item.height()));
    large.truncate(12);
    large
        .into_iter()
        .filter_map(|(label, item)| {
            // The outermost pixels of every row contain the hull of the whole shape.
            let ends = (item.top..item.bottom).flat_map(|y| {
                let row = &found.labels[y * ink.width..][item.left..item.right];
                let first = row.iter().position(|&at| at == label);
                let last = row.iter().rposition(|&at| at == label);
                [first, last].into_iter().flatten().map(move |x| Point {
                    x: (item.left + x) as f32,
                    y: y as f32,
                })
            });
            let quad = enclosing_quad(&convex_hull(ends.collect()))?;
            Homography::fit(&ideal_corners().into_iter().zip(quad).collect::<Vec<_>>())
        })
        .collect()
}

fn ideal_corners() -> Quad {
    let (near, far) = (BORDER as f32, (BORDER + 9 * CELL) as f32);
    [(near, near), (far, near), (far, far), (near, far)].map(|(x, y)| Point { x, y })
}

/// Blocks of similar cells, for grids whose frame is joined to other boxes.
fn cell_blocks(ink: &Ink) -> Vec<Homography> {
    let paper = Ink {
        data: ink.data.iter().map(|ink| !ink).collect(),
        ..*ink
    };
    let largest = ink.width.max(ink.height) / 8;
    let mut cells: Vec<Component> = Components::find(&paper)
        .items
        .into_iter()
        .filter(|item| {
            let (width, height) = (item.width(), item.height());
            width.min(height) >= 8
                && width.max(height) <= largest
                && width.max(height) <= 2 * width.min(height)
                && 2 * item.area >= width * height
        })
        .collect();
    let mut views = Vec::new();
    while let Some(first) = cells.pop() {
        let mut block = vec![(first, 0, 0)];
        let mut at = 0;
        while at < block.len() {
            let (cell, column, row) = block[at];
            block.extend(
                cells
                    .extract_if(.., |other| steps_between(&cell, other).is_some())
                    .filter_map(|other| {
                        let (across, down) = steps_between(&cell, &other)?;
                        Some((other, column + across, row + down))
                    }),
            );
            at += 1;
        }
        views.extend(fit_block(&block));
    }
    views
}

/// How many columns and rows apart two adjacent, similar cells are.
fn steps_between(from: &Component, to: &Component) -> Option<(i32, i32)> {
    let similar = |a: usize, b: usize| 3 * a.max(b) <= 4 * a.min(b);
    (similar(from.width(), to.width()) && similar(from.height(), to.height())).then_some(())?;
    let (start, end) = (from.centre(), to.centre());
    let across = (end.x - start.x) / from.width() as f32;
    let down = (end.y - start.y) / from.height() as f32;
    (across.abs() < 1.4 && down.abs() < 1.4).then(|| (across.round() as i32, down.round() as i32))
}

/// Every way a block can lie within a grid. Rows and columns at its edge may be missing,
/// because cells next to a dark box or outside the light are easily lost.
fn fit_block(block: &[(Component, i32, i32)]) -> Vec<Homography> {
    if !(30..=81).contains(&block.len()) {
        return Vec::new();
    }
    let offsets = |part: fn(&(Component, i32, i32)) -> i32| {
        let first = block.iter().map(part).min().unwrap_or(0);
        let last = block.iter().map(part).max().unwrap_or(0);
        let count = last - first + 1;
        let missing = if count < 7 { -1 } else { 9 - count };
        (0..=missing).map(move |before| before - first)
    };
    let ideal = |step: i32| BORDER as f32 + (step as f32 + 0.5) * CELL as f32;
    offsets(|cell| cell.1)
        .flat_map(|across| offsets(|cell| cell.2).map(move |down| (across, down)))
        .filter_map(|(across, down)| {
            let pairs: Vec<_> = block
                .iter()
                .map(|(cell, column, row)| {
                    let middle = Point {
                        x: ideal(column + across),
                        y: ideal(row + down),
                    };
                    (middle, cell.centre())
                })
                .collect();
            Homography::fit(&pairs)
        })
        .collect()
}

fn flatten<T>(mut sample: impl FnMut(Point) -> T) -> Vec<T> {
    let mut flat = Vec::with_capacity(FLAT * FLAT);
    for y in 0..FLAT {
        flat.extend((0..FLAT).map(|x| {
            sample(Point {
                x: x as f32,
                y: y as f32,
            })
        }));
    }
    flat
}

fn flatten_ink(ink: &Ink, view: &Homography) -> Vec<bool> {
    flatten(|point| {
        let Point { x, y } = view.apply(point);
        let (x, y) = (x.round(), y.round());
        x >= 0.0
            && y >= 0.0
            && x < ink.width as f32
            && y < ink.height as f32
            && ink.data[y as usize * ink.width + x as usize]
    })
}

impl Candidate {
    fn examine(ink: &Ink, mut view: Homography, light_on_dark: bool) -> Option<Self> {
        let mut lattice = Lattice::measure(&flatten_ink(ink, &view));
        // The outline only gives a first guess; the lines inside it are better evidence.
        for _ in 0..2 {
            if lattice.score() < MINIMUM_SUPPORT / 2.0 {
                return None;
            }
            let Some(better) = lattice.refit(&view) else {
                break;
            };
            let measured = Lattice::measure(&flatten_ink(ink, &better));
            if measured.score() < lattice.score() {
                break;
            }
            (view, lattice) = (better, measured);
        }
        let accepted = lattice.support >= MINIMUM_SUPPORT
            && lattice.extra_lines <= MAXIMUM_EXTRA_LINES
            && lattice.enclosed;
        accepted.then(|| Self {
            score: lattice.score(),
            view,
            lattice,
            light_on_dark,
            tilt: tilt(&ideal_corners().map(|corner| view.apply(corner))),
        })
    }
}

/// Where the ten lines of one direction run, separately along each of the nine cells.
#[derive(Debug)]
struct Lines([[Option<usize>; 9]; 10]);

impl Lines {
    fn position(&self, line: usize, cell: usize) -> usize {
        if let Some(position) = self.0[line][cell] {
            return position;
        }
        let ideal = |line: usize| BORDER + line * CELL;
        let known = |line: usize| Some((ideal(line), self.0[line][cell]?));
        let before = (0..line).rev().find_map(known);
        let after = (line + 1..10).find_map(known);
        match (before, after) {
            (Some((from, start)), Some((to, end))) => {
                start + (end - start) * (ideal(line) - from) / (to - from)
            }
            _ => ideal(line),
        }
    }

    fn mean(&self, line: usize, node: usize) -> Option<f32> {
        let beside = [node.checked_sub(1), (node < 9).then_some(node)];
        let found: Vec<_> = beside
            .into_iter()
            .flatten()
            .filter_map(|cell| self.0[line][cell])
            .collect();
        (!found.is_empty()).then(|| found.iter().sum::<usize>() as f32 / found.len() as f32)
    }
}

#[derive(Debug)]
struct Lattice {
    horizontal: Lines,
    vertical: Lines,
    support: f32,
    extra_lines: f32,
    /// Whether all four outer lines are there. Without them it may be part of a larger
    /// table, or a smaller board with something beside it.
    enclosed: bool,
}

impl Lattice {
    fn measure(ink: &[bool]) -> Self {
        let lines = |horizontal: bool| {
            Lines(std::array::from_fn(|line| {
                std::array::from_fn(|cell| {
                    find_line(ink, horizontal, BORDER + line * CELL, cell, REACH, &EDGE)
                })
            }))
        };
        let (horizontal, vertical) = (lines(true), lines(false));
        let supported = [&horizontal, &vertical]
            .iter()
            .flat_map(|lines| lines.0[1..9].as_flattened())
            .flatten()
            .count();
        let extra = [true, false]
            .into_iter()
            .flat_map(|horizontal| (0..81).map(move |index| (horizontal, index / 9, index % 9)))
            .filter(|&(horizontal, line, cell)| {
                let middle = BORDER + line * CELL + CELL / 2;
                find_line(
                    ink,
                    horizontal,
                    middle,
                    cell,
                    CELL / 2 - REACH - 5,
                    &CROSSING,
                )
                .is_some()
            })
            .count();
        let enclosed = [(true, 0), (true, 9), (false, 0), (false, 9)]
            .into_iter()
            .all(|(horizontal, line)| {
                let nominal = BORDER + line * CELL;
                let found = |&cell: &usize| {
                    find_line(ink, horizontal, nominal, cell, REACH, &FRAME).is_some()
                };
                (0..9).filter(found).count() >= 5
            });
        Self {
            horizontal,
            vertical,
            support: supported as f32 / 144.0,
            extra_lines: extra as f32 / 162.0,
            enclosed,
        }
    }

    fn score(&self) -> f32 {
        self.support - self.extra_lines
    }

    /// A view that puts the observed line crossings where they belong.
    fn refit(&self, view: &Homography) -> Option<Homography> {
        let mut pairs = Vec::with_capacity(100);
        for row in 0..10 {
            for column in 0..10 {
                let x = self.vertical.mean(column, row);
                let y = self.horizontal.mean(row, column);
                if let (Some(x), Some(y)) = (x, y) {
                    let ideal = Point {
                        x: (BORDER + column * CELL) as f32,
                        y: (BORDER + row * CELL) as f32,
                    };
                    pairs.push((ideal, view.apply(Point { x, y })));
                }
            }
        }
        (pairs.len() >= 30)
            .then(|| Homography::fit(&pairs))
            .flatten()
    }
}

/// How much of a cell's side is searched for a line, and how much must have ink.
struct Extent {
    length: usize,
    needed: usize,
    /// Ignores wide ink, which is a shaded area or, with inverted colours, a bright cell.
    thin: bool,
}

/// Skips the corners, where other lines meet, and tolerates breaks.
const EDGE: Extent = Extent {
    length: 70,
    needed: 47,
    thin: true,
};
/// The outer frame may be joined to a dark box or crowded by text.
const FRAME: Extent = Extent {
    thin: false,
    ..EDGE
};
/// Longer than any digit, which could otherwise pass for a line.
const CROSSING: Extent = Extent {
    length: 92,
    needed: 82,
    thin: true,
};

/// Looks for a line within `reach` of `nominal` along the middle of one cell's edge.
fn find_line(
    ink: &[bool],
    horizontal: bool,
    nominal: usize,
    cell: usize,
    reach: usize,
    extent: &Extent,
) -> Option<usize> {
    // Following a slope of a few pixels keeps tilted and curved lines in one piece.
    const THICKNESS: usize = 2;
    let start = BORDER + cell * CELL + (CELL - extent.length) / 2;
    let first = nominal - reach;
    let mut support = [0usize; 2 * REACH + 1 + CELL];
    let support = &mut support[..=2 * reach];
    let window = first.saturating_sub(THICKNESS)..(nominal + reach + THICKNESS + 1).min(FLAT);
    for along in start..start + extent.length {
        let is_ink = |across: usize| {
            ink[if horizontal {
                across * FLAT + along
            } else {
                along * FLAT + across
            }]
        };
        if extent.thin
            && window.clone().filter(|&across| is_ink(across)).count() * 5 > window.len() * 3
        {
            continue;
        }
        let mut last_ink = None;
        for across in window.clone() {
            if is_ink(across) {
                last_ink = Some(across);
            }
            // The candidate trails behind by the thickness it may use.
            if across >= first + THICKNESS
                && last_ink.is_some_and(|last| last + 2 * THICKNESS >= across)
            {
                support[across - THICKNESS - first] += 1;
            }
        }
    }
    let most = *support.iter().max()?;
    if most < extent.needed {
        return None;
    }
    let peak = (0..support.len())
        .filter(|&at| support[at] == most)
        .min_by_key(|&at| at.abs_diff(reach))?;
    let from = (0..peak).rev().find(|&at| support[at] < most);
    let to = (peak..support.len()).find(|&at| support[at] < most);
    let from = from.map_or(0, |at| at + 1);
    let to = to.map_or(support.len() - 1, |at| at - 1);
    Some(first + (from + to) / 2)
}
