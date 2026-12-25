//! Reading recordings.

use std::path::Path;

use hound::{SampleFormat, WavReader};
use tool_core::speech::SAMPLE_RATE;

/// The sound as the recognition gets it from the microphone: one channel, 16,000 samples in a second.
pub fn read(path: &Path) -> Result<Vec<f32>, String> {
    decode(path).map_err(|error| with_path(path, &error))
}

/// The length of a recording.
pub fn seconds(path: &Path) -> Result<f64, String> {
    let reader = WavReader::open(path).map_err(|error| with_path(path, &error))?;
    Ok(f64::from(reader.duration()) / f64::from(reader.spec().sample_rate))
}

fn decode(path: &Path) -> Result<Vec<f32>, hound::Error> {
    let mut reader = WavReader::open(path)?;
    let format = reader.spec();
    let samples: Vec<f32> = match format.sample_format {
        SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
        SampleFormat::Int => {
            let loudest = f64::from(1_u32 << (format.bits_per_sample - 1));
            let samples = reader.samples::<i32>().map(|sample| Ok((f64::from(sample?) / loudest) as f32));
            samples.collect::<Result<_, hound::Error>>()?
        }
    };
    let channels = usize::from(format.channels);
    let mixed = samples.chunks_exact(channels).map(|frame| frame.iter().sum::<f32>() / channels as f32);
    Ok(tool_audio::resample(mixed.collect(), format.sample_rate, SAMPLE_RATE))
}

fn with_path(path: &Path, error: &hound::Error) -> String {
    format!("{}: {error}", path.display())
}
