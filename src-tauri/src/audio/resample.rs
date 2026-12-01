//! Streaming mono resampler: any device rate -> 16 kHz signed 16-bit PCM.
//!
//! Speech recognition only needs content below ~7 kHz, so a short windowed-sinc
//! low-pass followed by fractional linear interpolation is both accurate enough
//! and cheap (well under 1% of one core at 48 kHz). The resampler keeps its own
//! history, so audio can be fed in arbitrarily sized callback buffers.

pub const TARGET_RATE: u32 = 16_000;

pub struct Resampler {
    /// Input samples consumed per output sample.
    step: f64,
    /// Fractional read position into `filtered`.
    pos: f64,
    /// Low-pass filtered input awaiting interpolation.
    filtered: Vec<f32>,
    /// FIR taps (empty when no filtering is needed).
    taps: Vec<f32>,
    /// Ring of the most recent raw input samples, `taps.len()` long.
    history: Vec<f32>,
    hist_idx: usize,
    passthrough: bool,
}

impl Resampler {
    pub fn new(input_rate: u32) -> Self {
        let input_rate = input_rate.max(1);
        let passthrough = input_rate == TARGET_RATE;
        let taps = if input_rate > TARGET_RATE {
            // Cut off at 0.45 * target rate (7.2 kHz), normalised to the input rate.
            design_lowpass(63, 0.45 * TARGET_RATE as f64 / input_rate as f64)
        } else {
            Vec::new()
        };
        let n = taps.len();
        Self {
            step: input_rate as f64 / TARGET_RATE as f64,
            pos: 0.0,
            filtered: Vec::with_capacity(4096),
            history: vec![0.0; n],
            hist_idx: 0,
            taps,
            passthrough,
        }
    }

    /// Feed mono `f32` samples in [-1, 1]; appends 16 kHz PCM to `out`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<i16>) {
        if self.passthrough {
            out.extend(input.iter().map(|&s| to_i16(s)));
            return;
        }

        if self.taps.is_empty() {
            self.filtered.extend_from_slice(input);
        } else {
            let n = self.taps.len();
            for &s in input {
                self.history[self.hist_idx] = s;
                self.hist_idx = (self.hist_idx + 1) % n;
                // Convolve: oldest sample pairs with taps[0].
                let mut acc = 0.0f32;
                let mut idx = self.hist_idx;
                for &t in &self.taps {
                    acc += t * self.history[idx];
                    idx += 1;
                    if idx == n {
                        idx = 0;
                    }
                }
                self.filtered.push(acc);
            }
        }

        while self.pos + 1.0 < self.filtered.len() as f64 {
            let i = self.pos as usize;
            let frac = (self.pos - i as f64) as f32;
            let s = self.filtered[i] * (1.0 - frac) + self.filtered[i + 1] * frac;
            out.push(to_i16(s));
            self.pos += self.step;
        }

        let consumed = (self.pos as usize).min(self.filtered.len());
        if consumed > 0 {
            self.filtered.drain(..consumed);
            self.pos -= consumed as f64;
        }
    }
}

#[inline]
pub fn to_i16(s: f32) -> i16 {
    (s.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16
}

/// Hamming-windowed sinc low-pass. `cutoff` is a fraction of the sample rate (0..0.5).
fn design_lowpass(len: usize, cutoff: f64) -> Vec<f32> {
    let m = (len - 1) as f64;
    let mut taps: Vec<f64> = (0..len)
        .map(|i| {
            let x = i as f64 - m / 2.0;
            let sinc = if x == 0.0 {
                2.0 * cutoff
            } else {
                (2.0 * std::f64::consts::PI * cutoff * x).sin() / (std::f64::consts::PI * x)
            };
            let window = 0.54 - 0.46 * (2.0 * std::f64::consts::PI * i as f64 / m).cos();
            sinc * window
        })
        .collect();
    let sum: f64 = taps.iter().sum();
    for t in &mut taps {
        *t /= sum;
    }
    taps.into_iter().map(|t| t as f32).collect()
}

/// Average interleaved frames down to one channel.
pub fn downmix_into(interleaved: &[f32], channels: usize, out: &mut Vec<f32>) {
    let channels = channels.max(1);
    if channels == 1 {
        out.extend_from_slice(interleaved);
        return;
    }
    let inv = 1.0 / channels as f32;
    out.extend(
        interleaved
            .chunks_exact(channels)
            .map(|frame| frame.iter().sum::<f32>() * inv),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(freq: f32, rate: u32, secs: f32) -> Vec<f32> {
        let n = (rate as f32 * secs) as usize;
        (0..n)
            .map(|i| 0.5 * (2.0 * std::f32::consts::PI * freq * i as f32 / rate as f32).sin())
            .collect()
    }

    fn rms(x: &[i16]) -> f32 {
        let s: f64 = x.iter().map(|&v| (v as f64 / i16::MAX as f64).powi(2)).sum();
        (s / x.len().max(1) as f64).sqrt() as f32
    }

    fn zero_crossings(x: &[i16]) -> usize {
        x.windows(2).filter(|w| (w[0] < 0) != (w[1] < 0)).count()
    }

    #[test]
    fn output_length_matches_ratio_in_chunks() {
        let input = tone(440.0, 48_000, 1.0);
        let mut r = Resampler::new(48_000);
        let mut out = Vec::new();
        for chunk in input.chunks(480) {
            r.process(chunk, &mut out);
        }
        let expected = 16_000i64;
        assert!((out.len() as i64 - expected).abs() <= 2, "len {}", out.len());
    }

    #[test]
    fn preserves_speech_band_tone() {
        let mut r = Resampler::new(44_100);
        let mut out = Vec::new();
        r.process(&tone(1_000.0, 44_100, 1.0), &mut out);
        // Skip filter warm-up; a 1 kHz tone has ~2000 crossings per second.
        let body = &out[200..];
        let per_sec = zero_crossings(body) as f32 * 16_000.0 / body.len() as f32;
        assert!((per_sec - 2_000.0).abs() < 20.0, "crossings/s {per_sec}");
        assert!((rms(body) - 0.5 / 2f32.sqrt()).abs() < 0.03, "rms {}", rms(body));
    }

    #[test]
    fn attenuates_content_above_nyquist() {
        let mut r = Resampler::new(48_000);
        let mut out = Vec::new();
        r.process(&tone(12_000.0, 48_000, 0.5), &mut out);
        assert!(rms(&out[200..]) < 0.02, "alias rms {}", rms(&out[200..]));
    }

    #[test]
    fn passthrough_at_16k() {
        let mut r = Resampler::new(16_000);
        let mut out = Vec::new();
        r.process(&[0.0, 1.0, -1.0, 2.0], &mut out);
        assert_eq!(out, vec![0, i16::MAX, -i16::MAX, i16::MAX]);
    }

    #[test]
    fn upsamples_low_rate_devices() {
        let mut r = Resampler::new(8_000);
        let mut out = Vec::new();
        r.process(&tone(500.0, 8_000, 1.0), &mut out);
        assert!((out.len() as i64 - 16_000).abs() <= 3);
    }

    #[test]
    fn downmix_averages_channels() {
        let mut out = Vec::new();
        downmix_into(&[1.0, 0.0, 0.5, 0.5], 2, &mut out);
        assert_eq!(out, vec![0.5, 0.5]);
    }
}
