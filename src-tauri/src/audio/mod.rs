//! Audio capture: system output ("them") and microphone ("you").
//!
//! Both streams are captured natively with cpal, converted to 16 kHz mono PCM
//! inside the device callback and handed to the mixer over a bounded,
//! lock-free channel. Audio never crosses into the webview.
//!
//! System audio uses cpal's loopback support: an input stream built on the
//! default *output* device records what is playing (WASAPI loopback on
//! Windows, a Core Audio process tap on macOS 14.6+).

pub mod mixer;
pub mod resample;

use std::sync::mpsc;
use std::thread::JoinHandle;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use crossbeam_channel::Sender;

use resample::{downmix_into, Resampler};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Source {
    /// The other side of the call (system audio). Channel 0.
    Them = 0,
    /// The user's microphone. Channel 1.
    You = 1,
}

pub struct Chunk {
    pub source: Source,
    pub samples: Vec<i16>,
}

/// What actually started, so the UI can explain any missing source.
#[derive(Debug, Clone)]
pub struct CaptureReport {
    pub system: Result<String, String>,
    pub mic: Result<String, String>,
}

pub struct CaptureHandle {
    stop: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl CaptureHandle {
    pub fn stop(&mut self) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for CaptureHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Start both captures on a dedicated thread that owns the cpal streams
/// (streams are not `Send` on every backend).
pub fn start(tx: Sender<Chunk>) -> (CaptureHandle, CaptureReport) {
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let (report_tx, report_rx) = mpsc::channel::<CaptureReport>();

    let thread = std::thread::Builder::new()
        .name("narenai-audio".into())
        .spawn(move || {
            let host = cpal::default_host();

            let system = host
                .default_output_device()
                .ok_or_else(|| "No audio output device found".to_string())
                .and_then(|d| open(&d, Source::Them, true, tx.clone()).map(|s| (device_name(&d), s)));
            let mic = host
                .default_input_device()
                .ok_or_else(|| "No microphone found".to_string())
                .and_then(|d| open(&d, Source::You, false, tx.clone()).map(|s| (device_name(&d), s)));

            let report = CaptureReport {
                system: system.as_ref().map(|(n, _)| n.clone()).map_err(Clone::clone),
                mic: mic.as_ref().map(|(n, _)| n.clone()).map_err(Clone::clone),
            };
            let _ = report_tx.send(report);

            // Keep the streams alive until asked to stop.
            let _streams = (system.ok(), mic.ok());
            let _ = stop_rx.recv();
        })
        .expect("spawn audio thread");

    let report = report_rx.recv().unwrap_or(CaptureReport {
        system: Err("Audio thread failed to start".into()),
        mic: Err("Audio thread failed to start".into()),
    });

    (
        CaptureHandle {
            stop: Some(stop_tx),
            thread: Some(thread),
        },
        report,
    )
}

fn device_name(d: &cpal::Device) -> String {
    d.description()
        .map(|desc| desc.to_string())
        .unwrap_or_else(|_| "Default device".into())
}

fn open(
    device: &cpal::Device,
    source: Source,
    loopback: bool,
    tx: Sender<Chunk>,
) -> Result<cpal::Stream, String> {
    let supported = if loopback {
        device.default_output_config()
    } else {
        device.default_input_config()
    }
    .map_err(|e| friendly(source, &e.to_string()))?;

    let channels = supported.channels() as usize;
    let rate = supported.sample_rate();
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();

    let stream = match format {
        SampleFormat::F32 => build::<f32>(device, config, channels, rate, source, tx),
        SampleFormat::I16 => build::<i16>(device, config, channels, rate, source, tx),
        SampleFormat::I32 => build::<i32>(device, config, channels, rate, source, tx),
        SampleFormat::U16 => build::<u16>(device, config, channels, rate, source, tx),
        SampleFormat::I8 => build::<i8>(device, config, channels, rate, source, tx),
        SampleFormat::U8 => build::<u8>(device, config, channels, rate, source, tx),
        other => Err(format!("Unsupported sample format {other:?}")),
    }
    .map_err(|e| friendly(source, &e))?;

    stream
        .play()
        .map_err(|e| friendly(source, &e.to_string()))?;
    Ok(stream)
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    channels: usize,
    rate: u32,
    source: Source,
    tx: Sender<Chunk>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let mut resampler = Resampler::new(rate);
    let mut float_buf: Vec<f32> = Vec::with_capacity(8192);
    let mut mono: Vec<f32> = Vec::with_capacity(4096);

    device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], _info| {
                float_buf.clear();
                float_buf.extend(data.iter().map(|&s| f32::from_sample_(s)));
                mono.clear();
                downmix_into(&float_buf, channels, &mut mono);
                let mut out = Vec::with_capacity(mono.len() / 2 + 8);
                resampler.process(&mono, &mut out);
                if !out.is_empty() {
                    // Never block the audio thread; the mixer trims backlog anyway.
                    let _ = tx.try_send(Chunk {
                        source,
                        samples: out,
                    });
                }
            },
            move |err| log::warn!("{source:?} stream error: {err}"),
            None,
        )
        .map_err(|e| e.to_string())
}

fn friendly(source: Source, raw: &str) -> String {
    let lower = raw.to_lowercase();
    let what = match source {
        Source::Them => "meeting audio",
        Source::You => "microphone",
    };
    if lower.contains("permission") || lower.contains("denied") || lower.contains("not authorized") {
        let hint = match source {
            Source::Them if cfg!(target_os = "macos") => {
                "Allow NarenAI under System Settings → Privacy & Security → Screen & System Audio Recording."
            }
            Source::You if cfg!(target_os = "macos") => {
                "Allow NarenAI under System Settings → Privacy & Security → Microphone."
            }
            Source::You => "Allow microphone access for desktop apps in Windows Settings → Privacy → Microphone.",
            Source::Them => "Check your audio output device.",
        };
        format!("NarenAI can't hear your {what}. {hint}")
    } else {
        format!("Couldn't start {what}: {raw}")
    }
}
