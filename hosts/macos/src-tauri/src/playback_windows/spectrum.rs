//! The visualiser's levels, a port of `native/spectrum.c`: a 2048-point FFT of the mono mix,
//! reduced to overall loudness, three ranges and 32 log-spaced bars, each mapped to 0–1.

use crate::models::PlaybackSpectrum;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicU32, Ordering};

const FFT_POWER: usize = 11;
const FFT_SIZE: usize = 1 << FFT_POWER;
const FFT_BINS: usize = FFT_SIZE / 2;
const BARS: usize = 32;
const FEATURES: usize = 4 + BARS;
/// `vDSP_HANN_NORM`'s scale, so the levels match the macOS visualiser.
const HANN_NORM: f32 = 0.816_496_6;

#[derive(Clone, Copy)]
struct BinRange {
    first: usize,
    past_last: usize,
}

fn bins(rate: f64, low: f64, high: f64) -> BinRange {
    let resolution = rate / FFT_SIZE as f64;
    let first = (low / resolution).ceil().clamp(1.0, (FFT_BINS - 1) as f64) as usize;
    let past_last = ((high / resolution).ceil().max((first + 1) as f64)).min(FFT_BINS as f64) as usize;
    BinRange { first, past_last }
}

/// What the render thread publishes and a snapshot reads. A reader sees a complete frame or none.
pub(crate) struct SpectrumOutput {
    sequence: AtomicU32,
    values: [AtomicU32; FEATURES],
}

impl SpectrumOutput {
    pub(crate) fn new() -> Self {
        Self {
            sequence: AtomicU32::new(0),
            values: [const { AtomicU32::new(0) }; FEATURES],
        }
    }

    pub(crate) fn clear(&self) {
        self.sequence.store(0, Ordering::Release);
    }

    fn publish(&self, output: &[f32; FEATURES]) {
        self.sequence.fetch_add(1, Ordering::AcqRel);
        for (slot, value) in self.values.iter().zip(output) {
            slot.store(value.to_bits(), Ordering::Relaxed);
        }
        self.sequence.fetch_add(1, Ordering::AcqRel);
    }

    pub(crate) fn read(&self) -> Option<PlaybackSpectrum> {
        let before = self.sequence.load(Ordering::Acquire);
        if before == 0 || before % 2 == 1 {
            return None;
        }
        let value = |i: usize| f32::from_bits(self.values[i].load(Ordering::Relaxed));
        let spectrum = PlaybackSpectrum {
            rms: value(0),
            sub_bass: value(1),
            mid_range: value(2),
            high_presence: value(3),
            bars32: (0..BARS).map(|i| value(4 + i)).collect(),
        };
        (before == self.sequence.load(Ordering::Acquire)).then_some(spectrum)
    }
}

pub(crate) struct SpectrumAnalyser {
    filled: usize,
    input: Vec<f32>,
    window: Vec<f32>,
    real: Vec<f32>,
    imaginary: Vec<f32>,
    power: Vec<f32>,
    twiddles: Vec<(f32, f32)>,
    ranges: [BinRange; 3 + BARS],
}

