//! OpenAI Chat Completions client (raw HTTP + SSE), the alternative to Claude.
//!
//! Mirrors `llm::Claude`: streaming text deltas, one retry on transient
//! errors, friendly error messages. Prompt caching is automatic on OpenAI;
//! the stable instructions + the user's context are sent as the opening
//! `developer` messages so they form the reusable cached prefix.

use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::llm::{LlmError, Outcome, Prompt, RequestOptions, SseParser};

pub const API_URL: &str = "https://api.openai.com/v1/chat/completions";
pub const DEFAULT_MODEL: &str = "gpt-6.1-terra";
const VENDOR: &str = "OpenAI";

/// Reasoning effort per model. Live answers want the lowest latency:
/// Terra and Luna accept `none`; Astra and Sol reject `none`, so use `low`.
/// `live == false` is for end-of-call notes, where quality matters more.
pub fn reasoning_effort(model: &str, live: bool) -> &'static str {
    let allows_none = model.contains("terra") || model.contains("luna");
    match (live, allows_none) {
        (true, true) => "none",
        (true, false) => "low",
        (false, _) => "medium",
    }
}

pub fn build_body(opts: &RequestOptions, prompt: &Prompt, live: bool) -> Value {
    let mut user: Vec<Value> = Vec::new();
    if let Some(img) = &prompt.image_b64 {
        user.push(json!({
            "type": "image_url",
            "image_url": {"url": format!("data:image/jpeg;base64,{img}"), "detail": "auto"}
        }));
    }
    user.push(json!({"type": "text", "text": prompt.user_text}));

    // The caller supplies the full stable block (style, resume, notes).
    let context = if prompt.context.trim().is_empty() {
        "The user has not added any personal context.".to_string()
    } else {
        prompt.context.trim().to_string()
    };

    let mut body = json!({
        "model": opts.model,
        "stream": true,
        "stream_options": {"include_usage": true},
        "max_completion_tokens": opts.max_tokens,
        "reasoning_effort": reasoning_effort(&opts.model, live),
        "prompt_cache_key": "narenai",
        // Don't keep completions on OpenAI's side for evals/distillation.
        "store": false,
        "messages": [
            {"role": "developer", "content": prompt.system},
            {"role": "developer", "content": context},
            {"role": "user", "content": user}
        ]
    });
    if opts.turbo {
        // OpenAI fast mode (priority processing): about 2x the price.
        body["service_tier"] = json!("priority");
    }
    body
}

pub fn map_http_error(status: u16, body: &str) -> LlmError {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let msg = v["error"]["message"].as_str().unwrap_or_default().trim().to_string();
    let code = v["error"]["code"].as_str().unwrap_or_default();
    match (status, code) {
        (401, _) | (403, _) => LlmError::Auth(format!("{VENDOR} rejected your API key. Update it in Settings.")),
        (429, "insufficient_quota") => LlmError::BadRequest(
            "Your OpenAI account is out of credit. Add credit at platform.openai.com → Billing.".into(),
        ),
        (429, _) => LlmError::RateLimited("Rate limit reached. Try again in a moment.".into()),
        (404, _) | (_, "model_not_found") => LlmError::BadRequest(
            "This model isn't available on your OpenAI account. Choose another model in Settings.".into(),
        ),
        (500..=599, _) => LlmError::Overloaded(format!("{VENDOR} is busy right now. Try again in a moment.")),
        _ => LlmError::BadRequest(if msg.is_empty() {
            format!("{VENDOR} returned HTTP {status}.")
        } else {
            msg
        }),
    }
}

#[derive(Clone)]
pub struct OpenAi {
    http: reqwest::Client,
    api_key: String,
    url: String,
}

