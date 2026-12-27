use std::error::Error;
use std::fs;
use std::path::Path;

use ab_glyph::{Font, FontVec, PxScale, VariableFont};

/// Letters and signs that cannot be mistaken for a digit, not even when badly blurred.
const OTHER: &str = "ACEFKLMNTUVWXYhknruvwx?!+*";

/// How much ink covers each pixel of a character, cropped to its outline.
pub struct Shape {
    pub width: usize,
    pub height: usize,
    coverage: Vec<f32>,
}

impl Shape {
    fn draw(font: &FontVec, character: char) -> Option<Self> {
        const SCALE: f32 = 170.0;
        let glyph = font.glyph_id(character).with_scale(PxScale::from(SCALE));
        let outline = font.outline_glyph(glyph)?;
        let bounds = outline.px_bounds();
        let (width, height) = (bounds.width() as usize, bounds.height() as usize);
        let mut coverage = vec![0.0; width * height];
        outline.draw(|x, y, value| {
            if let Some(pixel) = coverage.get_mut(y as usize * width + x as usize) {
                *pixel = value.min(1.0);
            }
        });
        Some(Self {
            width,
            height,
            coverage,
        })
    }

    pub fn at(&self, x: f32, y: f32) -> f32 {
        if x < 0.0 || y < 0.0 {
            return 0.0;
        }
        let (x, y) = (x as usize, y as usize);
        if x < self.width && y < self.height {
            self.coverage[y * self.width + x]
        } else {
            0.0
        }
    }
}

/// One font at one weight.
pub struct Face {
    /// 1 to 9.
    pub digits: Vec<Shape>,
    pub others: Vec<Shape>,
}

impl Face {
    fn draw(font: &FontVec) -> Option<Self> {
        Some(Self {
            digits: ('1'..='9')
                .map(|digit| Shape::draw(font, digit))
                .collect::<Option<_>>()?,
            others: OTHER
                .chars()
                .filter_map(|character| Shape::draw(font, character))
                .collect(),
        })
    }

    /// Every weight this trainer uses of a font file.
    pub fn load(path: &Path) -> Result<Vec<Self>, Box<dyn Error>> {
        let missing = || format!("{} lacks some digits", path.display());
        let mut font = FontVec::try_from_vec(fs::read(path)?)?;
        let weights = font
            .variations()
            .into_iter()
            .find(|axis| &axis.tag == b"wght")
            .map(|axis| (axis.min_value.max(300.0), axis.max_value.min(800.0)));
        let Some((light, bold)) = weights else {
            return Ok(vec![Self::draw(&font).ok_or_else(missing)?]);
        };
        [light, (light + bold) / 2.0, bold]
            .into_iter()
            .map(|weight| {
                font.set_variation(b"wght", weight);
                Ok(Self::draw(&font).ok_or_else(missing)?)
            })
            .collect()
    }
}
