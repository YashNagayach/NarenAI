//! Claude Messages API client (raw HTTP + SSE; there is no official Rust SDK).
//!
//! Latency choices:
//! - Streaming, so the first words render as soon as they exist.
//! - The stable system prompt + the user's context sit in a cached prefix, and
//!   the cache is pre-warmed when a session starts (`max_tokens: 0`), so the
//!   first live answer doesn't pay a cold prefill.
//! - Low effort for live answers; one shared HTTP/2 connection pool.

use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde_json::{json, Value};

pub const API_URL: &str = "https://api.anthropic.com/v1/messages";
pub const API_VERSION: &str = "2026-10-21";
pub const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// Default Claude model when Anthropic is the chosen provider.
pub const CLAUDE_DEFAULT: &str = "claude-opus-5-5";
/// App-wide default: OpenAI's fast model.
pub const DEFAULT_MODEL: &str = crate::openai::DEFAULT_MODEL;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProvider {
    OpenAi,
    Anthropic,
}

impl AiProvider {
    pub fn for_model(model: &str) -> Self {
        if model.starts_with("claude") {
            AiProvider::Anthropic
        } else {
            AiProvider::OpenAi
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            AiProvider::OpenAi => "OpenAI",
            AiProvider::Anthropic => "Anthropic",
        }
    }
}

pub struct ModelInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub provider: AiProvider,
}

/// Models offered in Settings, fastest-first within each provider.
pub const MODELS: &[ModelInfo] = &[
    ModelInfo { id: "gpt-6.1-terra", label: "GPT-6.1 Terra — fast, recommended for live calls", provider: AiProvider::OpenAi },
    ModelInfo { id: "gpt-6-luna", label: "GPT-6 Luna — fastest, lowest cost", provider: AiProvider::OpenAi },
    ModelInfo { id: "gpt-6.2-sol", label: "GPT-6.2 Sol — smarter, a little slower", provider: AiProvider::OpenAi },
    ModelInfo { id: "gpt-6.2-astra", label: "GPT-6.2 Astra — most capable, slowest", provider: AiProvider::OpenAi },
    ModelInfo { id: "claude-opus-5-5", label: "Claude Opus 5.5 — best answers", provider: AiProvider::Anthropic },
    ModelInfo { id: "claude-sonnet-5-5", label: "Claude Sonnet 5.5 — balanced", provider: AiProvider::Anthropic },
    ModelInfo { id: "claude-haiku-5-5", label: "Claude Haiku 5.5 — fastest, lowest cost", provider: AiProvider::Anthropic },
];

/// One client for whichever provider the chosen model belongs to.
pub enum Answerer {
    Claude(Claude),
    OpenAi(crate::openai::OpenAi),
}

impl Answerer {
    pub fn new(http: reqwest::Client, model: &str, key: String) -> Self {
        match AiProvider::for_model(model) {
            AiProvider::Anthropic => Answerer::Claude(Claude::new(http, key)),
            AiProvider::OpenAi => Answerer::OpenAi(crate::openai::OpenAi::new(http, key)),
        }
    }

    /// `live` = a during-call answer (lowest latency); false = notes.
    pub async fn stream<F>(&self, opts: &RequestOptions, prompt: &Prompt, live: bool, on_text: F) -> Result<Outcome, LlmError>
    where
        F: FnMut(&str) + Send,
    {
        match self {
            Answerer::Claude(c) => c.stream(opts, prompt, on_text).await,
            Answerer::OpenAi(o) => o.stream(opts, prompt, live, on_text).await,
        }
    }

    /// Warm the connection and the cached prefix before the first question.
    pub async fn prewarm(&self, opts: &RequestOptions, prompt: &Prompt) {
        match self {
            Answerer::Claude(c) => c.prewarm(opts, prompt).await,
            Answerer::OpenAi(o) => o.prewarm(opts, prompt).await,
        }
    }

    /// Non-streaming convenience: the whole reply as text.
    pub async fn complete(&self, opts: &RequestOptions, prompt: &Prompt, live: bool) -> Result<String, LlmError> {
        self.stream(opts, prompt, live, |_| {}).await.map(|o| o.text)
    }
}

