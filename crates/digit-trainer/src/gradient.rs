use sudoku_scan::training::{
    CHANNELS, CLASSES, Layer, Network, SIDES, SIZES, convolve, for_each_neighbour, halve, multiply,
    rectify, softmax,
};

use crate::sample::Sample;

/// Derivatives of the loss, laid out like the network itself.
pub struct Gradient {
    pub layers: [Layer; 5],
    pub loss: f32,
}

impl Gradient {
    pub fn zero() -> Self {
        Self {
            layers: SIZES.map(|(weights, biases)| Layer {
                weights: vec![0.0; weights],
                biases: vec![0.0; biases],
            }),
            loss: 0.0,
        }
    }

    pub fn add(&mut self, other: &Self) {
        self.loss += other.loss;
        for (layer, other) in self.layers.iter_mut().zip(&other.layers) {
            accumulate(&mut layer.weights, &other.weights, 1.0);
            accumulate(&mut layer.biases, &other.biases, 1.0);
        }
    }

    /// Adds the cross-entropy gradient of one sample.
    pub fn learn(&mut self, network: &Network, sample: &Sample) {
        let mut inputs = vec![sample.patch.to_vec()];
        let mut activations = Vec::with_capacity(3);
        for (index, layer) in network.layers[..3].iter().enumerate() {
            let mut planes = convolve(layer, &inputs[index], SIDES[index]);
            rectify(&mut planes);
            inputs.push(halve(&planes, SIDES[index]));
            activations.push(planes);
        }
        let features = &inputs[3];
        let mut hidden = multiply(&network.layers[3], features);
        rectify(&mut hidden);
        let odds = softmax(&multiply(&network.layers[4], &hidden));
        self.loss -= odds[sample.class].max(1e-12).ln();

        let error: [f32; CLASSES] =
            std::array::from_fn(|class| odds[class] - f32::from(u8::from(class == sample.class)));
        let mut error = back_multiply(&network.layers[4], &mut self.layers[4], &hidden, &error);
        silence(&mut error, &hidden);
        let mut error = back_multiply(&network.layers[3], &mut self.layers[3], features, &error);
        for index in (0..3).rev() {
            error = back_halve(&error, &activations[index], SIDES[index]);
            silence(&mut error, &activations[index]);
            error = back_convolve(
                &network.layers[index],
                &mut self.layers[index],
                &inputs[index],
                &error,
                index,
            );
        }
    }
}

fn silence(error: &mut [f32], activation: &[f32]) {
    for (error, activation) in error.iter_mut().zip(activation) {
        if *activation <= 0.0 {
            *error = 0.0;
        }
    }
}

fn accumulate(target: &mut [f32], source: &[f32], factor: f32) {
    for (target, source) in target.iter_mut().zip(source) {
        *target += factor * source;
    }
}

/// Sums in lanes because strict floating-point order would prevent vectorization.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let (a, a_rest) = a.as_chunks::<8>();
    let (b, b_rest) = b.as_chunks::<8>();
    let mut lanes = [0.0; 8];
    for (a, b) in a.iter().zip(b) {
        for (lane, (a, b)) in lanes.iter_mut().zip(a.iter().zip(b)) {
            *lane += a * b;
        }
    }
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum();
    lanes.iter().sum::<f32>() + rest
}

/// The reverse of spreading `input` over outputs that turned out wrong by `error`.
fn gather(weights: &[f32], gradient: &mut [f32], input: &[f32], error: &[f32], back: &mut [f32]) {
    let rows = weights
        .chunks_exact(error.len())
        .zip(gradient.chunks_exact_mut(error.len()));
    for ((weights, gradient), (&value, back)) in rows.zip(input.iter().zip(back)) {
        // Rectified inputs neither affected the output nor pass an error further back.
        if value != 0.0 {
            accumulate(gradient, error, value);
            *back += dot(weights, error);
        }
    }
}

fn back_multiply(layer: &Layer, gradient: &mut Layer, input: &[f32], error: &[f32]) -> Vec<f32> {
    let mut back = vec![0.0; input.len()];
    accumulate(&mut gradient.biases, error, 1.0);
    gather(
        &layer.weights,
        &mut gradient.weights,
        input,
        error,
        &mut back,
    );
    back
}

fn back_convolve(
    layer: &Layer,
    gradient: &mut Layer,
    input: &[f32],
    error: &[f32],
    index: usize,
) -> Vec<f32> {
    let (side, inputs, outputs) = (SIDES[index], CHANNELS[index], CHANNELS[index + 1]);
    let kernel = inputs * outputs;
    for error in error.chunks_exact(outputs) {
        accumulate(&mut gradient.biases, error, 1.0);
    }
    let mut back = vec![0.0; input.len()];
    let pixels = input
        .chunks_exact(inputs)
        .zip(back.chunks_exact_mut(inputs));
    for (pixel, (values, back)) in pixels.enumerate() {
        for_each_neighbour(side, pixel, |position, target| {
            gather(
                &layer.weights[position * kernel..][..kernel],
                &mut gradient.weights[position * kernel..][..kernel],
                values,
                &error[target * outputs..][..outputs],
                back,
            );
        });
    }
    back
}

/// Passes the error to whichever pixel of each 2x2 block was the largest.
fn back_halve(error: &[f32], activation: &[f32], side: usize) -> Vec<f32> {
    let (half, channels) = (side / 2, activation.len() / (side * side));
    let mut back = vec![0.0; activation.len()];
    for (at, &error) in error.iter().enumerate() {
        let (pixel, channel) = (at / channels, at % channels);
        let corner = (pixel / half * 2 * side + pixel % half * 2) * channels + channel;
        let below = corner + side * channels;
        let largest = [corner, corner + channels, below, below + channels]
            .into_iter()
            .max_by(|&a, &b| activation[a].total_cmp(&activation[b]))
            .unwrap_or(corner);
        back[largest] = error;
    }
    back
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Random;

    #[test]
    fn matches_a_numerical_derivative() {
        let mut random = Random::new(1, 0);
        let mut network = Network {
            layers: SIZES.map(|(weights, biases)| Layer {
                weights: (0..weights).map(|_| 0.1 * random.normal()).collect(),
                biases: vec![0.01; biases],
            }),
        };
        let sample = Sample {
            patch: std::array::from_fn(|_| random.unit()),
            class: 3,
        };
        let mut gradient = Gradient::zero();
        gradient.learn(&network, &sample);
        for (layer, (weights, _)) in SIZES.into_iter().enumerate() {
            let at = (0..weights)
                .max_by(|&a, &b| {
                    let size = |at: usize| gradient.layers[layer].weights[at].abs();
                    size(a).total_cmp(&size(b))
                })
                .unwrap();
            let mut loss = |change: f32| {
                network.layers[layer].weights[at] += change;
                let mut probe = Gradient::zero();
                probe.learn(&network, &sample);
                network.layers[layer].weights[at] -= change;
                probe.loss
            };
            let numerical = (loss(1e-3) - loss(-1e-3)) / 2e-3;
            let exact = gradient.layers[layer].weights[at];
            assert!(
                (numerical - exact).abs() < 0.03 * exact.abs() + 1e-3,
                "layer {layer}: {numerical} is not {exact}"
            );
        }
    }
}