impl SpectrumAnalyser {
    pub(crate) fn new(rate: f64) -> Self {
        let mut ranges = [BinRange { first: 1, past_last: 2 }; 3 + BARS];
        ranges[0] = bins(rate, 20.0, 80.0);
        ranges[1] = bins(rate, 250.0, 2000.0);
        ranges[2] = bins(rate, 4000.0, 16000.0);
        for i in 0..BARS {
            let factor = 800.0f64;
            ranges[3 + i] = bins(
                rate,
                20.0 * factor.powf(i as f64 / BARS as f64),
                20.0 * factor.powf((i + 1) as f64 / BARS as f64),
            );
        }
        Self {
            filled: 0,
            input: vec![0.0; FFT_SIZE],
            window: (0..FFT_SIZE)
                .map(|n| HANN_NORM * (1.0 - (2.0 * PI * n as f32 / FFT_SIZE as f32).cos()))
                .collect(),
            real: vec![0.0; FFT_SIZE],
            imaginary: vec![0.0; FFT_SIZE],
            power: vec![0.0; FFT_BINS],
            twiddles: (0..FFT_SIZE / 2)
                .map(|k| {
                    let angle = -2.0 * PI * k as f32 / FFT_SIZE as f32;
                    (angle.cos(), angle.sin())
                })
                .collect(),
            ranges,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.filled = 0;
    }

    /// Feed interleaved samples (after the sound effects, so the visualiser shows what is heard).
    pub(crate) fn push(&mut self, samples: &[f32], channels: usize, output: &SpectrumOutput) {
        if channels == 0 {
            return;
        }
        for frame in samples.chunks_exact(channels) {
            let sum: f32 = frame.iter().sum();
            self.input[self.filled] = if sum.is_finite() { sum / channels as f32 } else { 0.0 };
            self.filled += 1;
            if self.filled == FFT_SIZE {
                self.publish(output);
                self.filled = 0;
            }
        }
    }

    fn publish(&mut self, output: &SpectrumOutput) {
        let mut features = [0.0f32; FEATURES];
        let energy: f32 = self.input.iter().map(|x| x * x).sum();
        features[0] = (energy / FFT_SIZE as f32).sqrt().min(1.0);
        for n in 0..FFT_SIZE {
            self.real[n] = self.input[n] * self.window[n];
            self.imaginary[n] = 0.0;
        }
        fft(&mut self.real, &mut self.imaginary, &self.twiddles);
        // vDSP's real FFT is scaled by 2; match it so the same dB mapping applies.
        for k in 0..FFT_BINS {
            let (re, im) = (2.0 * self.real[k], 2.0 * self.imaginary[k]);
            self.power[k] = re * re + im * im;
        }
        for (i, range) in self.ranges.iter().enumerate() {
            features[i + 1] = band_level(&self.power, *range);
        }
        output.publish(&features);
    }
}

fn band_level(power: &[f32], range: BinRange) -> f32 {
    let peak = power[range.first..range.past_last].iter().copied().fold(0.0f32, f32::max);
    // Hann window and real FFT scaling. Map -72 to -18 dBFS into the visual range.
    let amplitude = peak.sqrt() / (FFT_SIZE as f32 / 2.0);
    ((20.0 * amplitude.max(1.0e-6).log10() + 72.0) / 54.0).clamp(0.0, 1.0)
}

/// In-place iterative radix-2 FFT.
fn fft(real: &mut [f32], imaginary: &mut [f32], twiddles: &[(f32, f32)]) {
    let n = real.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            real.swap(i, j);
            imaginary.swap(i, j);
        }
    }
    let mut length = 2;
    while length <= n {
        let step = n / length;
        for start in (0..n).step_by(length) {
            for k in 0..length / 2 {
                let (wr, wi) = twiddles[k * step];
                let (a, b) = (start + k, start + k + length / 2);
                let tr = real[b] * wr - imaginary[b] * wi;
                let ti = real[b] * wi + imaginary[b] * wr;
                real[b] = real[a] - tr;
                imaginary[b] = imaginary[a] - ti;
                real[a] += tr;
                imaginary[a] += ti;
            }
        }
        length <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lights_its_own_bar() {
        let rate = 48_000.0;
        let mut analyser = SpectrumAnalyser::new(rate);
        let output = SpectrumOutput::new();
        let tone: Vec<f32> = (0..FFT_SIZE * 2)
            .flat_map(|n| {
                let x = 0.5 * (2.0 * PI * 1000.0 * n as f32 / rate as f32).sin();
                [x, x]
            })
            .collect();
        analyser.push(&tone, 2, &output);
        let spectrum = output.read().expect("a complete frame");
        assert!(spectrum.mid_range > 0.8, "mid {}", spectrum.mid_range);
        assert!(spectrum.sub_bass < 0.3, "sub {}", spectrum.sub_bass);
        assert!(spectrum.rms > 0.3);
    }
}