/// Server-side refusal fallbacks are available on these models.
fn supports_fallbacks(model: &str) -> bool {
    matches!(
        model,
        "claude-opus-5-5" | "claude-opus-5" | "claude-sonnet-5-5" | "claude-fable-5-2" | "claude-fable-5-1"
    )
}

/// Fast mode is offered on Opus 5.5 (premium pricing; opt-in "Turbo").
fn supports_fast_mode(model: &str) -> bool {
    model == "claude-opus-5-5"
}

#[derive(Clone, Debug)]
pub struct RequestOptions {
    pub model: String,
    pub effort: &'static str,
    pub turbo: bool,
    pub max_tokens: u32,
}

/// Inputs that vary per request (after the cached prefix).
pub struct Prompt {
    /// Stable instructions (first system block).
    pub system: String,
    /// The user's own context; ends the cached prefix.
    pub context: String,
    /// The user turn: transcript + task.
    pub user_text: String,
    /// Optional JPEG screenshot, base64.
    pub image_b64: Option<String>,
}

pub fn build_body(opts: &RequestOptions, prompt: &Prompt, stream: bool) -> Value {
    let mut content: Vec<Value> = Vec::new();
    if let Some(img) = &prompt.image_b64 {
        content.push(json!({
            "type": "image",
            "source": {"type": "base64", "media_type": "image/jpeg", "data": img}
        }));
    }
    content.push(json!({"type": "text", "text": prompt.user_text}));

    // The caller supplies the full stable block (style, resume, notes).
    let context = if prompt.context.trim().is_empty() {
        "The user has not added any personal context.".to_string()
    } else {
        prompt.context.trim().to_string()
    };

    let mut body = json!({
        "model": opts.model,
        "max_tokens": opts.max_tokens,
        "output_config": {"effort": opts.effort},
        "system": [
            {"type": "text", "text": prompt.system},
            {"type": "text", "text": context, "cache_control": {"type": "ephemeral"}}
        ],
        "messages": [{"role": "user", "content": content}]
    });
    if stream {
        body["stream"] = json!(true);
    }
    if supports_fallbacks(&opts.model) {
        body["fallbacks"] = json!("default");
    }
    if opts.turbo && supports_fast_mode(&opts.model) {
        body["speed"] = json!("fast");
    }
    body
}

#[derive(Debug, Clone, PartialEq)]
pub struct SseEvent {
    pub event: String,
    pub data: String,
}

/// Incremental Server-Sent Events parser.
#[derive(Default)]
pub struct SseParser {
    buf: String,
}

