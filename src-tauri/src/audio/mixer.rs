//! Clock-driven two-channel mixer.
//!
//! The two sources run on independent device clocks, and WASAPI loopback
//! delivers *no* packets while nothing is playing. So frames are produced on a
//! fixed wall-clock tick rather than whenever data arrives: each tick emits one
//! interleaved stereo frame (channel 0 = the other side, channel 1 = you),
//! padding with silence on underrun and trimming backlog on overrun so latency
//! never creeps up.

use std::collections::VecDeque;

use super::Source;

/// 40 ms frames: small enough for snappy endpointing, large enough to keep
/// WebSocket overhead negligible.
pub const FRAME_MS: u64 = 40;
pub const FRAME_SAMPLES: usize = 640; // per channel at 16 kHz

/// Backlog beyond this many frames is treated as clock drift and trimmed.
const MAX_BACKLOG_FRAMES: usize = 6;
/// After trimming, keep this much buffered to absorb callback jitter.
const KEEP_AFTER_TRIM_FRAMES: usize = 2;
/// Silent ticks before a source is considered idle and re-primes its buffer.
const IDLE_TICKS: u32 = 3;

#[derive(Default)]
struct Lane {
    queue: VecDeque<i16>,
    primed: bool,
    empty_ticks: u32,
    muted: bool,
}

#[derive(Default)]
pub struct Mixer {
    lanes: [Lane; 2],
}

pub struct Frame {
    /// Interleaved stereo PCM16, `FRAME_SAMPLES * 2` samples.
    pub pcm: Vec<i16>,
    /// RMS level per channel in 0..1.
    pub levels: [f32; 2],
}

impl Mixer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, source: Source, samples: &[i16]) {
        let lane = &mut self.lanes[source as usize];
        if lane.muted {
            return;
        }
        lane.queue.extend(samples.iter().copied());
        if lane.queue.len() > MAX_BACKLOG_FRAMES * FRAME_SAMPLES {
            let excess = lane.queue.len() - KEEP_AFTER_TRIM_FRAMES * FRAME_SAMPLES;
            lane.queue.drain(..excess);
        }
    }

    pub fn set_muted(&mut self, source: Source, muted: bool) {
        let lane = &mut self.lanes[source as usize];
        lane.muted = muted;
        if muted {
            lane.queue.clear();
            lane.primed = false;
        }
    }

    pub fn tick(&mut self) -> Frame {
        let mut pcm = vec![0i16; FRAME_SAMPLES * 2];
        let mut levels = [0.0f32; 2];
        for (ch, lane) in self.lanes.iter_mut().enumerate() {
            if !lane.primed && lane.queue.len() >= FRAME_SAMPLES {
                lane.primed = true;
            }
            if !lane.primed {
                continue;
            }
            let take = lane.queue.len().min(FRAME_SAMPLES);
            if take == 0 {
                lane.empty_ticks += 1;
                if lane.empty_ticks >= IDLE_TICKS {
                    lane.primed = false;
                }
                continue;
            }
            lane.empty_ticks = 0;
            let mut sum_sq = 0.0f64;
            for (i, s) in lane.queue.drain(..take).enumerate() {
                pcm[i * 2 + ch] = s;
                let f = s as f64 / i16::MAX as f64;
                sum_sq += f * f;
            }
            levels[ch] = (sum_sq / FRAME_SAMPLES as f64).sqrt() as f32;
        }
        Frame { pcm, levels }
    }
}

/// Holds back long silences so they aren't streamed (and billed) to the
/// recogniser, without clipping speech:
/// - keeps sending for `HANGOVER_FRAMES` after the last sound, so the
///   recogniser still hears the pause it needs to detect the end of a sentence;
/// - while held back, keeps the last `PREROLL_FRAMES` so the first syllable
///   of new speech is sent too.
pub struct SilenceGate {
    quiet_frames: usize,
    preroll: VecDeque<Vec<u8>>,
}

/// RMS level treated as sound. Speech sits around 0.02–0.2, room noise below 0.005.
pub const SOUND_LEVEL: f32 = 0.006;
/// 2.5 s of silence (at 40 ms frames) before holding back.
pub const HANGOVER_FRAMES: usize = 62;
/// ~0.5 s kept to replay when sound resumes.
pub const PREROLL_FRAMES: usize = 12;

impl Default for SilenceGate {
    fn default() -> Self {
        Self::new()
    }
}

impl SilenceGate {
    pub fn new() -> Self {
        Self {
            quiet_frames: 0,
            preroll: VecDeque::with_capacity(PREROLL_FRAMES),
        }
    }

