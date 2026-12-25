//! Makes pictures smaller without jagged edges or moiré.
//!
//! Every new pixel is a weighted mean of the old ones around it, first along the rows, then along the
//! columns. The weights are the Lanczos function with three lobes.

use tool_core::screen::RgbImage;

const LOBES: f64 = 3.0;
/// Weights are integers with this many bits after the point.
const PRECISION_BITS: u32 = 22;

/// The old pixels along one axis that make up a new one.
struct Contribution {
    first: usize,
    weights: Vec<i32>,
}

/// The sides of the new picture must not be 0.
pub fn resize(picture: RgbImage, new_width: u32, new_height: u32) -> RgbImage {
    let RgbImage { width, height, mut pixels } = picture;
    if new_width != width {
        pixels = resize_rows(&pixels, width as usize, new_width as usize);
    }
    if new_height != height {
        pixels = resize_columns(&pixels, new_width as usize * 3, new_height as usize);
    }
    RgbImage { width: new_width, height: new_height, pixels }
}

fn resize_rows(pixels: &[u8], width: usize, new_width: usize) -> Vec<u8> {
    let plan = contributions(width, new_width);
    let mut resized = Vec::with_capacity(pixels.len() / width * new_width);
    for row in pixels.chunks_exact(width * 3) {
        for part in &plan {
            resized
                .extend((0..3).map(|channel| weighted_mean(row, part.first * 3 + channel, 3, &part.weights)));
        }
    }
    resized
}

fn resize_columns(pixels: &[u8], row_bytes: usize, new_height: usize) -> Vec<u8> {
    let mut resized = Vec::with_capacity(row_bytes * new_height);
    for part in contributions(pixels.len() / row_bytes, new_height) {
        let start = part.first * row_bytes;
        resized.extend((0..row_bytes).map(|x| weighted_mean(pixels, start + x, row_bytes, &part.weights)));
    }
    resized
}

/// The mean of values that are `stride` bytes apart.
fn weighted_mean(values: &[u8], start: usize, stride: usize, weights: &[i32]) -> u8 {
    const HALF: i32 = 1 << (PRECISION_BITS - 1);
    let values = values[start..].iter().step_by(stride);
    let sum = values.zip(weights).fold(HALF, |sum, (&value, weight)| sum + i32::from(value) * weight);
    // Lanczos has negative weights, so the mean can leave the range of a color.
    (sum >> PRECISION_BITS).clamp(0, 255) as u8
}

fn contributions(length: usize, new_length: usize) -> Vec<Contribution> {
    let scale = length as f64 / new_length as f64;
    let stretch = scale.max(1.0);
    let reach = LOBES * stretch;
    let contribution = |index: usize| {
        let center = (index as f64 + 0.5) * scale;
        let first = (center - reach + 0.5).max(0.0) as usize;
        let last = ((center + reach + 0.5) as usize).min(length);
        let weights: Vec<f64> =
            (first..last).map(|pixel| lanczos((pixel as f64 - center + 0.5) * (1.0 / stretch))).collect();
        let total: f64 = weights.iter().sum();
        Contribution { first, weights: weights.iter().map(|weight| to_fixed(weight / total)).collect() }
    };
    (0..new_length).map(contribution).collect()
}

fn lanczos(x: f64) -> f64 {
    if (-LOBES..LOBES).contains(&x) { sinc(x) * sinc(x / LOBES) } else { 0.0 }
}

fn sinc(x: f64) -> f64 {
    let angle = x * std::f64::consts::PI;
    if angle == 0.0 { 1.0 } else { angle.sin() / angle }
}

/// Rounds halves away from zero.
fn to_fixed(weight: f64) -> i32 {
    (weight * f64::from(1_u32 << PRECISION_BITS)).round() as i32
}