impl SseParser {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<SseEvent> {
        self.buf.push_str(&String::from_utf8_lossy(chunk));
        // Normalise CRLF so the blank-line separator is always "\n\n".
        if self.buf.contains('\r') {
            self.buf = self.buf.replace("\r\n", "\n");
        }
        let mut out = Vec::new();
        while let Some(idx) = self.buf.find("\n\n") {
            let block: String = self.buf.drain(..idx + 2).collect();
            let mut event = String::from("message");
            let mut data = String::new();
            for line in block.lines() {
                if let Some(v) = line.strip_prefix("event:") {
                    event = v.trim().to_string();
                } else if let Some(v) = line.strip_prefix("data:") {
                    if !data.is_empty() {
                        data.push('\n');
                    }
                    data.push_str(v.trim_start());
                }
            }
            if !data.is_empty() {
                out.push(SseEvent { event, data });
            }
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub text: String,
    pub stop_reason: Option<String>,
    pub ttft: Option<Duration>,
    pub total: Duration,
    pub cache_read_tokens: u64,
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum LlmError {
    #[error("{0}")]
    Auth(String),
    #[error("{0}")]
    RateLimited(String),
    #[error("{0}")]
    Overloaded(String),
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    Network(String),
    #[error("The AI declined to answer this one.")]
    Refused,
}

impl LlmError {
    fn retryable(&self) -> bool {
        matches!(self, LlmError::RateLimited(_) | LlmError::Overloaded(_) | LlmError::Network(_))
    }
}

#[derive(Clone)]
pub struct Claude {
    http: reqwest::Client,
    api_key: String,
    url: String,
}

impl Claude {
    pub fn new(http: reqwest::Client, api_key: String) -> Self {
        Self {
            http,
            api_key,
            url: API_URL.to_string(),
        }
    }

    /// Point at a different endpoint (tests, proxies).
    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = url.into();
        self
    }

    fn request(&self, body: &Value) -> reqwest::RequestBuilder {
        let mut req = self
            .http
            .post(&self.url)
            .header("x-api-key", self.api_key.trim())
            .header("anthropic-version", API_VERSION)
            .header("content-type", "application/json");
        if body.get("fallbacks").is_some() {
            req = req.header("anthropic-beta", FALLBACK_BETA);
        }
        req.json(body)
    }

    /// Write the cached prefix ahead of the first real question.
    pub async fn prewarm(&self, opts: &RequestOptions, prompt: &Prompt) {
        let mut body = build_body(opts, prompt, false);
        body["max_tokens"] = json!(0);
        match self.request(&body).send().await {
            Ok(r) if r.status().is_success() => log::info!("prompt cache pre-warmed"),
            Ok(r) => log::warn!("pre-warm returned HTTP {}", r.status()),
            Err(e) => log::warn!("pre-warm failed: {e}"),
        }
    }

    /// Stream a reply; `on_text` receives text deltas as they arrive.
    /// Retries once on transient errors that happen before any text.
    pub async fn stream<F>(&self, opts: &RequestOptions, prompt: &Prompt, mut on_text: F) -> Result<Outcome, LlmError>
    where
        F: FnMut(&str) + Send,
    {
        let body = build_body(opts, prompt, true);
        let mut last_err = None;
        for attempt in 0..2 {
            match self.stream_once(&body, &mut on_text).await {
                Ok(o) => return Ok(o),
                Err((e, emitted)) => {
                    if emitted || !e.retryable() || attempt == 1 {
                        return Err(e);
                    }
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    last_err = Some(e);
                }
            }
        }
        Err(last_err.unwrap_or_else(|| LlmError::Network("Unknown error".into())))
    }

    /// Returns (error, whether any text was already emitted).
    async fn stream_once<F>(&self, body: &Value, on_text: &mut F) -> Result<Outcome, (LlmError, bool)>
    where
        F: FnMut(&str) + Send,
    {
        let started = Instant::now();
        let resp = self
            .request(body)
            .send()
            .await
            .map_err(|e| (LlmError::Network(format!("Can't reach Claude: {}", short(&e.to_string()))), false))?;

        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err((map_http_error(status.as_u16(), &text), false));
        }

        let mut parser = SseParser::default();
        let mut stream = resp.bytes_stream();
        let mut text = String::new();
        let mut ttft = None;
        let mut stop_reason = None;
        let mut cache_read_tokens = 0;

        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| (LlmError::Network(short(&e.to_string())), !text.is_empty()))?;
            for ev in parser.push(&chunk) {
                let Ok(v) = serde_json::from_str::<Value>(&ev.data) else { continue };
                match v["type"].as_str().unwrap_or_default() {
                    "message_start" => {
                        cache_read_tokens = v["message"]["usage"]["cache_read_input_tokens"].as_u64().unwrap_or(0);
                    }
                    "content_block_delta" => {
                        if v["delta"]["type"] == "text_delta" {
                            if let Some(t) = v["delta"]["text"].as_str() {
                                if ttft.is_none() {
                                    ttft = Some(started.elapsed());
                                }
                                text.push_str(t);
                                on_text(t);
                            }
                        }
                    }
                    "message_delta" => {
                        if let Some(r) = v["delta"]["stop_reason"].as_str() {
                            stop_reason = Some(r.to_string());
                        }
                    }
                    "error" => {
                        let kind = v["error"]["type"].as_str().unwrap_or("error");
                        let msg = v["error"]["message"].as_str().unwrap_or("Claude returned an error");
                        let err = match kind {
                            "overloaded_error" => LlmError::Overloaded("Claude is busy right now. Try again in a moment.".into()),
                            "rate_limit_error" => LlmError::RateLimited("Rate limit reached. Try again in a moment.".into()),
                            _ => LlmError::BadRequest(short(msg)),
                        };
                        return Err((err, !text.is_empty()));
                    }
                    _ => {}
                }
            }
        }

        if stop_reason.as_deref() == Some("refusal") && text.trim().is_empty() {
            return Err((LlmError::Refused, false));
        }
        Ok(Outcome {
            text,
            stop_reason,
            ttft,
            total: started.elapsed(),
            cache_read_tokens,
        })
    }
}

