//! Integration tests for the network clients against local mock servers:
//! the real Claude SSE client and the real Deepgram WebSocket client.

// The WebSocket handshake callback's error type is fixed by tungstenite.
#![allow(clippy::result_large_err)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use narenai_lib::llm::{Claude, LlmError, Prompt, RequestOptions};
use narenai_lib::stt::{self, SttConfig, SttEvent, SttStatus};
use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

fn http() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

fn opts() -> RequestOptions {
    RequestOptions {
        model: "claude-opus-5-5".into(),
        effort: "low",
        turbo: false,
        max_tokens: 16000,
    }
}

fn prompt() -> Prompt {
    Prompt {
        system: "system".into(),
        context: "context".into(),
        user_text: "What should I say?".into(),
        image_b64: None,
    }
}

/// Read one HTTP request (headers + content-length body) and return it.
async fn read_request(sock: &mut TcpStream) -> String {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 16384];
    loop {
        let n = sock.read(&mut tmp).await.unwrap();
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(h) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..h]).to_lowercase();
            let cl = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .map(|v| v.trim().parse::<usize>().unwrap())
                .unwrap_or(0);
            if buf.len() >= h + 4 + cl {
                break;
            }
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

fn sse(events: &[&str]) -> String {
    events.iter().map(|e| format!("data: {e}\n\n")).collect()
}

const HAPPY: &[&str] = &[
    r#"{"type":"message_start","message":{"id":"m1","usage":{"input_tokens":900,"cache_read_input_tokens":850}}}"#,
    r#"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}"#,
    r#"{"type":"content_block_stop","index":0}"#,
    r#"{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}"#,
    r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"We can ship "}}"#,
    r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"by Friday."}}"#,
    r#"{"type":"content_block_stop","index":1}"#,
    r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":9}}"#,
    r#"{"type":"message_stop"}"#,
];

async fn respond(sock: &mut TcpStream, status: &str, body: &str, sse_stream: bool) {
    let head = if sse_stream {
        format!("HTTP/1.1 {status}\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n")
    } else {
        format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        )
    };
    sock.write_all(head.as_bytes()).await.unwrap();
    if sse_stream {
        // Dribble the stream to exercise incremental parsing across reads.
        for piece in body.as_bytes().chunks(37) {
            sock.write_all(piece).await.unwrap();
            sock.flush().await.unwrap();
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    } else {
        sock.write_all(body.as_bytes()).await.unwrap();
    }
    sock.shutdown().await.ok();
}

#[tokio::test]
async fn claude_streams_text_and_sends_expected_request() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1/messages", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let req = read_request(&mut sock).await;
        respond(&mut sock, "200 OK", &sse(HAPPY), true).await;
        req
    });

    let mut deltas = Vec::new();
    let out = Claude::new(http(), "sk-test".into())
        .with_url(url)
        .stream(&opts(), &prompt(), |t| deltas.push(t.to_string()))
        .await
        .expect("stream ok");

    assert_eq!(out.text, "We can ship by Friday.");
    assert_eq!(deltas, vec!["We can ship ", "by Friday."]);
    assert_eq!(out.stop_reason.as_deref(), Some("end_turn"));
    assert_eq!(out.cache_read_tokens, 850);
    assert!(out.ttft.is_some());

    let req = server.await.unwrap();
    let lower = req.to_lowercase();
    assert!(lower.starts_with("post /v1/messages"));
    assert!(lower.contains("x-api-key: sk-test"));
    assert!(lower.contains("anthropic-version: 2026-10-21"));
    assert!(lower.contains("anthropic-beta: server-side-fallback-2026-07-01"));
    assert!(req.contains(r#""stream":true"#));
    assert!(req.contains(r#""cache_control":{"type":"ephemeral"}"#));
    assert!(req.contains(r#""model":"claude-opus-5-5""#));
}

#[tokio::test]
async fn claude_retries_once_on_overload() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1/messages", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut s1, _) = listener.accept().await.unwrap();
        read_request(&mut s1).await;
        respond(
            &mut s1,
            "529 Overloaded",
            r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
            false,
        )
        .await;
        let (mut s2, _) = listener.accept().await.unwrap();
        read_request(&mut s2).await;
        respond(&mut s2, "200 OK", &sse(HAPPY), true).await;
    });
    let out = Claude::new(http(), "k".into())
        .with_url(url)
        .stream(&opts(), &prompt(), |_| {})
        .await
        .expect("retry succeeds");
    assert_eq!(out.text, "We can ship by Friday.");
}

#[tokio::test]
async fn claude_maps_auth_errors_and_refusals() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1/messages", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut s1, _) = listener.accept().await.unwrap();
        read_request(&mut s1).await;
        respond(
            &mut s1,
            "401 Unauthorized",
            r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#,
            false,
        )
        .await;
        let (mut s2, _) = listener.accept().await.unwrap();
        read_request(&mut s2).await;
        let refusal = sse(&[
            r#"{"type":"message_start","message":{"id":"m2","usage":{}}}"#,
            r#"{"type":"message_delta","delta":{"stop_reason":"refusal"}}"#,
            r#"{"type":"message_stop"}"#,
        ]);
        respond(&mut s2, "200 OK", &refusal, true).await;
    });
    let claude = Claude::new(http(), "k".into()).with_url(url);
    let e1 = claude.stream(&opts(), &prompt(), |_| {}).await.unwrap_err();
    assert!(matches!(e1, LlmError::Auth(_)), "{e1:?}");
    let e2 = claude.stream(&opts(), &prompt(), |_| {}).await.unwrap_err();
    assert!(matches!(e2, LlmError::Refused), "{e2:?}");
}