    /// Frames to send now (possibly none, or several when replaying pre-roll).
    pub fn process(&mut self, frame: Vec<u8>, levels: [f32; 2]) -> Vec<Vec<u8>> {
        let sound = levels.iter().any(|&l| l >= SOUND_LEVEL);
        if sound {
            self.quiet_frames = 0;
            let mut out: Vec<Vec<u8>> = self.preroll.drain(..).collect();
            out.push(frame);
            return out;
        }
        self.quiet_frames = self.quiet_frames.saturating_add(1);
        if self.quiet_frames <= HANGOVER_FRAMES {
            return vec![frame];
        }
        if self.preroll.len() == PREROLL_FRAMES {
            self.preroll.pop_front();
        }
        self.preroll.push_back(frame);
        Vec::new()
    }

    pub fn is_holding(&self) -> bool {
        self.quiet_frames > HANGOVER_FRAMES
    }
}

/// Little-endian bytes for the wire.
pub fn to_le_bytes(pcm: &[i16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pcm.len() * 2);
    for s in pcm {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interleaves_sources_into_their_channels() {
        let mut m = Mixer::new();
        m.push(Source::Them, &vec![100; FRAME_SAMPLES]);
        m.push(Source::You, &vec![-200; FRAME_SAMPLES]);
        let f = m.tick();
        assert_eq!(f.pcm.len(), FRAME_SAMPLES * 2);
        assert!(f.pcm.chunks(2).all(|p| p == [100, -200]));
        assert!(f.levels[0] > 0.0 && f.levels[1] > 0.0);
    }

    #[test]
    fn silent_source_yields_zeros_without_blocking_other() {
        let mut m = Mixer::new();
        m.push(Source::You, &vec![7; FRAME_SAMPLES]);
        let f = m.tick();
        assert!(f.pcm.chunks(2).all(|p| p == [0, 7]));
        assert_eq!(f.levels[0], 0.0);
    }

    #[test]
    fn waits_for_a_full_frame_before_priming() {
        let mut m = Mixer::new();
        m.push(Source::Them, &vec![5; FRAME_SAMPLES / 2]);
        assert!(m.tick().pcm.iter().all(|&s| s == 0));
        m.push(Source::Them, &vec![5; FRAME_SAMPLES / 2]);
        let f = m.tick();
        assert!(f.pcm.chunks(2).all(|p| p[0] == 5));
    }

    #[test]
    fn underrun_pads_with_silence_and_keeps_order() {
        let mut m = Mixer::new();
        m.push(Source::Them, &vec![1; FRAME_SAMPLES]);
        m.tick();
        m.push(Source::Them, &[2; 10]);
        let f = m.tick();
        assert_eq!(f.pcm[0], 2);
        assert_eq!(f.pcm[18], 2);
        assert_eq!(f.pcm[20], 0);
    }

    #[test]
    fn trims_backlog_to_bound_latency() {
        let mut m = Mixer::new();
        m.push(Source::Them, &vec![3; FRAME_SAMPLES * 20]);
        assert!(m.lanes[0].queue.len() <= MAX_BACKLOG_FRAMES * FRAME_SAMPLES);
    }

    #[test]
    fn muting_discards_audio() {
        let mut m = Mixer::new();
        m.set_muted(Source::You, true);
        m.push(Source::You, &vec![9; FRAME_SAMPLES]);
        assert!(m.tick().pcm.iter().all(|&s| s == 0));
    }

    #[test]
    fn silence_gate_sends_speech_and_trailing_pause_then_holds_back() {
        let mut g = SilenceGate::new();
        assert_eq!(g.process(vec![1], [0.05, 0.0]).len(), 1, "speech is sent");
        for _ in 0..HANGOVER_FRAMES {
            assert_eq!(g.process(vec![0], [0.0, 0.0]).len(), 1, "pause after speech is still sent");
        }
        assert!(g.process(vec![0], [0.0, 0.0]).is_empty(), "long silence is held back");
        assert!(g.is_holding());
    }

    #[test]
    fn silence_gate_replays_preroll_when_sound_resumes() {
        let mut g = SilenceGate::new();
        for _ in 0..(HANGOVER_FRAMES + 40) {
            g.process(vec![0], [0.0, 0.0]);
        }
        let out = g.process(vec![9], [0.0, 0.2]);
        assert_eq!(out.len(), PREROLL_FRAMES + 1, "last ~0.5 s replayed, then the new frame");
        assert_eq!(out.last().unwrap(), &vec![9]);
        assert!(!g.is_holding());
    }

    #[test]
    fn le_bytes() {
        assert_eq!(to_le_bytes(&[1, -1]), vec![1, 0, 0xff, 0xff]);
    }
}
