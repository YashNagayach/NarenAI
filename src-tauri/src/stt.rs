//! Streaming speech-to-text over Deepgram's live WebSocket API.
//!
//! Both sides are sent as one two-channel stream (`multichannel=true`), so
//! speaker attribution is exact and needs no diarization model.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message;

use crate::audio::resample::TARGET_RATE;

#[derive(Debug, Clone, PartialEq)]
pub enum SttEvent {
    Transcript {
        channel: usize,
        text: String,
        is_final: bool,
        speech_final: bool,
        start: f64,
    },
    UtteranceEnd {
        channel: usize,
    },
}

#[derive(Debug, Clone)]
pub enum SttStatus {
    Connected,
    Reconnecting(String),
    Failed(String),
}

pub struct SttConfig {
    pub api_key: String,
    /// BCP-47 code, or "multi" for automatic multilingual.
    pub language: String,
    /// Names and jargon to bias recognition toward.
    pub key_terms: Vec<String>,
    /// Streaming endpoint; `DEEPGRAM_URL` in production.
    pub endpoint: String,
    /// Opt out of Deepgram's Model Improvement Program, so call audio isn't
    /// kept to train its models (Deepgram may charge a higher rate).
    pub opt_out_of_training: bool,
}

pub const DEEPGRAM_URL: &str = "wss://api.deepgram.com/v1/listen";

pub fn build_url(cfg: &SttConfig) -> String {
    let mut url = url::Url::parse(&cfg.endpoint).unwrap_or_else(|_| url::Url::parse(DEEPGRAM_URL).expect("static url"));
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("model", "nova-3")
            .append_pair("encoding", "linear16")
            .append_pair("sample_rate", &TARGET_RATE.to_string())
            .append_pair("channels", "2")
            .append_pair("multichannel", "true")
            .append_pair("interim_results", "true")
            .append_pair("smart_format", "true")
            .append_pair("punctuate", "true")
            // 500 ms of silence ends a question: long enough that a brief
            // mid-sentence pause doesn't split it, short enough to feel instant.
            // UtteranceEnd is the backstop when background noise defeats it.
            .append_pair("endpointing", "500")
            .append_pair("utterance_end_ms", "1000")
            .append_pair("vad_events", "true")
            .append_pair(
                "language",
                if cfg.language.trim().is_empty() {
                    "en"
                } else {
                    cfg.language.trim()
                },
            );
        if cfg.opt_out_of_training {
            q.append_pair("mip_opt_out", "true");
        }
        for term in cfg.key_terms.iter().take(50) {
            let term = term.trim();
            if !term.is_empty() {
                q.append_pair("keyterm", term);
            }
        }
    }
    url.to_string()
}

#[derive(Deserialize)]
struct Raw {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    channel_index: Vec<usize>,
    #[serde(default)]
    channel: Option<serde_json::Value>,
    #[serde(default)]
    is_final: bool,
    #[serde(default)]
    speech_final: bool,
    #[serde(default)]
    start: f64,
}

/// Parse one server message. Unknown or irrelevant messages yield `None`.
pub fn parse_message(text: &str) -> Option<SttEvent> {
    let raw: Raw = serde_json::from_str(text).ok()?;
    match raw.kind.as_str() {
        "Results" => {
            let channel = *raw.channel_index.first()?;
            let transcript = raw
                .channel?
                .get("alternatives")?
                .get(0)?
                .get("transcript")?
                .as_str()?
                .to_string();
            Some(SttEvent::Transcript {
                channel,
                text: transcript,
                is_final: raw.is_final,
                speech_final: raw.speech_final,
                start: raw.start,
            })
        }
        "UtteranceEnd" => {
            // Here `channel` is an array like [0, 2].
            let channel = raw
                .channel?
                .as_array()?
                .first()?
                .as_u64()? as usize;
            Some(SttEvent::UtteranceEnd { channel })
        }
        _ => None,
    }
}

