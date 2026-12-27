//! A small convolutional classifier: three rounds of 3x3 convolution and halving, then
//! two dense layers. Class 0 is "not a digit"; classes 1 to 9 are the digits.

use crate::glyph::{PATCH, Patch};

pub const CLASSES: usize = 10;
pub const CHANNELS: [usize; 4] = [1, 16, 32, 48];
pub const HIDDEN: usize = 64;
/// Width of the planes entering each convolution, and of those leaving the last one.
pub const SIDES: [usize; 4] = [PATCH, PATCH / 2, PATCH / 4, PATCH / 8];
const FEATURES: usize = CHANNELS[3] * SIDES[3] * SIDES[3];

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub weights: Vec<f32>,
    pub biases: Vec<f32>,
}

/// Three convolutions, then two dense layers. Values of all channels at one pixel are
/// adjacent. Weights are ordered kernel position, input channel, output channel, so that
/// every inner loop runs over the outputs of a single input value.
#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub layers: [Layer; 5],
}

/// Weights and biases in each layer.
pub const SIZES: [(usize, usize); 5] = [
    (CHANNELS[0] * CHANNELS[1] * 9, CHANNELS[1]),
    (CHANNELS[1] * CHANNELS[2] * 9, CHANNELS[2]),
    (CHANNELS[2] * CHANNELS[3] * 9, CHANNELS[3]),
    (FEATURES * HIDDEN, HIDDEN),
    (HIDDEN * CLASSES, CLASSES),
];

impl Network {
    /// Reads, for each layer: a scale, its weights as signed bytes, then its biases.
    pub fn decode(mut bytes: &[u8]) -> Option<Self> {
        let mut layers = Vec::with_capacity(SIZES.len());
        for (weights, biases) in SIZES {
            let scale = floats(bytes.split_off(..4)?).next()?;
            layers.push(Layer {
                weights: bytes
                    .split_off(..weights)?
                    .iter()
                    .map(|&byte| f32::from(byte.cast_signed()) * scale)
                    .collect(),
                biases: floats(bytes.split_off(..biases * 4)?).collect(),
            });
        }
        bytes.is_empty().then_some(())?;
        Some(Self {
            layers: layers.try_into().ok()?,
        })
    }

    /// Probability of each class.
    pub fn classify(&self, patch: &Patch) -> [f32; CLASSES] {
        let mut planes = patch.to_vec();
        for (index, layer) in self.layers[..3].iter().enumerate() {
            planes = convolve(layer, &planes, SIDES[index]);
            rectify(&mut planes);
            planes = halve(&planes, SIDES[index]);
        }
        let mut hidden = multiply(&self.layers[3], &planes);
        rectify(&mut hidden);
        softmax(&multiply(&self.layers[4], &hidden))
    }
}

fn floats(bytes: &[u8]) -> impl Iterator<Item = f32> {
    bytes
        .as_chunks()
        .0
        .iter()
        .map(|&bytes| f32::from_le_bytes(bytes))
}

/// 3x3 convolution that treats everything outside the planes as zero.
pub fn convolve(layer: &Layer, input: &[f32], side: usize) -> Vec<f32> {
    let outputs = layer.biases.len();
    let inputs = input.len() / (side * side);
    let mut output = layer.biases.repeat(side * side);
    for (pixel, values) in input.chunks_exact(inputs).enumerate() {
        for_each_neighbour(side, pixel, |position, target| {
            let kernel = &layer.weights[position * inputs * outputs..][..inputs * outputs];
            spread(kernel, values, &mut output[target * outputs..][..outputs]);
        });
    }
    output
}

/// Calls back with the kernel position and output pixel for everything `pixel` affects.
pub fn for_each_neighbour(side: usize, pixel: usize, mut visit: impl FnMut(usize, usize)) {
    let (x, y) = (pixel % side, pixel / side);
    for near_y in y.saturating_sub(1)..(y + 2).min(side) {
        for near_x in x.saturating_sub(1)..(x + 2).min(side) {
            visit(
                3 * (near_y + 1 - y) + near_x + 1 - x,
                near_y * side + near_x,
            );
        }
    }
}

/// Adds each input times its row of weights to the outputs.
fn spread(weights: &[f32], input: &[f32], output: &mut [f32]) {
    for (row, &value) in weights.chunks_exact(output.len()).zip(input) {
        // Paper and rectified values are exactly zero, so this skips most of the work.
        if value != 0.0 {
            for (output, weight) in output.iter_mut().zip(row) {
                *output += value * weight;
            }
        }
    }
}

pub fn rectify(values: &mut [f32]) {
    for value in values {
        *value = value.max(0.0);
    }
}

/// Keeps the largest of every 2x2 block; an odd last row or column is dropped.
pub fn halve(input: &[f32], side: usize) -> Vec<f32> {
    let channels = input.len() / (side * side);
    let half = side / 2;
    let mut output = vec![f32::NEG_INFINITY; half * half * channels];
    for y in 0..2 * half {
        for x in 0..2 * half {
            let target = &mut output[(y / 2 * half + x / 2) * channels..][..channels];
            let source = &input[(y * side + x) * channels..][..channels];
            for (target, source) in target.iter_mut().zip(source) {
                *target = target.max(*source);
            }
        }
    }
    output
}

pub fn multiply(layer: &Layer, input: &[f32]) -> Vec<f32> {
    let mut output = layer.biases.clone();
    spread(&layer.weights, input, &mut output);
    output
}

pub fn softmax(scores: &[f32]) -> [f32; CLASSES] {
    let highest = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let odds: [f32; CLASSES] = std::array::from_fn(|class| (scores[class] - highest).exp());
    let total: f32 = odds.iter().sum();
    odds.map(|odds| odds / total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(weights: &[f32], bias: f32) -> Layer {
        Layer {
            weights: weights.to_vec(),
            biases: vec![bias],
        }
    }

    #[test]
    fn convolution_spreads_an_input_by_its_kernel() {
        let kernel = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0];
        let mut input = [0.0; 9];
        input[4] = 1.0;
        assert_eq!(convolve(&layer(&kernel, 0.0), &input, 3), kernel);
        input = [0.0; 9];
        input[0] = 2.0;
        let output = convolve(&layer(&kernel, 0.5), &input, 3);
        assert_eq!(output, [10.5, 12.5, 0.5, 16.5, 18.5, 0.5, 0.5, 0.5, 0.5]);
    }

    #[test]
    fn halving_drops_an_odd_edge() {
        let input: Vec<f32> = (0..9u8).map(f32::from).collect();
        assert_eq!(halve(&input, 3), [4.0]);
    }

    #[test]
    fn rejects_weights_of_the_wrong_length() {
        assert!(Network::decode(&[0; 100]).is_none());
        let expected: usize = SIZES
            .iter()
            .map(|(weights, biases)| 4 + weights + 4 * biases)
            .sum();
        assert!(Network::decode(&vec![0; expected]).is_some());
        assert!(Network::decode(&vec![0; expected + 1]).is_none());
    }
}
