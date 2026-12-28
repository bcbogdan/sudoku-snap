//! Trains the scanner's digit classifier on cells drawn from openly licensed fonts.
//! See README.md for how to fetch the fonts and reproduce the committed weights.

mod gradient;
mod random;
mod sample;
mod shapes;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::{env, fs, thread};

use sudoku_scan::training::{CLASSES, Layer, Network, PATCH, SIZES};

use gradient::Gradient;
use random::Random;
use sample::{Sample, draw};
use shapes::Face;

const SEED: u64 = 20_261_227;
const STEPS: usize = 14_000;
/// Drawing a sample costs more than learning from it, so each is used several times.
const POOL: usize = 400_000;
const LEARNING_RATE: f32 = 2e-3;
const WEIGHT_DECAY: f32 = 1e-4;
/// A batch is always split the same way, so the thread count cannot change the result.
const SHARDS: usize = 8;
const SHARD_SAMPLES: usize = 32;
const CHECK_SAMPLES: usize = 20_000;

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [fonts, output] = arguments.as_slice() else {
        return Err("usage: digit-trainer <font directory> <weights file or preview.pgm>".into());
    };
    let list = include_str!("../fonts.tsv");
    let training = load(fonts, list, "train")?;
    let held_out = load(fonts, list, "check")?;
    println!(
        "{} training faces, {} held out",
        training.len(),
        held_out.len()
    );

    if output
        .extension()
        .is_some_and(|extension| extension == "pgm")
    {
        fs::write(output, preview(&training))?;
        return Ok(());
    }
    let network = train(&training)?;
    let bytes = encode(&network);
    let compact = Network::decode(&bytes).ok_or("encoded weights do not decode")?;
    report("full precision", &network, &held_out);
    report("as saved", &compact, &held_out);
    fs::write(output, bytes)?;
    Ok(())
}

/// Columns: use, path in the Google Fonts repository, SHA-256, licence.
fn load(directory: &Path, list: &str, wanted: &str) -> Result<Vec<Face>, Box<dyn Error>> {
    let mut faces = Vec::new();
    for line in list.lines() {
        let mut columns = line.split('\t');
        if columns.next() != Some(wanted) {
            continue;
        }
        let path = columns
            .next()
            .ok_or("fonts.tsv has a line without a path")?;
        let name = path.rsplit('/').next().unwrap_or(path);
        faces.extend(Face::load(&directory.join(name))?);
    }
    Ok(faces)
}

fn next_sample(faces: &[Face], seed: u64, index: u64) -> Sample {
    let mut random = Random::new(seed, index);
    loop {
        if let Some(sample) = draw(faces, &mut random) {
            return sample;
        }
    }
}

/// A sheet of training samples to check by eye, one row per class.
fn preview(faces: &[Face]) -> Vec<u8> {
    const COLUMNS: usize = 40;
    let width = COLUMNS * PATCH;
    let mut sheet = vec![0u8; width * PATCH * CLASSES];
    let mut filled = [0; CLASSES];
    for index in 0.. {
        if filled.iter().all(|&count| count == COLUMNS) {
            break;
        }
        let sample = next_sample(faces, SEED, index);
        let column = filled[sample.class];
        if column == COLUMNS {
            continue;
        }
        filled[sample.class] += 1;
        for (y, row) in sample.patch.chunks_exact(PATCH).enumerate() {
            let start = (sample.class * PATCH + y) * width + column * PATCH;
            for (pixel, value) in sheet[start..].iter_mut().zip(row) {
                *pixel = (value * 255.0) as u8;
            }
        }
    }
    let mut file = format!("P5 {width} {} 255\n", PATCH * CLASSES).into_bytes();
    file.extend(sheet);
    file
}

fn train(faces: &[Face]) -> Result<Network, Box<dyn Error>> {
    let mut random = Random::new(SEED, u64::MAX);
    let mut network = Network {
        layers: SIZES.map(|(weights, biases)| {
            let inputs = (weights / biases) as f32;
            Layer {
                weights: (0..weights)
                    .map(|_| (2.0 / inputs).sqrt() * random.normal())
                    .collect(),
                biases: vec![0.0; biases],
            }
        }),
    };
    let mut optimizer = Optimizer::new();
    let pool = draw_pool(faces)?;
    let threads = threads()?;
    let mut recent = 0.0;
    for step in 0..STEPS {
        let mut shards: Vec<Gradient> = (0..SHARDS).map(|_| Gradient::zero()).collect();
        let (network_now, pool) = (&network, &pool);
        thread::scope(|scope| {
            for (group, shards) in shards.chunks_mut(SHARDS.div_ceil(threads)).enumerate() {
                let first = step * SHARDS + group * SHARDS.div_ceil(threads);
                scope.spawn(move || {
                    for (offset, shard) in shards.iter_mut().enumerate() {
                        let mut random = Random::new(SEED + 2, (first + offset) as u64);
                        for _ in 0..SHARD_SAMPLES {
                            shard.learn(network_now, &random.pick(pool).unpack());
                        }
                    }
                });
            }
        });
        let mut total = Gradient::zero();
        for shard in &shards {
            total.add(shard);
        }
        let batch = (SHARDS * SHARD_SAMPLES) as f32;
        recent += total.loss / batch;
        optimizer.step(&mut network, &total, batch, step);
        if (step + 1) % 500 == 0 {
            println!("step {:5}  loss {:.4}", step + 1, recent / 500.0);
            recent = 0.0;
        }
    }
    Ok(network)
}

