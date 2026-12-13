//! Decision D21: the sound effects every item plays through (equaliser, wider stereo, night-time
//! compression). One setting for the whole app; each player's render thread follows it.
//! A line-for-line port of `native/sound.c` for interleaved float samples.

use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

pub(crate) const EQ_BANDS: usize = 10;
pub(crate) const MAX_CHANNELS: usize = 8;

const BAND_HZ: [f32; EQ_BANDS] = [32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
const BAND_Q: f64 = 1.41; // about an octave wide each
const MAX_GAIN_DB: f32 = 12.0;
const WIDE_SIDE: f32 = 1.4;

// What the interface asked for. Written by commands, read by every render thread.
static TARGET_GAINS: [AtomicU32; EQ_BANDS] = [const { AtomicU32::new(0) }; EQ_BANDS];
static TARGET_WIDEN: AtomicBool = AtomicBool::new(false);
static TARGET_NIGHT: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_sound(gains: &[f32; EQ_BANDS], widen: bool, night: bool) {
    for (target, gain) in TARGET_GAINS.iter().zip(gains) {
        let gain = if gain.is_finite() { *gain } else { 0.0 };
        target.store(gain.clamp(-MAX_GAIN_DB, MAX_GAIN_DB).to_bits(), Ordering::Relaxed);
    }
    TARGET_WIDEN.store(widen, Ordering::Relaxed);
    TARGET_NIGHT.store(night, Ordering::Relaxed);
}

fn peaking(rate: f64, hz: f32, gain_db: f32) -> [f32; 5] {
    if gain_db.abs() < 0.01 || f64::from(hz) >= rate * 0.45 {
        return [1.0, 0.0, 0.0, 0.0, 0.0];
    }
    let a = 10f64.powf(f64::from(gain_db) / 40.0);
    let w0 = 2.0 * PI * f64::from(hz) / rate;
    let alpha = w0.sin() / (2.0 * BAND_Q);
    let cosine = w0.cos();
    let a0 = 1.0 + alpha / a;
    [
        ((1.0 + alpha * a) / a0) as f32,
        (-2.0 * cosine / a0) as f32,
        ((1.0 - alpha * a) / a0) as f32,
        (-2.0 * cosine / a0) as f32,
        ((1.0 - alpha / a) / a0) as f32,
    ]
}

/// Move `value` toward `target` by at most `step`.
fn glide(value: f32, target: f32, step: f32) -> f32 {
    if value < target {
        target.min(value + step)
    } else {
        target.max(value - step)
    }
}

/// A gentle ceiling: untouched below 0.9, then bending smoothly toward 1.
fn soften(x: f32) -> f32 {
    let magnitude = x.abs();
    if magnitude <= 0.9 {
        return x;
    }
    (0.9 + 0.1 * ((magnitude - 0.9) / 0.1).tanh()).copysign(x)
}

pub(crate) struct SoundState {
    rate: f64,
    gains: [f32; EQ_BANDS],
    width: f32,
    night: f32,
    preamp: f32,
    coefficients: [[f32; 5]; EQ_BANDS],
    memory: [[[f32; 2]; MAX_CHANNELS]; EQ_BANDS],
    envelope: f32,
    active: bool,
}

impl SoundState {
    pub(crate) fn new(rate: f64) -> Self {
        Self {
            rate,
            gains: [0.0; EQ_BANDS],
            width: 1.0,
            night: 0.0,
            preamp: 1.0,
            coefficients: BAND_HZ.map(|hz| peaking(rate, hz, 0.0)),
            memory: [[[0.0; 2]; MAX_CHANNELS]; EQ_BANDS],
            envelope: 0.0,
            active: false,
        }
    }

    /// Runs on the render thread: no locks, no allocation. `samples` is interleaved.
    pub(crate) fn process(&mut self, samples: &mut [f32], channels: usize) {
        if self.rate <= 0.0 || channels == 0 || samples.is_empty() {
            return;
        }
        let frames = samples.len() / channels;
        let count = channels.min(MAX_CHANNELS);

        // Take up the targets. Changes glide over a few buffers so nothing clicks.
        let seconds = (frames as f64 / self.rate) as f32;
        let mut targets = [0.0f32; EQ_BANDS];
        let mut loudest = 0.0f32;
        let mut flat = true;
        for (i, target) in targets.iter_mut().enumerate() {
            *target = f32::from_bits(TARGET_GAINS[i].load(Ordering::Relaxed));
            loudest = loudest.max(*target);
            if target.abs() >= 0.01 || self.gains[i].abs() >= 0.01 {
                flat = false;
            }
        }
        let target_width = if TARGET_WIDEN.load(Ordering::Relaxed) { WIDE_SIDE } else { 1.0 };
        let target_mix = if TARGET_NIGHT.load(Ordering::Relaxed) { 1.0 } else { 0.0 };
        let idle = flat && target_width == 1.0 && self.width == 1.0 && target_mix == 0.0 && self.night == 0.0;
        if idle {
            if self.active {
                self.memory = [[[0.0; 2]; MAX_CHANNELS]; EQ_BANDS];
                self.envelope = 0.0;
                self.preamp = 1.0;
                self.active = false;
            }
            return; // Original sound: leave the samples exactly as they are.
        }
        self.active = true;
        for i in 0..EQ_BANDS {
            let next = glide(self.gains[i], targets[i], 60.0 * seconds);
            if next != self.gains[i] {
                self.gains[i] = next;
                self.coefficients[i] = peaking(self.rate, BAND_HZ[i], next);
            }
        }
        let (from_width, from_mix, from_preamp) = (self.width, self.night, self.preamp);
        self.width = glide(self.width, target_width, 4.0 * seconds);
        self.night = glide(self.night, target_mix, 4.0 * seconds);
        // Headroom for boosts, so a raised band does not push the loudest passages into the ceiling.
        self.preamp = 10f32.powf(-0.5 * loudest / 20.0);

        let rate = self.rate as f32;
        let attack = (-1.0 / (0.005 * rate)).exp();
        let release = (-1.0 / (0.25 * rate)).exp();
        let (threshold, ratio, makeup) = (-24.0f32, 3.0f32, 8.0f32);
        for frame in 0..frames {
            let t = (frame + 1) as f32 / frames as f32;
            let width = from_width + (self.width - from_width) * t;
            let mix = from_mix + (self.night - from_mix) * t;
            let preamp = from_preamp + (self.preamp - from_preamp) * t;
            let base = frame * channels;
            let mut out = [0.0f32; MAX_CHANNELS];
            let mut peak = 0.0f32;
            for c in 0..count {
                let mut x = samples[base + c];
                if !x.is_finite() {
                    x = 0.0;
                }
                x *= preamp;
                for i in 0..EQ_BANDS {
                    let k = &self.coefficients[i];
                    if k[1] == 0.0 && k[0] == 1.0 {
                        continue;
                    }
                    let z = &mut self.memory[i][c];
                    let y = k[0] * x + z[0];
                    z[0] = k[1] * x - k[3] * y + z[1];
                    z[1] = k[2] * x - k[4] * y;
                    x = y;
                }
                out[c] = x;
                peak = peak.max(x.abs());
            }
            if count == 2 && width != 1.0 {
                let mid = 0.5 * (out[0] + out[1]);
                let side = 0.5 * (out[0] - out[1]) * width;
                out[0] = mid + side;
                out[1] = mid - side;
            }
            let mut gain = 1.0f32;
            if mix > 0.0 {
                let coefficient = if peak > self.envelope { attack } else { release };
                self.envelope = coefficient * self.envelope + (1.0 - coefficient) * peak;
                let level = 20.0 * self.envelope.max(1.0e-6).log10();
                let reduction = if level > threshold {
                    (threshold + (level - threshold) / ratio) - level
                } else {
                    0.0
                };
                gain = 10f32.powf(mix * (reduction + makeup) / 20.0);
            }
            for c in 0..count {
                samples[base + c] = soften(out[c] * gain);
            }
        }
        // Guard against a filter that ran away (it shouldn't): start clean rather than stay silent.
        let ran_away = self.memory.iter().any(|band| {
            band[..count].iter().any(|z| !z[0].is_finite() || !z[1].is_finite())
        });
        if ran_away {
            self.memory = [[[0.0; 2]; MAX_CHANNELS]; EQ_BANDS];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_settings_leave_samples_untouched() {
        set_sound(&[0.0; EQ_BANDS], false, false);
        let mut state = SoundState::new(48_000.0);
        let original: Vec<f32> = (0..960).map(|i| ((i as f32) * 0.01).sin() * 0.5).collect();
        let mut samples = original.clone();
        state.process(&mut samples, 2);
        assert_eq!(samples, original);
    }

    #[test]
    fn peaking_is_identity_at_zero_gain() {
        assert_eq!(peaking(44_100.0, 1000.0, 0.0), [1.0, 0.0, 0.0, 0.0, 0.0]);
    }
}
