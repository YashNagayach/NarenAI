//! Session orchestration: audio → STT → transcript → question detection →
//! streamed suggestions, plus notes at the end of a call.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Serialize;
use tauri::async_runtime::{self, JoinHandle};
use tokio::sync::mpsc;

use crate::audio::{self, mixer, mixer::Mixer, CaptureHandle, Source};
use crate::detector::{is_question, similarity};
use crate::llm::{AiProvider, Answerer, Prompt, RequestOptions};
use crate::prompts;
use crate::secrets::{Provider, Secrets};
use crate::settings::{self, Settings};
use crate::stt::{self, SttConfig, SttEvent, SttStatus};
use crate::transcript::{Speaker, Transcript, Turn};

/// How long an interim question must stay unchanged before we answer it
/// speculatively, without waiting for the recogniser's end-of-speech signal.
const SPECULATE_AFTER: Duration = Duration::from_millis(450);
/// Re-warm the prompt cache before its 5-minute TTL lapses during a call.
const KEEP_WARM_AFTER: Duration = Duration::from_secs(270);
/// Transcript sent with each live answer (most recent part).
const LIVE_CONTEXT_CHARS: usize = 8_000;
/// Transcript sent for end-of-call notes.
const NOTES_CONTEXT_CHARS: usize = 400_000;

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum UiEvent {
    Status { state: &'static str, message: Option<String> },
    Notice { level: &'static str, message: String },
    Levels { them: f32, you: f32 },
    Turn { turn: Turn },
    TranscriptCleared,
    AnswerStart { id: u64, kind: &'static str, question: String },
    AnswerDelta { id: u64, text: String },
    AnswerDone { id: u64, first_word_ms: Option<u64>, total_ms: u64, cached: bool },
    AnswerError { id: u64, message: String },
    AnswerCancelled { id: u64 },
    NotesStart,
    NotesDelta { text: String },
    NotesDone { saved_to: Option<String> },
    NotesError { message: String },
}

pub type Emit = Arc<dyn Fn(UiEvent) + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnswerKind {
    Auto,
    Manual,
    Ask,
    Screen,
}

impl AnswerKind {
    fn as_str(self) -> &'static str {
        match self {
            AnswerKind::Auto => "auto",
            AnswerKind::Manual => "manual",
            AnswerKind::Ask => "ask",
            AnswerKind::Screen => "screen",
        }
    }
}

struct Live {
    capture: CaptureHandle,
    mixer: Arc<Mutex<Mixer>>,
    stop: Arc<AtomicBool>,
    mixer_thread: Option<std::thread::JoinHandle<()>>,
    stt_task: JoinHandle<()>,
}

struct AnswerJob {
    id: u64,
    handle: JoinHandle<()>,
}

struct Pending {
    turn_id: u64,
    text: String,
    since: Instant,
}

struct State {
    settings: Settings,
    transcript: Arc<Mutex<Transcript>>,
    live: Option<Live>,
    answer: Option<AnswerJob>,
    notes_task: Option<JoinHandle<()>>,
    next_id: u64,
    pending: Option<Pending>,
    /// Turn id → question text we already answered for it.
    answered: HashMap<u64, String>,
    last_llm: Instant,
    session_started: Option<chrono::DateTime<chrono::Local>>,
    last_notes: String,
}

pub struct Engine {
    emit: Emit,
    http: reqwest::Client,
    pub secrets: Secrets,
    config_dir: PathBuf,
    data_dir: PathBuf,
    state: Mutex<State>,
}

impl Engine {
    pub fn new(emit: Emit, config_dir: PathBuf, data_dir: PathBuf) -> Arc<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .pool_idle_timeout(Duration::from_secs(300))
            .tcp_nodelay(true)
            .build()
            .expect("http client");
        let settings = settings::load(&config_dir);
        Arc::new(Self {
            emit,
            http,
            secrets: Secrets::default(),
            config_dir,
            data_dir,
            state: Mutex::new(State {
                settings,
                transcript: Arc::new(Mutex::new(Transcript::new())),
                live: None,
                answer: None,
                notes_task: None,
                next_id: 0,
                pending: None,
                answered: HashMap::new(),
                last_llm: Instant::now(),
                session_started: None,
                last_notes: String::new(),
            }),
        })
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    fn send(&self, ev: UiEvent) {
        (self.emit)(ev);
    }

    pub fn settings(&self) -> Settings {
        self.state.lock().settings.clone()
    }

    pub fn is_live(&self) -> bool {
        self.state.lock().live.is_some()
    }

    pub fn update_settings(self: &Arc<Self>, new: Settings) -> Result<Settings, String> {
        let new = new.sanitized();
        settings::save(&self.config_dir, &new).map_err(|e| format!("Couldn't save settings: {e}"))?;
        let rewarm = {
            let mut st = self.state.lock();
            let changed = st.settings.context != new.context
                || st.settings.model != new.model
                || st.settings.turbo != new.turbo;
            st.settings = new.clone();
            changed && st.live.is_some()
        };
        if rewarm {
            self.prewarm();
        }
        Ok(new)
    }

    // ----- session lifecycle -------------------------------------------------

    pub fn start_session(self: &Arc<Self>) -> Result<(), String> {
        let deepgram = self
            .secrets
            .get(Provider::Deepgram)
            .ok_or("Add your Deepgram key in Settings to start listening.")?;
        self.answer_key()?;

        let settings = {
            let mut st = self.state.lock();
            if st.live.is_some() {
                return Ok(());
            }
            st.transcript = Arc::new(Mutex::new(Transcript::new()));
            st.answered.clear();
            st.pending = None;
            st.last_notes.clear();
            st.session_started = Some(chrono::Local::now());
            st.settings.clone()
        };
        self.send(UiEvent::TranscriptCleared);
        self.send(UiEvent::Status { state: "connecting", message: None });

        let (chunk_tx, chunk_rx) = crossbeam_channel::bounded::<audio::Chunk>(512);
        let (capture, report) = audio::start(chunk_tx);
        match (&report.system, &report.mic) {
            (Err(sys), Err(mic)) => {
                let msg = format!("{sys} {mic}");
                self.send(UiEvent::Status { state: "error", message: Some(msg.clone()) });
                return Err(msg);
            }
            (Err(sys), Ok(_)) => self.send(UiEvent::Notice {
                level: "warn",
                message: format!("{sys} For now NarenAI can only hear your microphone."),
            }),
            (Ok(_), Err(mic)) => self.send(UiEvent::Notice {
                level: "warn",
                message: format!("{mic} NarenAI can still hear the other side."),
            }),
            _ => {}
        }

        let mixer = Arc::new(Mutex::new(Mixer::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (audio_tx, audio_rx) = mpsc::channel::<Vec<u8>>(256);

        let mixer_thread = {
            let mixer = mixer.clone();
            let stop = stop.clone();
            let emit = self.emit.clone();
            std::thread::Builder::new()
                .name("narenai-mixer".into())
                .spawn(move || run_mixer(chunk_rx, mixer, stop, audio_tx, emit))
                .map_err(|e| e.to_string())?
        };

        let (ev_tx, ev_rx) = mpsc::unbounded_channel();
        let (status_tx, status_rx) = mpsc::unbounded_channel();
        let stt_cfg = SttConfig {
            api_key: deepgram,
            language: settings.language.clone(),
            key_terms: settings.key_terms_list(),
            endpoint: stt::DEEPGRAM_URL.into(),
        };
        let stt_task = async_runtime::spawn(stt::run(stt_cfg, audio_rx, ev_tx, status_tx));
        async_runtime::spawn(self.clone().event_loop(ev_rx, status_rx));

        self.state.lock().live = Some(Live {
            capture,
            mixer,
            stop,
            mixer_thread: Some(mixer_thread),
            stt_task,
        });
        self.prewarm();
        Ok(())
    }

    pub fn stop_session(self: &Arc<Self>) {
        let live = self.state.lock().live.take();
        let Some(mut live) = live else { return };
        live.stop.store(true, Ordering::SeqCst);
        live.capture.stop();
        if let Some(t) = live.mixer_thread.take() {
            let _ = t.join(); // drops the audio sender → STT sends CloseStream
        }
        // Give the recogniser a moment to flush its last results, then make sure it's gone.
        let stt_task = live.stt_task;
        async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(4)).await;
            stt_task.abort();
        });
        self.state.lock().pending = None;
        self.send(UiEvent::Status { state: "idle", message: None });
    }

    pub fn set_muted(&self, muted: bool) {
        if let Some(live) = &self.state.lock().live {
            live.mixer.lock().set_muted(Source::You, muted);
        }
    }

    async fn event_loop(
        self: Arc<Self>,
        mut ev_rx: mpsc::UnboundedReceiver<SttEvent>,
        mut status_rx: mpsc::UnboundedReceiver<SttStatus>,
    ) {
        let mut tick = tokio::time::interval(Duration::from_millis(50));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                ev = ev_rx.recv() => match ev {
                    Some(ev) => self.on_stt(ev),
                    None => break,
                },
                Some(s) = status_rx.recv() => self.on_status(s),
                _ = tick.tick() => self.on_tick(),
            }
        }
        // The recogniser has flushed everything; persist the transcript.
        self.save_session();
    }

    fn on_status(self: &Arc<Self>, s: SttStatus) {
        match s {
            SttStatus::Connected => self.send(UiEvent::Status { state: "live", message: None }),
            SttStatus::Reconnecting(m) => self.send(UiEvent::Status {
                state: "reconnecting",
                message: Some(m),
            }),
            SttStatus::Failed(m) => {
                self.stop_session();
                self.send(UiEvent::Status { state: "error", message: Some(m) });
            }
        }
    }

    fn on_stt(self: &Arc<Self>, ev: SttEvent) {
        let (transcript, auto) = {
            let st = self.state.lock();
            (st.transcript.clone(), st.settings.auto_answer)
        };
        let update = match ev {
            SttEvent::Transcript { channel, text, is_final, speech_final, start } => transcript.lock().apply_result(
                Speaker::from_channel(channel),
                &text,
                is_final,
                speech_final,
                start,
            ),
            SttEvent::UtteranceEnd { channel } => transcript.lock().close(Speaker::from_channel(channel)),
        };
        let Some(update) = update else { return };
        self.send(UiEvent::Turn { turn: update.turn.clone() });

        if update.turn.speaker != Speaker::Them || !auto {
            return;
        }
        let text = update.turn.full_text();
        if update.closed {
            self.on_question_complete(update.turn.id, &text);
        } else {
            let mut st = self.state.lock();
            if st.answered.contains_key(&update.turn.id) {
                return;
            }
            if is_question(&text) {
                let unchanged = st
                    .pending
                    .as_ref()
                    .is_some_and(|p| p.turn_id == update.turn.id && p.text == text);
                if !unchanged {
                    st.pending = Some(Pending {
                        turn_id: update.turn.id,
                        text,
                        since: Instant::now(),
                    });
                }
            } else if st.pending.as_ref().is_some_and(|p| p.turn_id == update.turn.id) {
                st.pending = None;
            }
        }
    }

    fn on_question_complete(self: &Arc<Self>, turn_id: u64, text: &str) {
        let decision = {
            let mut st = self.state.lock();
            if st.pending.as_ref().is_some_and(|p| p.turn_id == turn_id) {
                st.pending = None;
            }
            if !is_question(text) {
                None
            } else {
                match st.answered.get(&turn_id) {
                    // The speculative answer already covers what was finally said.
                    Some(prev) if similarity(prev, text) >= 0.75 => None,
                    _ => {
                        st.answered.insert(turn_id, text.to_string());
                        Some(text.to_string())
                    }
                }
            }
        };
        if let Some(q) = decision {
            self.fire(AnswerKind::Auto, q, false);
        }
    }

    fn on_tick(self: &Arc<Self>) {
        let (speculate, warm) = {
            let mut st = self.state.lock();
            let speculate = match &st.pending {
                Some(p) if p.since.elapsed() >= SPECULATE_AFTER => {
                    let (id, text) = (p.turn_id, p.text.clone());
                    st.pending = None;
                    st.answered.insert(id, text.clone());
                    Some(text)
                }
                _ => None,
            };
            let warm = st.live.is_some() && st.last_llm.elapsed() >= KEEP_WARM_AFTER;
            (speculate, warm)
        };
        if let Some(q) = speculate {
            self.fire(AnswerKind::Auto, q, false);
        }
        if warm {
            self.prewarm();
        }
    }

    // ----- answers -----------------------------------------------------------

    fn options(settings: &Settings, effort: &'static str) -> RequestOptions {
        RequestOptions {
            model: settings.model.clone(),
            effort,
            turbo: settings.turbo,
            max_tokens: 16_000,
        }
    }

    /// The API key for the AI provider of the selected model.
    fn answer_key(&self) -> Result<String, String> {
        let model = self.state.lock().settings.model.clone();
        let ai = AiProvider::for_model(&model);
        self.secrets
            .get(Provider::for_ai(ai))
            .ok_or_else(|| format!("Add your {} key in Settings to get answers.", ai.name()))
    }

    fn prewarm(self: &Arc<Self>) {
        let Ok(key) = self.answer_key() else { return };
        let settings = {
            let mut st = self.state.lock();
            st.last_llm = Instant::now();
            st.settings.clone()
        };
        let http = self.http.clone();
        async_runtime::spawn(async move {
            let prompt = Prompt {
                system: prompts::SYSTEM.into(),
                context: settings.context.clone(),
                user_text: "(warm-up)".into(),
                image_b64: None,
            };
            Answerer::new(http, &settings.model, key)
                .prewarm(&Self::options(&settings, "low"), &prompt)
                .await;
        });
    }

    /// "Answer now": reply to the latest thing the other side said.
    pub fn answer_now(self: &Arc<Self>) {
        let question = {
            let st = self.state.lock();
            let t = st.transcript.lock();
            t.last_from(Speaker::Them)
                .map(|turn| turn.full_text())
                .or_else(|| (!t.is_empty()).then(|| "What should I say next?".to_string()))
        };
        match question {
            Some(q) => self.fire(AnswerKind::Manual, q, false),
            None => self.send(UiEvent::Notice {
                level: "info",
                message: "Nothing to answer yet. NarenAI answers what the other side just said.".into(),
            }),
        }
    }

    pub fn ask(self: &Arc<Self>, text: String, with_screen: bool) {
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        self.fire(AnswerKind::Ask, text, with_screen);
    }

    pub fn explain_screen(self: &Arc<Self>) {
        self.fire(AnswerKind::Screen, "What's on my screen".into(), true);
    }

    pub fn cancel_answer(&self) {
        let job = self.state.lock().answer.take();
        if let Some(job) = job {
            job.handle.abort();
            self.send(UiEvent::AnswerCancelled { id: job.id });
        }
    }

    fn fire(self: &Arc<Self>, kind: AnswerKind, question: String, with_screen: bool) {
        let trigger = Instant::now();
        let key = match self.answer_key() {
            Ok(k) => k,
            Err(message) => {
                self.send(UiEvent::Notice { level: "warn", message });
                return;
            }
        };
        self.cancel_answer();

        let (id, settings, transcript_text) = {
            let mut st = self.state.lock();
            st.next_id += 1;
            st.last_llm = Instant::now();
            let text = st.transcript.lock().render_recent(LIVE_CONTEXT_CHARS);
            (st.next_id, st.settings.clone(), text)
        };

        let user_text = match kind {
            AnswerKind::Auto | AnswerKind::Manual => {
                prompts::suggest_reply(&transcript_text, &question, settings.mode, settings.answer_length)
            }
            AnswerKind::Ask => prompts::direct_question(&transcript_text, &question, with_screen),
            AnswerKind::Screen => prompts::about_screen(&transcript_text, settings.mode, settings.answer_length),
        };
        self.send(UiEvent::AnswerStart {
            id,
            kind: kind.as_str(),
            question: question.clone(),
        });

        let this = self.clone();
        let handle = async_runtime::spawn(async move {
            let image = if with_screen {
                match tokio::task::spawn_blocking(crate::screen::capture_jpeg_b64).await {
                    Ok(Ok(b64)) => Some(b64),
                    Ok(Err(e)) => {
                        this.finish(id, UiEvent::AnswerError { id, message: e });
                        return;
                    }
                    Err(e) => {
                        this.finish(id, UiEvent::AnswerError { id, message: e.to_string() });
                        return;
                    }
                }
            } else {
                None
            };
            let prompt = Prompt {
                system: prompts::SYSTEM.into(),
                context: settings.context.clone(),
                user_text,
                image_b64: image,
            };
            let answerer = Answerer::new(this.http.clone(), &settings.model, key);
            let mut first: Option<Duration> = None;
            let emit = this.emit.clone();
            let result = answerer
                .stream(&Self::options(&settings, "low"), &prompt, true, |t| {
                    if first.is_none() {
                        first = Some(trigger.elapsed());
                    }
                    emit(UiEvent::AnswerDelta { id, text: t.to_string() });
                })
                .await;
            let ev = match result {
                Ok(o) => UiEvent::AnswerDone {
                    id,
                    first_word_ms: first.map(|d| d.as_millis() as u64),
                    total_ms: trigger.elapsed().as_millis() as u64,
                    cached: o.cache_read_tokens > 0,
                },
                Err(e) => UiEvent::AnswerError { id, message: e.to_string() },
            };
            this.finish(id, ev);
        });
        self.state.lock().answer = Some(AnswerJob { id, handle });
    }

    fn finish(&self, id: u64, ev: UiEvent) {
        {
            let mut st = self.state.lock();
            if st.answer.as_ref().is_some_and(|j| j.id == id) {
                st.answer = None;
            }
        }
        self.send(ev);
    }

    // ----- notes -------------------------------------------------------------

    pub fn generate_notes(self: &Arc<Self>) {
        let key = match self.answer_key() {
            Ok(k) => k,
            Err(message) => {
                self.send(UiEvent::NotesError { message });
                return;
            }
        };
        let (settings, transcript_text) = {
            let mut st = self.state.lock();
            if let Some(t) = st.notes_task.take() {
                t.abort();
            }
            let text = st.transcript.lock().render_recent(NOTES_CONTEXT_CHARS);
            (st.settings.clone(), text)
        };
        if transcript_text.trim().is_empty() {
            self.send(UiEvent::NotesError { message: "There's no conversation to summarise yet.".into() });
            return;
        }
        self.send(UiEvent::NotesStart);
        let this = self.clone();
        let task = async_runtime::spawn(async move {
            let prompt = Prompt {
                system: prompts::SYSTEM.into(),
                context: settings.context.clone(),
                user_text: prompts::notes(&transcript_text),
                image_b64: None,
            };
            let emit = this.emit.clone();
            let result = Answerer::new(this.http.clone(), &settings.model, key)
                .stream(&Self::options(&settings, "medium"), &prompt, false, |t| {
                    emit(UiEvent::NotesDelta { text: t.to_string() })
                })
                .await;
            match result {
                Ok(o) => {
                    this.state.lock().last_notes = o.text;
                    let saved = this.save_session();
                    this.send(UiEvent::NotesDone { saved_to: saved });
                }
                Err(e) => this.send(UiEvent::NotesError { message: e.to_string() }),
            }
        });
        self.state.lock().notes_task = Some(task);
    }

    /// Write the transcript (and notes, if any) to a Markdown file.
    fn save_session(&self) -> Option<String> {
        let (started, transcript, notes) = {
            let st = self.state.lock();
            let t = st.transcript.lock();
            if t.is_empty() {
                return None;
            }
            (st.session_started?, t.render_all(), st.last_notes.clone())
        };
        let dir = self.data_dir.join("sessions");
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join(format!("{}.md", started.format("%Y-%m-%d %H-%M-%S")));
        let mut doc = format!("# Call — {}\n\n", started.format("%A %-d %B %Y, %H:%M"));
        if !notes.trim().is_empty() {
            doc.push_str("## Notes\n\n");
            doc.push_str(notes.trim());
            doc.push_str("\n\n");
        }
        doc.push_str("## Transcript\n\n");
        for line in transcript.lines() {
            doc.push_str(line);
            doc.push_str("  \n");
        }
        std::fs::write(&path, doc).ok()?;
        Some(path.to_string_lossy().into_owned())
    }
}