impl OpenAi {
    pub fn new(http: reqwest::Client, api_key: String) -> Self {
        Self {
            http,
            api_key,
            url: API_URL.to_string(),
        }
    }

    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = url.into();
        self
    }

    /// Open the connection and write the stable prefix (style + resume) into
    /// OpenAI's prompt cache before the first question, with a tiny request.
    pub async fn prewarm(&self, opts: &RequestOptions, prompt: &Prompt) {
        let mut body = build_body(opts, prompt, true);
        if let Some(o) = body.as_object_mut() {
            o.remove("stream");
            o.remove("stream_options");
            o.insert("max_completion_tokens".into(), json!(16));
        }
        let result = self
            .http
            .post(&self.url)
            .bearer_auth(self.api_key.trim())
            .json(&body)
            .send()
            .await;
        match result {
            Ok(r) if r.status().is_success() => log::info!("OpenAI cache pre-warmed"),
            Ok(r) => log::warn!("OpenAI pre-warm returned HTTP {}", r.status()),
            Err(e) => log::warn!("OpenAI pre-warm failed: {e}"),
        }
    }

    /// Stream a reply. `live` selects the low-latency reasoning setting.
    pub async fn stream<F>(&self, opts: &RequestOptions, prompt: &Prompt, live: bool, mut on_text: F) -> Result<Outcome, LlmError>
    where
        F: FnMut(&str) + Send,
    {
        let mut body = build_body(opts, prompt, live);
        let mut dropped_effort = false;
        let mut retried = false;
        loop {
            match self.stream_once(&body, &mut on_text).await {
                Ok(o) => return Ok(o),
                Err((e, emitted)) => {
                    if emitted {
                        return Err(e);
                    }
                    // A future model may not accept our reasoning setting:
                    // fall back to the model's default instead of failing.
                    if let LlmError::BadRequest(m) = &e {
                        if !dropped_effort && m.to_lowercase().contains("reasoning") {
                            body.as_object_mut().map(|o| o.remove("reasoning_effort"));
                            dropped_effort = true;
                            continue;
                        }
                    }
                    let transient = matches!(e, LlmError::RateLimited(_) | LlmError::Overloaded(_) | LlmError::Network(_));
                    if transient && !retried {
                        retried = true;
                        tokio::time::sleep(Duration::from_millis(400)).await;
                        continue;
                    }
                    return Err(e);
                }
            }
        }
    }

    async fn stream_once<F>(&self, body: &Value, on_text: &mut F) -> Result<Outcome, (LlmError, bool)>
    where
        F: FnMut(&str) + Send,
    {
        let started = Instant::now();
        let resp = self
            .http
            .post(&self.url)
            .bearer_auth(self.api_key.trim())
            .header("content-type", "application/json")
            .json(body)
            .send()
            .await
            .map_err(|e| (LlmError::Network(format!("Can't reach {VENDOR}: {e}")), false))?;

        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err((map_http_error(status.as_u16(), &text), false));
        }

        let mut parser = SseParser::default();
        let mut stream = resp.bytes_stream();
        let mut text = String::new();
        let mut refusal = String::new();
        let mut ttft = None;
        let mut stop_reason = None;
        let mut cached = 0;

        'outer: while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| (LlmError::Network(e.to_string()), !text.is_empty()))?;
            for ev in parser.push(&chunk) {
                if ev.data.trim() == "[DONE]" {
                    break 'outer;
                }
                let Ok(v) = serde_json::from_str::<Value>(&ev.data) else { continue };
                if let Some(msg) = v["error"]["message"].as_str() {
                    return Err((LlmError::BadRequest(msg.to_string()), !text.is_empty()));
                }
                if let Some(choice) = v["choices"].get(0) {
                    if let Some(t) = choice["delta"]["content"].as_str() {
                        if !t.is_empty() {
                            if ttft.is_none() {
                                ttft = Some(started.elapsed());
                            }
                            text.push_str(t);
                            on_text(t);
                        }
                    }
                    if let Some(r) = choice["delta"]["refusal"].as_str() {
                        refusal.push_str(r);
                    }
                    if let Some(r) = choice["finish_reason"].as_str() {
                        stop_reason = Some(r.to_string());
                    }
                }
                if let Some(n) = v["usage"]["prompt_tokens_details"]["cached_tokens"].as_u64() {
                    cached = n;
                }
            }
        }

        if text.trim().is_empty() && !refusal.trim().is_empty() {
            return Err((LlmError::Refused, false));
        }
        Ok(Outcome {
            text,
            stop_reason,
            ttft,
            total: started.elapsed(),
            cache_read_tokens: cached,
        })
    }
}