#[tokio::test]
async fn deepgram_client_streams_audio_and_receives_transcripts() {
    use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}/v1/listen", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new((String::new(), String::new()))); // (auth, query)
    let seen_srv = seen.clone();

    let server = tokio::spawn(async move {
        let (sock, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_hdr_async(sock, move |req: &Request, resp: Response| {
            let auth = req
                .headers()
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string();
            *seen_srv.lock().unwrap() = (auth, req.uri().query().unwrap_or_default().to_string());
            Ok(resp)
        })
        .await
        .unwrap();

        let interim = r#"{"type":"Results","channel_index":[0,2],"start":0.0,"is_final":false,"speech_final":false,"channel":{"alternatives":[{"transcript":"how does"}]}}"#;
        ws.send(Message::Text(interim.into())).await.unwrap();

        let mut binary_frames = 0;
        let mut got_close_stream = false;
        while let Some(Ok(msg)) = ws.next().await {
            match msg {
                Message::Binary(b) => {
                    assert_eq!(b.len(), 2560, "40 ms stereo PCM16 frame");
                    binary_frames += 1;
                }
                Message::Text(t) if t.contains("CloseStream") => {
                    got_close_stream = true;
                    // Flush a final result after CloseStream, as Deepgram does.
                    let fin = r#"{"type":"Results","channel_index":[0,2],"start":0.0,"is_final":true,"speech_final":true,"channel":{"alternatives":[{"transcript":"How does pricing work?"}]}}"#;
                    ws.send(Message::Text(fin.into())).await.unwrap();
                    ws.close(None).await.ok();
                    break;
                }
                _ => {}
            }
        }
        (binary_frames, got_close_stream)
    });

    let (audio_tx, audio_rx) = mpsc::channel(16);
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
    let (st_tx, mut st_rx) = mpsc::unbounded_channel();
    let cfg = SttConfig {
        api_key: "dg-test".into(),
        language: "en".into(),
        key_terms: vec!["Contoso".into()],
        opt_out_of_training: true,
        endpoint,
    };
    let client = tokio::spawn(stt::run(cfg, audio_rx, ev_tx, st_tx));

    for _ in 0..3 {
        audio_tx.send(vec![0u8; 2560]).await.unwrap();
    }
    tokio::time::sleep(Duration::from_millis(150)).await;
    drop(audio_tx); // end of session → CloseStream

    tokio::time::timeout(Duration::from_secs(5), client).await.expect("client finishes").unwrap();
    let (frames, closed) = server.await.unwrap();
    assert_eq!(frames, 3);
    assert!(closed);

    let (auth, query) = seen.lock().unwrap().clone();
    assert_eq!(auth, "Token dg-test");
    assert!(query.contains("multichannel=true") && query.contains("keyterm=Contoso"));

    assert!(matches!(st_rx.recv().await, Some(SttStatus::Connected)));
    let mut events = Vec::new();
    while let Ok(ev) = ev_rx.try_recv() {
        events.push(ev);
    }
    assert_eq!(events.len(), 2, "{events:?}");
    assert!(matches!(&events[1], SttEvent::Transcript { text, speech_final: true, .. } if text == "How does pricing work?"));
}

