/// The look of one digit, compared across a page to tell print from handwriting.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Style {
    /// Left, top, right and bottom of the digit, as fractions of the cell.
    pub extent: [f32; 4],
    /// Typical width of its strokes, as a fraction of the cell.
    pub stroke: f32,
    pub tint: Option<Tint>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Tint {
    /// How strongly the ink dims red, green and blue light compared with their mean.
    /// Black and gray ink give about zero whatever the colour of the light.
    pub ink: [f32; 3],
    /// Share of red, green and blue in the paper around the digit.
    pub paper: [f32; 3],
}

const OTHER_INK: f32 = 0.11;
/// Ink on a coloured cell cannot be compared with ink on white paper.
const OTHER_PAPER: f32 = 0.04;
const OTHER_PLACE: f32 = 0.09;
const OTHER_STROKE: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Match {
    Print,
    /// Another size, place or stroke width, or a colour that the cell itself may explain.
    Unusual,
    OtherInk,
}

impl Style {
    /// The style after turning the page clockwise by `turn` quarters.
    pub fn turned(mut self, turn: usize) -> Self {
        for _ in 0..turn {
            let [left, top, right, bottom] = self.extent;
            self.extent = [1.0 - bottom, left, 1.0 - top, right];
        }
        self
    }

    fn compare(&self, print: &Self) -> Match {
        let far =
            |a: [f32; 3], b: [f32; 3], limit| a.iter().zip(b).any(|(a, b)| (a - b).abs() > limit);
        if let (Some(tint), Some(print)) = (self.tint, print.tint)
            && far(tint.ink, print.ink, OTHER_INK)
        {
            return if far(tint.paper, print.paper, OTHER_PAPER) {
                Match::Unusual
            } else {
                Match::OtherInk
            };
        }
        let ([_, top, _, bottom], [_, print_top, _, print_bottom]) = (self.extent, print.extent);
        let height = (bottom - top) - (print_bottom - print_top);
        let thicker = self.stroke.max(print.stroke) / self.stroke.min(print.stroke);
        if height.abs() > OTHER_PLACE
            || (bottom - print_bottom).abs() > OTHER_PLACE
            || thicker > OTHER_STROKE
        {
            Match::Unusual
        } else {
            Match::Print
        }
    }
}

/// Compares every upright digit with the page's print. Print repeats itself closely and
/// handwriting does not, so print is the style with the most lookalikes even on a page
/// where most digits are written by hand.
pub(crate) fn compare_with_print(styles: &[Style]) -> Vec<Match> {
    let alike = |a: &Style, b: &Style| {
        let ([_, top, _, bottom], [_, other_top, _, other_bottom]) = (a.extent, b.extent);
        (top - other_top).abs().max((bottom - other_bottom).abs()) < 0.4 * OTHER_PLACE
            && a.stroke.max(b.stroke) < 1.2 * a.stroke.min(b.stroke)
            && a.compare(b) == Match::Print
    };
    let lookalikes = |style: &Style| styles.iter().filter(|other| alike(style, other)).count();
    let Some(print) = styles.iter().max_by_key(|style| lookalikes(style)) else {
        return Vec::new();
    };
    styles.iter().map(|style| style.compare(print)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: [f32; 3] = [0.0; 3];
    const WHITE: [f32; 3] = [1.0 / 3.0; 3];
    const RED: [f32; 3] = [-0.5, 0.25, 0.25];

    fn style(top: f32, bottom: f32, stroke: f32, ink: [f32; 3]) -> Style {
        Style {
            extent: [0.3, top, 0.7, bottom],
            stroke,
            tint: Some(Tint { ink, paper: WHITE }),
        }
    }

    #[test]
    fn print_is_recognised_among_more_handwriting() {
        let mut styles = vec![style(0.2, 0.83, 0.08, BLACK); 20];
        styles.extend((0..40).map(|index| {
            let shift = (index % 8) as f32 * 0.04;
            style(shift, 0.7 + shift, 0.05 + shift / 8.0, RED)
        }));
        let found = compare_with_print(&styles);
        assert!(found[..20].iter().all(|found| *found == Match::Print));
        assert!(found[20..].iter().all(|found| *found == Match::OtherInk));
    }

    #[test]
    fn a_larger_digit_in_the_same_ink_stands_out() {
        let mut styles = vec![style(0.2, 0.83, 0.08, BLACK); 20];
        styles.push(style(0.05, 0.9, 0.08, BLACK));
        assert_eq!(compare_with_print(&styles)[20], Match::Unusual);
    }

    #[test]
    fn a_coloured_cell_does_not_make_a_clue_handwriting() {
        let mut styles = vec![style(0.2, 0.83, 0.08, BLACK); 20];
        styles.push(style(0.2, 0.83, 0.08, RED));
        styles[20].tint.as_mut().unwrap().paper = [0.45, 0.3, 0.25];
        assert_eq!(compare_with_print(&styles)[20], Match::Unusual);
    }

    #[test]
    fn four_quarter_turns_change_nothing() {
        let start = style(0.25, 0.75, 0.08, BLACK);
        assert_eq!(start.turned(4).extent, start.extent);
        assert_eq!(start.turned(1).extent, [0.25, 0.3, 0.75, 0.7]);
    }
}
