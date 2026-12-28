#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Point {
    pub x: f32,
    pub y: f32,
}

/// Corners in clockwise order as seen on screen, starting nearest the top left.
pub(crate) type Quad = [Point; 4];

fn cross(origin: Point, a: Point, b: Point) -> f32 {
    (a.x - origin.x) * (b.y - origin.y) - (a.y - origin.y) * (b.x - origin.x)
}

pub(crate) fn area(polygon: &[Point]) -> f32 {
    let next = polygon.iter().cycle().skip(1);
    polygon
        .iter()
        .zip(next)
        .map(|(a, b)| a.x * b.y - a.y * b.x)
        .sum::<f32>()
        / 2.0
}

/// Clockwise on screen, where y grows downwards.
pub(crate) fn convex_hull(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let half = |points: &mut dyn Iterator<Item = &Point>| {
        let mut chain: Vec<Point> = Vec::new();
        for &point in points {
            while chain.len() > 1
                && cross(chain[chain.len() - 2], chain[chain.len() - 1], point) <= 0.0
            {
                chain.pop();
            }
            chain.push(point);
        }
        chain.pop();
        chain
    };
    let mut hull = half(&mut points.iter());
    hull.extend(half(&mut points.iter().rev()));
    hull
}

/// The tight quadrilateral around a convex outline, or `None` if the outline is not
/// close to four-sided. Extending sides, rather than picking four outline points,
/// recovers the corners of worn or rounded frames.
pub(crate) fn enclosing_quad(hull: &[Point]) -> Option<Quad> {
    let outline = area(hull);
    let mut sides = hull.to_vec();
    while sides.len() > 4 {
        let count = sides.len();
        let (removed, corner, _) = (0..count)
            .filter_map(|side| {
                let (before, start) = (sides[(side + count - 1) % count], sides[side]);
                let (end, after) = (sides[(side + 1) % count], sides[(side + 2) % count]);
                let corner = extend_to_meet(before, start, after, end)?;
                Some((side, corner, area(&[start, corner, end]).abs()))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))?;
        sides[removed] = corner;
        sides.remove((removed + 1) % count);
    }
    let quad: [Point; 4] = sides.try_into().ok()?;
    (outline > 0.8 * area(&quad)).then(|| starting_top_left(quad))
}

/// Where the ray from `a` through `b` crosses the ray from `c` through `d`, beyond both.
fn extend_to_meet(a: Point, b: Point, c: Point, d: Point) -> Option<Point> {
    let (ux, uy, vx, vy) = (b.x - a.x, b.y - a.y, d.x - c.x, d.y - c.y);
    let determinant = ux * vy - uy * vx;
    if determinant.abs() < 1e-6 {
        return None;
    }
    let along = ((c.x - a.x) * vy - (c.y - a.y) * vx) / determinant;
    let other = ((c.x - a.x) * uy - (c.y - a.y) * ux) / determinant;
    (along >= 1.0 && other >= 1.0).then_some(Point {
        x: a.x + ux * along,
        y: a.y + uy * along,
    })
}

fn starting_top_left(mut quad: Quad) -> Quad {
    let first = (0..4)
        .min_by(|&a, &b| (quad[a].x + quad[a].y).total_cmp(&(quad[b].x + quad[b].y)))
        .unwrap_or(0);
    quad.rotate_left(first);
    quad
}

/// Degrees between the top edge and horizontal, from 0 to 90.
pub(crate) fn tilt(quad: &Quad) -> f32 {
    let (dx, dy) = (quad[1].x - quad[0].x, quad[1].y - quad[0].y);
    dy.abs().atan2(dx).to_degrees().clamp(0.0, 90.0)
}

/// A perspective transform between planes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Homography([f64; 8]);