fn run_mixer(
    chunk_rx: crossbeam_channel::Receiver<audio::Chunk>,
    mixer: Arc<Mutex<Mixer>>,
    stop: Arc<AtomicBool>,
    audio_tx: mpsc::Sender<Vec<u8>>,
    emit: Emit,
) {
    let frame = Duration::from_millis(mixer::FRAME_MS);
    let mut next = Instant::now() + frame;
    let mut n: u64 = 0;
    while !stop.load(Ordering::Relaxed) {
        let out = {
            let mut m = mixer.lock();
            while let Ok(c) = chunk_rx.try_recv() {
                m.push(c.source, &c.samples);
            }
            m.tick()
        };
        match audio_tx.try_send(mixer::to_le_bytes(&out.pcm)) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Full(_)) => log::warn!("STT backlog; dropping a frame"),
            Err(mpsc::error::TrySendError::Closed(_)) => break,
        }
        n += 1;
        if n % 3 == 0 {
            emit(UiEvent::Levels {
                them: out.levels[0],
                you: out.levels[1],
            });
        }
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else if now - next > Duration::from_millis(200) {
            next = now; // we fell far behind (e.g. system sleep); resync
        }
        next += frame;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> (Arc<Engine>, Arc<Mutex<Vec<UiEvent>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let dir = std::env::temp_dir().join(format!("narenai-engine-{}-{}", std::process::id(), rand_suffix()));
        let e = Engine::new(Arc::new(move |ev| sink.lock().push(ev)), dir.clone(), dir);
        (e, events)
    }

    fn rand_suffix() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    }

    fn transcript_ev(ch: usize, text: &str, is_final: bool, speech_final: bool) -> SttEvent {
        SttEvent::Transcript {
            channel: ch,
            text: text.into(),
            is_final,
            speech_final,
            start: 0.0,
        }
    }

    #[test]
    fn ui_events_serialize_camel_case() {
        let v = serde_json::to_value(UiEvent::AnswerDone {
            id: 3,
            first_word_ms: Some(640),
            total_ms: 2100,
            cached: true,
        })
        .unwrap();
        assert_eq!(v["type"], "answerDone");
        assert_eq!(v["firstWordMs"], 640);
    }

    #[test]
    fn interim_question_becomes_pending_and_closed_statement_does_not_fire() {
        let (e, events) = engine();
        e.on_stt(transcript_ev(0, "so how does pricing work", false, false));
        assert!(e.state.lock().pending.is_some());
        e.on_stt(transcript_ev(0, "We shipped it last week.", true, true));
        // Statement closed the turn: pending cleared, nothing fired (no key → no notice either).
        assert!(e.state.lock().pending.is_none());
        let evs = events.lock();
        assert!(evs.iter().any(|ev| matches!(ev, UiEvent::Turn { .. })));
        assert!(!evs.iter().any(|ev| matches!(ev, UiEvent::AnswerStart { .. })));
    }

    #[test]
    fn closed_question_is_recorded_once() {
        let (e, _events) = engine();
        e.on_stt(transcript_ev(0, "What is your timeline for launch?", true, true));
        let st = e.state.lock();
        assert_eq!(st.answered.len(), 1);
    }

    #[test]
    fn your_own_questions_are_not_auto_answered() {
        let (e, _events) = engine();
        e.on_stt(transcript_ev(1, "What is your timeline for launch?", true, true));
        assert!(e.state.lock().answered.is_empty());
    }
}
