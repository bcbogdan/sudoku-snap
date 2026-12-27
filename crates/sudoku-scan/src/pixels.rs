use crate::ScanError;

/// Decoded pixels, already rotated upright according to any EXIF orientation.
#[derive(Clone, Copy, Debug)]
pub enum Pixels<'a> {
    /// One byte per pixel.
    Gray(&'a [u8]),
    /// Four bytes per pixel, not premultiplied.
    Rgba(&'a [u8]),
}

impl Pixels<'_> {
    /// The colour nearest to a position given as fractions of the width and height.
    /// `None` for gray images and positions outside.
    pub(crate) fn colour_at(self, x: f32, y: f32, width: usize, height: usize) -> Option<[u8; 3]> {
        let Self::Rgba(data) = self else { return None };
        if !(0.0..1.0).contains(&x) || !(0.0..1.0).contains(&y) {
            return None;
        }
        let column = (x * width as f32) as usize;
        let row = (y * height as f32) as usize;
        data.get((row * width + column) * 4..)?
            .first_chunk()
            .copied()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct GrayImage {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl GrayImage {
    pub fn new(pixels: Pixels, width: usize, height: usize) -> Result<Self, ScanError> {
        let count = width
            .checked_mul(height)
            .ok_or(ScanError::MismatchedPixels)?;
        let data = match pixels {
            Pixels::Gray(data) if data.len() == count => data.to_vec(),
            Pixels::Rgba(data) if count.checked_mul(4) == Some(data.len()) => {
                data.as_chunks().0.iter().map(luma_on_white).collect()
            }
            _ => return Err(ScanError::MismatchedPixels),
        };
        Ok(Self {
            width,
            height,
            data,
        })
    }

    /// Averages source areas so that thin grid lines survive the reduction.
    pub fn shrink_to(&self, longest: usize) -> Self {
        let current = self.width.max(self.height);
        if current <= longest {
            return self.clone();
        }
        let scaled = |side: usize| (side * longest / current).max(1);
        let (width, height) = (scaled(self.width), scaled(self.height));
        let columns = area_weights(self.width, width);
        let rows = area_weights(self.height, height);
        let mut data = Vec::with_capacity(width * height);
        let mut sums = vec![0f32; width];
        for (first_row, row_weights) in &rows {
            sums.fill(0.0);
            for (offset, row_weight) in row_weights.iter().enumerate() {
                let line = &self.data[(first_row + offset) * self.width..][..self.width];
                for (sum, (first, weights)) in sums.iter_mut().zip(&columns) {
                    let mean: f32 = line[*first..]
                        .iter()
                        .zip(weights)
                        .map(|(value, weight)| f32::from(*value) * weight)
                        .sum();
                    *sum += mean * row_weight;
                }
            }
            data.extend(sums.iter().map(|sum| sum.round() as u8));
        }
        Self {
            width,
            height,
            data,
        }
    }

    pub fn inverted(&self) -> Self {
        Self {
            data: self.data.iter().map(|value| 255 - value).collect(),
            ..*self
        }
    }

    /// Bilinear sample; positions outside the image repeat its edge.
    pub fn sample(&self, x: f32, y: f32) -> f32 {
        let x = x.clamp(0.0, (self.width - 1) as f32);
        let y = y.clamp(0.0, (self.height - 1) as f32);
        let (left, top) = (x as usize, y as usize);
        let right = (left + 1).min(self.width - 1);
        let bottom = (top + 1).min(self.height - 1);
        let (dx, dy) = (x - left as f32, y - top as f32);
        let at = |x: usize, y: usize| f32::from(self.data[y * self.width + x]);
        let upper = at(left, top) + (at(right, top) - at(left, top)) * dx;
        let lower = at(left, bottom) + (at(right, bottom) - at(left, bottom)) * dx;
        upper + (lower - upper) * dy
    }
}

fn luma_on_white(&[red, green, blue, alpha]: &[u8; 4]) -> u8 {
    let luma = (299 * u32::from(red) + 587 * u32::from(green) + 114 * u32::from(blue)) / 1000;
    let alpha = u32::from(alpha);
    ((luma * alpha + 255 * (255 - alpha)) / 255) as u8
}

/// For every target pixel, the first source pixel it covers and normalized weights.
fn area_weights(source: usize, target: usize) -> Vec<(usize, Vec<f32>)> {
    let ratio = source as f32 / target as f32;
    (0..target)
        .map(|index| {
            let start = index as f32 * ratio;
            let end = (start + ratio).min(source as f32);
            let first = start as usize;
            let last = (end.ceil() as usize).clamp(first + 1, source);
            let weights: Vec<f32> = (first..last)
                .map(|pixel| (end.min(pixel as f32 + 1.0) - start.max(pixel as f32)).max(0.0))
                .collect();
            let total: f32 = weights.iter().sum();
            (first, weights.iter().map(|weight| weight / total).collect())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_buffers_of_the_wrong_size() {
        assert_eq!(
            GrayImage::new(Pixels::Gray(&[0; 5]), 2, 3).unwrap_err(),
            ScanError::MismatchedPixels
        );
        assert_eq!(
            GrayImage::new(Pixels::Rgba(&[0; 6]), 2, 3).unwrap_err(),
            ScanError::MismatchedPixels
        );
        assert_eq!(
            GrayImage::new(Pixels::Gray(&[]), usize::MAX, 2).unwrap_err(),
            ScanError::MismatchedPixels
        );
    }

    #[test]
    fn transparent_pixels_read_as_white_paper() {
        let image = GrayImage::new(Pixels::Rgba(&[0, 0, 0, 0, 0, 0, 0, 255]), 2, 1).unwrap();
        assert_eq!(image.data, [255, 0]);
    }

    #[test]
    fn shrinking_averages_whole_areas() {
        let image = GrayImage::new(Pixels::Gray(&[0, 100, 200, 100]), 4, 1).unwrap();
        assert_eq!(image.shrink_to(2).data, [50, 150]);
    }
}