impl Homography {
    /// The least-squares transform taking each first point to its second.
    /// Needs four pairs in general position.
    pub fn fit(pairs: &[(Point, Point)]) -> Option<Self> {
        let mut system = [[0f64; 9]; 8];
        for (from, to) in pairs {
            let (x, y) = (f64::from(from.x), f64::from(from.y));
            let (u, v) = (f64::from(to.x), f64::from(to.y));
            for row in [
                [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u],
                [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v],
            ] {
                for (equation, factor) in system.iter_mut().zip(row) {
                    for (cell, value) in equation.iter_mut().zip(row) {
                        *cell += factor * value;
                    }
                }
            }
        }
        solve(system).map(Self)
    }

    pub fn apply(&self, point: Point) -> Point {
        let m = &self.0;
        let (x, y) = (f64::from(point.x), f64::from(point.y));
        let scale = m[6] * x + m[7] * y + 1.0;
        Point {
            x: ((m[0] * x + m[1] * y + m[2]) / scale) as f32,
            y: ((m[3] * x + m[4] * y + m[5]) / scale) as f32,
        }
    }
}

fn solve(mut system: [[f64; 9]; 8]) -> Option<[f64; 8]> {
    for column in 0..8 {
        let pivot = (column..8)
            .max_by(|&a, &b| system[a][column].abs().total_cmp(&system[b][column].abs()))?;
        if system[pivot][column].abs() < 1e-9 {
            return None;
        }
        system.swap(column, pivot);
        let pivot_row = system[column];
        for (index, row) in system.iter_mut().enumerate() {
            if index == column {
                continue;
            }
            let factor = row[column] / pivot_row[column];
            for (cell, value) in row.iter_mut().zip(pivot_row) {
                *cell -= factor * value;
            }
        }
    }
    Some(std::array::from_fn(|index| {
        system[index][8] / system[index][index]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points<const N: usize>(values: [(f32, f32); N]) -> [Point; N] {
        values.map(|(x, y)| Point { x, y })
    }

    #[test]
    fn recovers_corners_that_are_cut_off() {
        let outline = points([
            (10.0, 0.0),
            (90.0, 0.0),
            (100.0, 10.0),
            (100.0, 90.0),
            (90.0, 100.0),
            (10.0, 100.0),
            (0.0, 90.0),
            (0.0, 10.0),
        ]);
        let quad = enclosing_quad(&convex_hull(outline.to_vec())).unwrap();
        let expected = points([(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)]);
        for (found, expected) in quad.iter().zip(expected) {
            assert!((found.x - expected.x).abs() < 0.01 && (found.y - expected.y).abs() < 0.01);
        }
    }

    #[test]
    fn rejects_outlines_that_are_not_four_sided() {
        let triangle = points([(0.0, 0.0), (100.0, 0.0), (50.0, 90.0)]);
        assert_eq!(enclosing_quad(&triangle), None);
        assert_eq!(enclosing_quad(&[]), None);
    }

    #[test]
    fn measures_tilt() {
        let upright = points([(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)]);
        assert_eq!(tilt(&upright), 0.0);
        let diamond = points([(50.0, 0.0), (100.0, 50.0), (50.0, 100.0), (0.0, 50.0)]);
        assert_eq!(tilt(&diamond), 45.0);
    }

    #[test]
    fn fits_a_perspective_view_exactly() {
        let square = points([(0.0, 0.0), (900.0, 0.0), (900.0, 900.0), (0.0, 900.0)]);
        let view = points([(50.0, 40.0), (400.0, 60.0), (440.0, 380.0), (20.0, 420.0)]);
        let pairs: Vec<_> = square.into_iter().zip(view).collect();
        let transform = Homography::fit(&pairs).unwrap();
        for (from, to) in pairs {
            let mapped = transform.apply(from);
            assert!((mapped.x - to.x).abs() < 0.01 && (mapped.y - to.y).abs() < 0.01);
        }
    }

    #[test]
    fn refuses_collinear_corners() {
        let square = points([(0.0, 0.0), (900.0, 0.0), (900.0, 900.0), (0.0, 900.0)]);
        let line = points([(0.0, 0.0), (1.0, 1.0), (2.0, 2.0), (3.0, 3.0)]);
        let pairs: Vec<_> = line.into_iter().zip(square).collect();
        assert!(Homography::fit(&pairs).is_none());
    }
}