#[tokio::test]
async fn deepgram_bad_key_fails_fast_with_clear_message() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}/v1/listen", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        read_request(&mut sock).await;
        sock.write_all(b"HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\n\r\n")
            .await
            .unwrap();
    });
    let (_audio_tx, audio_rx) = mpsc::channel(4);
    let (ev_tx, _ev_rx) = mpsc::unbounded_channel();
    let (st_tx, mut st_rx) = mpsc::unbounded_channel();
    let cfg = SttConfig {
        api_key: "bad".into(),
        language: "en".into(),
        key_terms: vec![],
        opt_out_of_training: true,
        endpoint,
    };
    tokio::time::timeout(Duration::from_secs(5), stt::run(cfg, audio_rx, ev_tx, st_tx))
        .await
        .expect("fails fast");
    match st_rx.recv().await {
        Some(SttStatus::Failed(m)) => assert!(m.contains("rejected your API key"), "{m}"),
        other => panic!("{other:?}"),
    }
}

// ----- OpenAI -----------------------------------------------------------------

use narenai_lib::openai::OpenAi;

fn openai_opts(model: &str) -> RequestOptions {
    RequestOptions {
        model: model.into(),
        effort: "low",
        turbo: false,
        max_tokens: 16000,
    }
}

const OPENAI_HAPPY: &[&str] = &[
    r#"{"id":"c1","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"role":"assistant","content":""},"finish_reason":null}],"usage":null}"#,
    r#"{"id":"c1","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"content":"We can ship "},"finish_reason":null}],"usage":null}"#,
    r#"{"id":"c1","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"content":"by Friday."},"finish_reason":null}],"usage":null}"#,
    r#"{"id":"c1","object":"chat.completion.chunk","choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":null}"#,
    r#"{"id":"c1","object":"chat.completion.chunk","choices":[],"usage":{"prompt_tokens":1500,"completion_tokens":9,"prompt_tokens_details":{"cached_tokens":1280}}}"#,
    "[DONE]",
];

#[tokio::test]
async fn openai_streams_text_and_sends_expected_request() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1/chat/completions", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let req = read_request(&mut sock).await;
        respond(&mut sock, "200 OK", &sse(OPENAI_HAPPY), true).await;
        req
    });

    let mut deltas = Vec::new();
    let out = OpenAi::new(http(), "sk-test".into())
        .with_url(url)
        .stream(&openai_opts("gpt-6.1-terra"), &prompt(), true, |t| deltas.push(t.to_string()))
        .await
        .expect("stream ok");
    assert_eq!(out.text, "We can ship by Friday.");
    assert_eq!(deltas, vec!["We can ship ", "by Friday."]);
    assert_eq!(out.stop_reason.as_deref(), Some("stop"));
    assert_eq!(out.cache_read_tokens, 1280);

    let req = server.await.unwrap();
    let lower = req.to_lowercase();
    assert!(lower.starts_with("post /v1/chat/completions"));
    assert!(lower.contains("authorization: bearer sk-test"));
    assert!(req.contains(r#""model":"gpt-6.1-terra""#));
    assert!(req.contains(r#""reasoning_effort":"none""#));
    assert!(req.contains(r#""role":"developer""#));
    assert!(req.contains(r#""stream":true"#));
}

#[tokio::test]
async fn openai_drops_unsupported_reasoning_effort_and_retries() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1/chat/completions", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut s1, _) = listener.accept().await.unwrap();
        let first = read_request(&mut s1).await;
        respond(
            &mut s1,
            "400 Bad Request",
            r#"{"error":{"message":"Unsupported value: 'reasoning_effort' does not support 'low' with this model.","type":"invalid_request_error","param":"reasoning_effort"}}"#,
            false,
        )
        .await;
        let (mut s2, _) = listener.accept().await.unwrap();
        let second = read_request(&mut s2).await;
        respond(&mut s2, "200 OK", &sse(OPENAI_HAPPY), true).await;
        (first, second)
    });
    let out = OpenAi::new(http(), "k".into())
        .with_url(url)
        .stream(&openai_opts("gpt-7-future"), &prompt(), true, |_| {})
        .await
        .expect("falls back to the model's default effort");
    assert_eq!(out.text, "We can ship by Friday.");
    let (first, second) = server.await.unwrap();
    assert!(first.contains("reasoning_effort"));
    assert!(!second.contains("reasoning_effort"));
}

#[tokio::test]
async fn openai_out_of_credit_is_explained() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1/chat/completions", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        read_request(&mut sock).await;
        respond(
            &mut sock,
            "429 Too Many Requests",
            r#"{"error":{"message":"You exceeded your current quota","type":"insufficient_quota","code":"insufficient_quota"}}"#,
            false,
        )
        .await;
    });
    let err = OpenAi::new(http(), "k".into())
        .with_url(url)
        .stream(&openai_opts("gpt-6.1-terra"), &prompt(), true, |_| {})
        .await
        .unwrap_err();
    assert!(err.to_string().contains("out of credit"), "{err}");
}