/// Run the STT connection until the audio sender is dropped.
/// Reconnects automatically with backoff, replaying the most recent audio so
/// nothing said during a brief network blip is lost.
pub async fn run(
    cfg: SttConfig,
    mut audio_rx: mpsc::Receiver<Vec<u8>>,
    events: mpsc::UnboundedSender<SttEvent>,
    status: mpsc::UnboundedSender<SttStatus>,
) {
    const REPLAY_FRAMES: usize = 50; // ~2 s at 40 ms frames
    let mut replay: std::collections::VecDeque<Vec<u8>> = std::collections::VecDeque::new();
    let mut attempt: u32 = 0;
    let url = build_url(&cfg);

    loop {
        let mut request = match url.as_str().into_client_request() {
            Ok(r) => r,
            Err(e) => {
                let _ = status.send(SttStatus::Failed(e.to_string()));
                return;
            }
        };
        let auth = match HeaderValue::from_str(&format!("Token {}", cfg.api_key.trim())) {
            Ok(v) => v,
            Err(_) => {
                let _ = status.send(SttStatus::Failed("Your Deepgram key has invalid characters.".into()));
                return;
            }
        };
        request.headers_mut().insert("Authorization", auth);

        let ws = match tokio_tungstenite::connect_async(request).await {
            Ok((ws, _)) => ws,
            Err(e) => {
                let msg = describe_connect_error(&e);
                if msg.fatal {
                    let _ = status.send(SttStatus::Failed(msg.text));
                    return;
                }
                attempt += 1;
                if attempt > 8 {
                    let _ = status.send(SttStatus::Failed(msg.text));
                    return;
                }
                let _ = status.send(SttStatus::Reconnecting(msg.text));
                if !sleep_draining(backoff(attempt), &mut audio_rx, &mut replay, REPLAY_FRAMES).await {
                    return;
                }
                continue;
            }
        };

        attempt = 0;
        let _ = status.send(SttStatus::Connected);
        let (mut sink, mut stream) = ws.split();

        // Replay audio buffered while disconnected.
        let mut ok = true;
        while let Some(frame) = replay.pop_front() {
            if sink.send(Message::Binary(frame.into())).await.is_err() {
                ok = false;
                break;
            }
        }

        let mut keepalive = tokio::time::interval(Duration::from_secs(5));
        keepalive.tick().await;
        let mut audio_closed = false;

        while ok {
            tokio::select! {
                frame = audio_rx.recv(), if !audio_closed => {
                    match frame {
                        Some(frame) => {
                            if replay.len() == REPLAY_FRAMES { replay.pop_front(); }
                            replay.push_back(frame.clone());
                            if sink.send(Message::Binary(frame.into())).await.is_err() { ok = false; }
                        }
                        None => {
                            // Session ended: flush and close politely.
                            audio_closed = true;
                            let _ = sink.send(Message::Text(r#"{"type":"CloseStream"}"#.into())).await;
                        }
                    }
                }
                msg = stream.next() => {
                    match msg {
                        Some(Ok(Message::Text(t))) => {
                            // Delivered transcripts no longer need replaying.
                            if let Some(ev) = parse_message(&t) {
                                if matches!(ev, SttEvent::Transcript { is_final: true, .. }) {
                                    replay.clear();
                                }
                                let _ = events.send(ev);
                            }
                        }
                        Some(Ok(Message::Close(_))) | None => {
                            if audio_closed { return; }
                            ok = false;
                        }
                        Some(Ok(_)) => {}
                        Some(Err(_)) => {
                            if audio_closed { return; }
                            ok = false;
                        }
                    }
                }
                _ = keepalive.tick() => {
                    let _ = sink.send(Message::Text(r#"{"type":"KeepAlive"}"#.into())).await;
                }
            }
        }

        if audio_closed {
            return;
        }
        let _ = status.send(SttStatus::Reconnecting("Connection dropped".into()));
    }
}

/// Cheap key check against Deepgram's REST API.
pub async fn validate_key(http: &reqwest::Client, key: &str) -> Result<(), String> {
    let resp = http
        .get("https://api.deepgram.com/v1/projects")
        .header("Authorization", format!("Token {}", key.trim()))
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("Can't reach Deepgram: {e}"))?;
    match resp.status().as_u16() {
        200 => Ok(()),
        401 | 403 => Err("That key wasn't accepted. Copy it again from console.deepgram.com.".into()),
        s => Err(format!("Deepgram returned HTTP {s}. Try again.")),
    }
}

fn backoff(attempt: u32) -> Duration {
    Duration::from_millis((250u64 << attempt.min(5)).min(5_000))
}

/// Sleep while still draining audio into the replay buffer.
/// Returns false if the session ended meanwhile.
async fn sleep_draining(
    dur: Duration,
    rx: &mut mpsc::Receiver<Vec<u8>>,
    replay: &mut std::collections::VecDeque<Vec<u8>>,
    cap: usize,
) -> bool {
    let deadline = tokio::time::sleep(dur);
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline => return true,
            f = rx.recv() => match f {
                Some(f) => {
                    if replay.len() == cap { replay.pop_front(); }
                    replay.push_back(f);
                }
                None => return false,
            }
        }
    }
}

struct ConnectMsg {
    text: String,
    fatal: bool,
}

fn describe_connect_error(e: &tokio_tungstenite::tungstenite::Error) -> ConnectMsg {
    use tokio_tungstenite::tungstenite::Error as E;
    match e {
        E::Http(resp) => {
            let code = resp.status().as_u16();
            match code {
                401 | 403 => ConnectMsg {
                    text: "Deepgram rejected your API key. Update it in Settings.".into(),
                    fatal: true,
                },
                402 => ConnectMsg {
                    text: "Your Deepgram account is out of credit.".into(),
                    fatal: true,
                },
                400 => ConnectMsg {
                    text: "Deepgram rejected the request (check the language setting).".into(),
                    fatal: true,
                },
                _ => ConnectMsg {
                    text: format!("Deepgram is unavailable (HTTP {code})."),
                    fatal: false,
                },
            }
        }
        other => ConnectMsg {
            text: format!("Can't reach Deepgram: {other}"),
            fatal: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_contains_multichannel_and_terms() {
        let url = build_url(&SttConfig {
            api_key: "k".into(),
            language: "en".into(),
            key_terms: vec!["Kubernetes".into(), "Acme Corp".into()],
            endpoint: DEEPGRAM_URL.into(),
            opt_out_of_training: true,
        });
        assert!(url.contains("mip_opt_out=true"));
        assert!(url.starts_with("wss://api.deepgram.com/v1/listen?"));
        assert!(url.contains("channels=2"));
        assert!(url.contains("multichannel=true"));
        assert!(url.contains("sample_rate=16000"));
        assert!(url.contains("keyterm=Kubernetes"));
        assert!(url.contains("keyterm=Acme+Corp"));
        assert!(url.contains("model=nova-3"));
        let shared = build_url(&SttConfig {
            api_key: "k".into(),
            language: "hi".into(),
            key_terms: vec![],
            endpoint: DEEPGRAM_URL.into(),
            opt_out_of_training: false,
        });
        assert!(!shared.contains("mip_opt_out"));
        assert!(shared.contains("language=hi"));
    }

    #[test]
    fn parses_results() {
        let msg = r#"{"type":"Results","channel_index":[1,2],"duration":1.0,"start":3.5,
            "is_final":true,"speech_final":true,
            "channel":{"alternatives":[{"transcript":"hello there","confidence":0.98}]}}"#;
        assert_eq!(
            parse_message(msg),
            Some(SttEvent::Transcript {
                channel: 1,
                text: "hello there".into(),
                is_final: true,
                speech_final: true,
                start: 3.5
            })
        );
    }

    #[test]
    fn parses_utterance_end_and_ignores_others() {
        assert_eq!(
            parse_message(r#"{"type":"UtteranceEnd","channel":[0,2],"last_word_end":2.1}"#),
            Some(SttEvent::UtteranceEnd { channel: 0 })
        );
        assert_eq!(parse_message(r#"{"type":"Metadata","request_id":"x"}"#), None);
        assert_eq!(parse_message(r#"{"type":"SpeechStarted","channel":[0,2]}"#), None);
        assert_eq!(parse_message("not json"), None);
    }

    #[test]
    fn backoff_is_capped() {
        assert_eq!(backoff(1), Duration::from_millis(500));
        assert_eq!(backoff(20), Duration::from_millis(5_000));
    }
}