fn short(s: &str) -> String {
    let s = s.trim();
    if s.chars().count() > 200 {
        format!("{}…", s.chars().take(200).collect::<String>())
    } else {
        s.to_string()
    }
}

pub fn map_http_error(status: u16, body: &str) -> LlmError {
    let api_msg = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(short))
        .unwrap_or_default();
    match status {
        401 | 403 => LlmError::Auth("Claude rejected your API key. Update it in Settings.".into()),
        429 => LlmError::RateLimited("Rate limit reached. Try again in a moment.".into()),
        500..=599 => LlmError::Overloaded("Claude is busy right now. Try again in a moment.".into()),
        _ => LlmError::BadRequest(if api_msg.is_empty() {
            format!("Claude returned HTTP {status}.")
        } else {
            api_msg
        }),
    }
}

/// Cheap key check: list one model.
pub async fn validate_key(http: &reqwest::Client, key: &str) -> Result<(), String> {
    let resp = http
        .get("https://api.anthropic.com/v1/models?limit=1")
        .header("x-api-key", key.trim())
        .header("anthropic-version", API_VERSION)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("Can't reach Anthropic: {}", short(&e.to_string())))?;
    match resp.status().as_u16() {
        200 => Ok(()),
        401 | 403 => Err("That key wasn't accepted. Copy it again from console.anthropic.com.".into()),
        s => Err(format!("Anthropic returned HTTP {s}. Try again.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(model: &str, turbo: bool) -> RequestOptions {
        RequestOptions {
            model: model.into(),
            effort: "low",
            turbo,
            max_tokens: 16000,
        }
    }

    fn prompt() -> Prompt {
        Prompt {
            system: "sys".into(),
            context: "I am a PM".into(),
            user_text: "question".into(),
            image_b64: None,
        }
    }

    #[test]
    fn body_caches_context_and_streams() {
        let b = build_body(&opts(CLAUDE_DEFAULT, false), &prompt(), true);
        assert_eq!(b["model"], "claude-opus-5-5");
        assert_eq!(b["stream"], true);
        assert_eq!(b["output_config"]["effort"], "low");
        assert_eq!(b["system"][1]["cache_control"]["type"], "ephemeral");
        assert!(b["system"][1]["text"].as_str().unwrap().contains("I am a PM"));
        assert_eq!(b["fallbacks"], "default");
        assert!(b.get("speed").is_none());
        assert!(b.get("thinking").is_none(), "Opus 5.5 runs adaptive thinking by default");
        assert!(b.get("temperature").is_none());
    }

    #[test]
    fn turbo_only_on_supported_model_and_no_fallbacks_on_haiku() {
        assert_eq!(build_body(&opts("claude-opus-5-5", true), &prompt(), true)["speed"], "fast");
        let h = build_body(&opts("claude-haiku-5-5", true), &prompt(), true);
        assert!(h.get("speed").is_none());
        assert!(h.get("fallbacks").is_none());
    }

    #[test]
    fn image_comes_before_text() {
        let mut p = prompt();
        p.image_b64 = Some("AAAA".into());
        let b = build_body(&opts(CLAUDE_DEFAULT, false), &p, true);
        assert_eq!(b["messages"][0]["content"][0]["type"], "image");
        assert_eq!(b["messages"][0]["content"][1]["type"], "text");
    }

    #[test]
    fn sse_parser_handles_split_chunks_and_crlf() {
        let mut p = SseParser::default();
        let mut evs = p.push(b"event: content_block_delta\r\ndata: {\"a\":");
        assert!(evs.is_empty());
        evs = p.push(b"1}\r\n\r\nevent: ping\ndata: {}\n\n");
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0].event, "content_block_delta");
        assert_eq!(evs[0].data, "{\"a\":1}");
        assert_eq!(evs[1].event, "ping");
    }

    #[test]
    fn maps_http_errors() {
        assert!(matches!(map_http_error(401, ""), LlmError::Auth(_)));
        assert!(matches!(map_http_error(529, ""), LlmError::Overloaded(_)));
        match map_http_error(400, r#"{"type":"error","error":{"type":"invalid_request_error","message":"bad model"}}"#) {
            LlmError::BadRequest(m) => assert_eq!(m, "bad model"),
            other => panic!("{other:?}"),
        }
    }
}