/// Cheap key check: list models.
pub async fn validate_key(http: &reqwest::Client, key: &str) -> Result<(), String> {
    let resp = http
        .get("https://api.openai.com/v1/models")
        .bearer_auth(key.trim())
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("Can't reach OpenAI: {e}"))?;
    match resp.status().as_u16() {
        200 => Ok(()),
        401 | 403 => Err("That key wasn't accepted. Copy it again from platform.openai.com/api-keys.".into()),
        s => Err(format!("OpenAI returned HTTP {s}. Try again.")),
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

    fn prompt(image: bool) -> Prompt {
        Prompt {
            system: "sys".into(),
            context: "I am a PM".into(),
            user_text: "question".into(),
            image_b64: image.then(|| "AAAA".to_string()),
        }
    }

    #[test]
    fn effort_matches_model_rules() {
        assert_eq!(reasoning_effort("gpt-6.1-terra", true), "none");
        assert_eq!(reasoning_effort("gpt-6-luna", true), "none");
        assert_eq!(reasoning_effort("gpt-6.2-sol", true), "low");
        assert_eq!(reasoning_effort("gpt-6.2-astra", true), "low");
        assert_eq!(reasoning_effort("gpt-6.1-terra", false), "medium");
    }

    #[test]
    fn body_puts_stable_prefix_first_and_streams() {
        let b = build_body(&opts(DEFAULT_MODEL, false), &prompt(false), true);
        assert_eq!(b["model"], "gpt-6.1-terra");
        assert_eq!(b["stream"], true);
        assert_eq!(b["stream_options"]["include_usage"], true);
        assert_eq!(b["max_completion_tokens"], 16000);
        assert_eq!(b["reasoning_effort"], "none");
        assert_eq!(b["messages"][0]["role"], "developer");
        assert_eq!(b["messages"][0]["content"], "sys");
        assert!(b["messages"][1]["content"].as_str().unwrap().contains("I am a PM"));
        assert_eq!(b["messages"][2]["role"], "user");
        assert!(b.get("max_tokens").is_none(), "deprecated");
        assert!(b.get("temperature").is_none());
        assert!(b.get("service_tier").is_none());
        assert_eq!(b["store"], false);
    }

    #[test]
    fn image_and_turbo() {
        let b = build_body(&opts("gpt-6.2-sol", true), &prompt(true), true);
        let first = &b["messages"][2]["content"][0];
        assert_eq!(first["type"], "image_url");
        assert_eq!(first["image_url"]["url"], "data:image/jpeg;base64,AAAA");
        assert_eq!(b["service_tier"], "priority");
    }

    #[test]
    fn friendly_errors() {
        assert!(matches!(map_http_error(401, ""), LlmError::Auth(_)));
        match map_http_error(429, r#"{"error":{"message":"You exceeded your current quota","code":"insufficient_quota"}}"#) {
            LlmError::BadRequest(m) => assert!(m.contains("out of credit")),
            other => panic!("{other:?}"),
        }
        assert!(matches!(map_http_error(429, r#"{"error":{"message":"slow down"}}"#), LlmError::RateLimited(_)));
        match map_http_error(404, r#"{"error":{"message":"The model does not exist","code":"model_not_found"}}"#) {
            LlmError::BadRequest(m) => assert!(m.contains("isn't available")),
            other => panic!("{other:?}"),
        }
    }
}