fn threads() -> Result<usize, Box<dyn Error>> {
    Ok(thread::available_parallelism()?.get().min(4))
}

/// A sample at one byte per pixel.
struct Packed {
    patch: [u8; PATCH * PATCH],
    class: u8,
}

impl Packed {
    fn unpack(&self) -> Sample {
        Sample {
            patch: self.patch.map(|value| f32::from(value) / 255.0),
            class: usize::from(self.class),
        }
    }
}

fn draw_pool(faces: &[Face]) -> Result<Vec<Packed>, Box<dyn Error>> {
    let group = POOL.div_ceil(threads()?);
    let mut pool = Vec::with_capacity(POOL);
    thread::scope(|scope| {
        let workers: Vec<_> = (0..POOL)
            .step_by(group)
            .map(|first| {
                scope.spawn(move || {
                    (first..(first + group).min(POOL))
                        .map(|index| {
                            let sample = next_sample(faces, SEED, index as u64);
                            Packed {
                                patch: sample.patch.map(|value| (value * 255.0).round() as u8),
                                class: sample.class as u8,
                            }
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for worker in workers {
            pool.extend(worker.join().map_err(|_| "a drawing thread panicked")?);
        }
        println!("drew {} samples", pool.len());
        Ok(pool)
    })
}

/// Adam with decoupled weight decay and a cosine schedule.
struct Optimizer {
    mean: Gradient,
    square: Gradient,
}

impl Optimizer {
    fn new() -> Self {
        Self {
            mean: Gradient::zero(),
            square: Gradient::zero(),
        }
    }

    fn step(&mut self, network: &mut Network, gradient: &Gradient, batch: f32, step: usize) {
        const KEEP_MEAN: f32 = 0.9;
        const KEEP_SQUARE: f32 = 0.999;
        let count = step as i32 + 1;
        let warmup = (count as f32 / 300.0).min(1.0);
        let progress = step as f32 / STEPS as f32;
        let rate = LEARNING_RATE
            * warmup
            * (0.02 + 0.98 * (1.0 + (std::f32::consts::PI * progress).cos()) / 2.0);
        let mean_scale = 1.0 - KEEP_MEAN.powi(count);
        let square_scale = 1.0 - KEEP_SQUARE.powi(count);
        let update = |values: &mut [f32],
                      change: &[f32],
                      mean: &mut [f32],
                      square: &mut [f32],
                      decay: f32| {
            for (((value, change), mean), square) in
                values.iter_mut().zip(change).zip(mean).zip(square)
            {
                let change = change / batch;
                *mean = KEEP_MEAN * *mean + (1.0 - KEEP_MEAN) * change;
                *square = KEEP_SQUARE * *square + (1.0 - KEEP_SQUARE) * change * change;
                let direction = (*mean / mean_scale) / ((*square / square_scale).sqrt() + 1e-8);
                *value -= rate * (direction + decay * *value);
            }
        };
        for (index, layer) in network.layers.iter_mut().enumerate() {
            let change = &gradient.layers[index];
            let mean = &mut self.mean.layers[index];
            let square = &mut self.square.layers[index];
            update(
                &mut layer.weights,
                &change.weights,
                &mut mean.weights,
                &mut square.weights,
                WEIGHT_DECAY,
            );
            update(
                &mut layer.biases,
                &change.biases,
                &mut mean.biases,
                &mut square.biases,
                0.0,
            );
        }
    }
}

/// The format `Network::decode` reads.
fn encode(network: &Network) -> Vec<u8> {
    let mut bytes = Vec::new();
    for layer in &network.layers {
        let largest = layer
            .weights
            .iter()
            .fold(0f32, |most, weight| most.max(weight.abs()));
        let scale = largest / 127.0;
        bytes.extend(scale.to_le_bytes());
        bytes.extend(
            layer
                .weights
                .iter()
                .map(|weight| ((weight / scale).round() as i8).cast_unsigned()),
        );
        bytes.extend(layer.biases.iter().flat_map(|bias| bias.to_le_bytes()));
    }
    bytes
}

fn report(name: &str, network: &Network, faces: &[Face]) {
    let (mut wrong, mut confident) = (0, 0);
    let mut confused = [[0usize; 10]; 10];
    for index in 0..CHECK_SAMPLES {
        let sample = next_sample(faces, SEED + 1, index as u64);
        let odds = network.classify(&sample.patch);
        let (class, confidence) = (0..)
            .zip(odds)
            .max_by(|a: &(usize, f32), b| a.1.total_cmp(&b.1))
            .unwrap_or_default();
        confused[sample.class][class] += 1;
        if class != sample.class {
            wrong += 1;
            confident += usize::from(confidence >= 0.9);
        }
    }
    println!("{name}: {wrong} of {CHECK_SAMPLES} wrong, {confident} of those confident");
    for (class, row) in confused.iter().enumerate() {
        println!("  {class}: {row:?}");
    }
}
