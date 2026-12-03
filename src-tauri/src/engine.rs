//! Session orchestration: audio → STT → transcript → question detection →
//! streamed suggestions, plus notes at the end of a call.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Serialize;
use tauri::async_runtime::{self, JoinHandle};
use tokio::sync::mpsc;

use crate::audio::{self, mixer, mixer::Mixer, CaptureHandle, Source};
use crate::detector::{is_intro_question, is_question, similarity, word_count};
use crate::llm::{AiProvider, Answerer, Prompt, RequestOptions};
use crate::prompts;
use crate::secrets::{Provider, Secrets};
use crate::settings::{self, Settings};
use crate::stt::{self, SttConfig, SttEvent, SttStatus};
use crate::transcript::{Speaker, Transcript, Turn};

/// How long an interim question must stay unchanged before we answer it
/// speculatively, without waiting for the recogniser's end-of-speech signal.
const SPECULATE_AFTER: Duration = Duration::from_millis(450);
/// Speech from the other side within this gap (and with no reply from you in
/// between) counts as the same question, e.g. "Explain X? … especially Y".
const MERGE_WINDOW: Duration = Duration::from_millis(3000);
/// A grown question gets a fresh answer unless it's this similar to the last one.
const SAME_QUESTION: f32 = 0.8;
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
    /// `replaces`: an earlier answer to the same (now longer) question.
    AnswerStart { id: u64, kind: &'static str, question: String, replaces: Option<u64> },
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
    Intro,
}

impl AnswerKind {
    fn as_str(self) -> &'static str {
        match self {
            AnswerKind::Auto => "auto",
            AnswerKind::Manual => "manual",
            AnswerKind::Ask => "ask",
            AnswerKind::Screen => "screen",
            AnswerKind::Intro => "intro",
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

/// Consecutive speech from the other side that forms one question.
struct Group {
    id: u64,
    turns: Vec<u64>,
    last_activity: Instant,
    /// You replied, so later speech starts a new question.
    sealed: bool,
    /// The question text we last answered for this group, and that answer's id.
    answered: Option<(String, Option<u64>)>,
}

struct Pending {
    group_id: u64,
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
    group: Option<Group>,
    next_group: u64,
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
                group: None,
                next_group: 0,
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
            let changed = st.settings.intro_fingerprint() != new.intro_fingerprint()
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
        if self.state.lock().settings.resume.trim().is_empty() {
            return Err("Add your resume first, so answers can draw on your experience.".into());
        }

        let settings = {
            let mut st = self.state.lock();
            if st.live.is_some() {
                return Ok(());
            }
            st.transcript = Arc::new(Mutex::new(Transcript::new()));
            st.group = None;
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
        if settings.fresh_intro().is_none() {
            // Have the intro ready before "tell me about yourself" comes up.
            let this = self.clone();
            async_runtime::spawn(async move {
                let _ = this.generate_intro().await;
            });
        }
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

        if update.turn.speaker == Speaker::You {
            // Once you've answered, the next thing they say is a new question.
            if word_count(&update.turn.text) >= 3 {
                if let Some(g) = self.state.lock().group.as_mut() {
                    g.sealed = true;
                }
            }
            return;
        }

        let (group_id, text) = self.add_to_group(&update.turn);
        if !auto {
            return;
        }
        if update.closed {
            self.on_group_paused(group_id, &text);
        } else {
            let mut st = self.state.lock();
            let answered = st.group.as_ref().is_some_and(|g| g.id == group_id && g.answered.is_some());
            if answered {
                return; // a continuation is handled when they pause again
            }
            if is_question(&text) {
                let unchanged = st
                    .pending
                    .as_ref()
                    .is_some_and(|p| p.group_id == group_id && p.text == text);
                if !unchanged {
                    st.pending = Some(Pending {
                        group_id,
                        text,
                        since: Instant::now(),
                    });
                }
            } else if st.pending.as_ref().is_some_and(|p| p.group_id == group_id) {
                st.pending = None;
            }
        }
    }

    /// Put a turn from the other side into the current question group (or a
    /// new one) and return the group's id and full text.
    fn add_to_group(&self, turn: &Turn) -> (u64, String) {
        let mut st = self.state.lock();
        let now = Instant::now();
        let joins = st.group.as_ref().is_some_and(|g| {
            g.turns.contains(&turn.id) || (!g.sealed && now.duration_since(g.last_activity) <= MERGE_WINDOW)
        });
        if !joins {
            st.next_group += 1;
            st.group = Some(Group {
                id: st.next_group,
                turns: Vec::new(),
                last_activity: now,
                sealed: false,
                answered: None,
            });
        }
        let transcript = st.transcript.clone();
        let g = st.group.as_mut().expect("group exists");
        g.last_activity = now;
        if !g.turns.contains(&turn.id) {
            g.turns.push(turn.id);
        }
        let t = transcript.lock();
        let text = g
            .turns
            .iter()
            .filter_map(|id| t.turns().iter().find(|x| x.id == *id))
            .map(|x| x.full_text())
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        (g.id, text)
    }

    /// The other side paused. Answer the group's question, or re-answer it if
    /// it grew since we last answered.
    fn on_group_paused(self: &Arc<Self>, group_id: u64, text: &str) {
        let decision = {
            let mut st = self.state.lock();
            if st.pending.as_ref().is_some_and(|p| p.group_id == group_id) {
                st.pending = None;
            }
            let Some(g) = st.group.as_mut().filter(|g| g.id == group_id) else { return };
            if !is_question(text) && !is_intro_question(text) {
                None
            } else {
                match &g.answered {
                    Some((prev, _)) if similarity(prev, text) >= SAME_QUESTION => None,
                    prev => {
                        let replaces = prev.as_ref().and_then(|(_, id)| *id);
                        g.answered = Some((text.to_string(), None));
                        Some(replaces)
                    }
                }
            }
        };
        if let Some(replaces) = decision {
            let id = self.answer_question(AnswerKind::Auto, text.to_string(), replaces);
            self.remember_answer(group_id, id);
        }
    }

    fn remember_answer(&self, group_id: u64, answer_id: Option<u64>) {
        if let Some(g) = self.state.lock().group.as_mut().filter(|g| g.id == group_id) {
            if let Some((_, id)) = g.answered.as_mut() {
                *id = answer_id;
            }
        }
    }

    fn on_tick(self: &Arc<Self>) {
        let (speculate, warm) = {
            let mut st = self.state.lock();
            let speculate = match &st.pending {
                Some(p) if p.since.elapsed() >= SPECULATE_AFTER => {
                    let (gid, text) = (p.group_id, p.text.clone());
                    st.pending = None;
                    match st.group.as_mut().filter(|g| g.id == gid && g.answered.is_none()) {
                        Some(g) => {
                            g.answered = Some((text.clone(), None));
                            Some((gid, text))
                        }
                        None => None,
                    }
                }
                _ => None,
            };
            let warm = st.live.is_some() && st.last_llm.elapsed() >= KEEP_WARM_AFTER;
            (speculate, warm)
        };
        if let Some((gid, q)) = speculate {
            let id = self.answer_question(AnswerKind::Auto, q, None);
            self.remember_answer(gid, id);
        }
        if warm {
            self.prewarm();
        }
    }

    /// Answer a question from the other side: instantly from the saved intro
    /// for "tell me about yourself", otherwise with the AI.
    fn answer_question(self: &Arc<Self>, kind: AnswerKind, question: String, replaces: Option<u64>) -> Option<u64> {
        if is_intro_question(&question) {
            let intro = self.state.lock().settings.fresh_intro().map(str::to_string);
            if let Some(intro) = intro {
                return Some(self.show_intro(question, intro, replaces));
            }
        }
        self.fire(kind, question, false, replaces)
    }

    fn show_intro(&self, question: String, intro: String, replaces: Option<u64>) -> u64 {
        self.cancel_answer();
        let id = {
            let mut st = self.state.lock();
            st.next_id += 1;
            st.next_id
        };
        self.send(UiEvent::AnswerStart { id, kind: AnswerKind::Intro.as_str(), question, replaces });
        self.send(UiEvent::AnswerDelta { id, text: intro });
        self.send(UiEvent::AnswerDone { id, first_word_ms: Some(0), total_ms: 0, cached: true });
        id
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
                context: prompts::context_block(&settings),
                user_text: "(warm-up)".into(),
                image_b64: None,
            };
            Answerer::new(http, &settings.model, key)
                .prewarm(&Self::options(&settings, "low"), &prompt)
                .await;
        });
    }

    /// "Answer now": reply to the latest question from the other side.
    pub fn answer_now(self: &Arc<Self>) {
        let question = {
            let st = self.state.lock();
            let t = st.transcript.lock();
            let group_text = st.group.as_ref().map(|g| {
                g.turns
                    .iter()
                    .filter_map(|id| t.turns().iter().find(|x| x.id == *id))
                    .map(|x| x.full_text())
                    .collect::<Vec<_>>()
                    .join(" ")
            });
            group_text
                .filter(|q| !q.trim().is_empty())
                .or_else(|| t.last_from(Speaker::Them).map(|turn| turn.full_text()))
                .or_else(|| (!t.is_empty()).then(|| "What should I say next?".to_string()))
        };
        match question {
            Some(q) => {
                self.answer_question(AnswerKind::Manual, q, None);
            }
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
        self.fire(AnswerKind::Ask, text, with_screen, None);
    }

    pub fn explain_screen(self: &Arc<Self>) {
        self.fire(AnswerKind::Screen, "What's on my screen".into(), true, None);
    }

    pub fn cancel_answer(&self) {
        let job = self.state.lock().answer.take();
        if let Some(job) = job {
            job.handle.abort();
            self.send(UiEvent::AnswerCancelled { id: job.id });
        }
    }

    /// Stream an AI answer. Returns the answer id, or None if it couldn't start.
    fn fire(self: &Arc<Self>, kind: AnswerKind, question: String, with_screen: bool, replaces: Option<u64>) -> Option<u64> {
        let trigger = Instant::now();
        let key = match self.answer_key() {
            Ok(k) => k,
            Err(message) => {
                self.send(UiEvent::Notice { level: "warn", message });
                return None;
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
            AnswerKind::Auto | AnswerKind::Manual | AnswerKind::Intro => prompts::suggest_reply(&transcript_text, &question),
            AnswerKind::Ask => prompts::direct_question(&transcript_text, &question, with_screen),
            AnswerKind::Screen => prompts::about_screen(&transcript_text),
        };
        self.send(UiEvent::AnswerStart {
            id,
            kind: kind.as_str(),
            question: question.clone(),
            replaces,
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
                context: prompts::context_block(&settings),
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
        Some(id)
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
                context: prompts::context_block(&settings),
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

    /// Write a fresh intro from the resume and keep it for instant use.
    pub async fn generate_intro(self: &Arc<Self>) -> Result<String, String> {
        let key = self.answer_key()?;
        let settings = self.settings();
        if settings.resume.trim().is_empty() {
            return Err("Add your resume first.".into());
        }
        let prompt = Prompt {
            system: prompts::SYSTEM.into(),
            context: prompts::context_block(&settings),
            user_text: prompts::intro(),
            image_b64: None,
        };
        let text = Answerer::new(self.http.clone(), &settings.model, key)
            .complete(&Self::options(&settings, "medium"), &prompt, false)
            .await
            .map_err(|e| e.to_string())?
            .trim()
            .to_string();
        let mut st = self.state.lock();
        // Only keep it if the resume and style didn't change meanwhile.
        if st.settings.intro_fingerprint() == settings.intro_fingerprint() {
            st.settings.intro = text.clone();
            st.settings.intro_source = settings.intro_fingerprint();
            let _ = settings::save(&self.config_dir, &st.settings);
        }
        Ok(text)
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

    fn starts(events: &[UiEvent]) -> Vec<(u64, String, Option<u64>)> {
        events
            .iter()
            .filter_map(|e| match e {
                UiEvent::AnswerStart { id, kind, replaces, .. } => Some((*id, kind.to_string(), *replaces)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn interim_question_becomes_pending_and_closed_statement_does_not_fire() {
        let (e, events) = engine();
        e.on_stt(transcript_ev(0, "so how does pricing work", false, false));
        assert!(e.state.lock().pending.is_some());
        e.on_stt(transcript_ev(0, "We shipped it last week.", true, true));
        assert!(e.state.lock().pending.is_none());
        let evs = events.lock();
        assert!(evs.iter().any(|ev| matches!(ev, UiEvent::Turn { .. })));
        assert!(starts(&evs).is_empty());
    }

    #[test]
    fn question_is_answered_when_they_pause() {
        let (e, _events) = engine();
        e.on_stt(transcript_ev(0, "Can you explain the activity lifecycle in Android?", true, true));
        let st = e.state.lock();
        let g = st.group.as_ref().unwrap();
        assert_eq!(g.answered.as_ref().unwrap().0, "Can you explain the activity lifecycle in Android?");
    }

    #[test]
    fn continuation_after_a_short_pause_merges_into_one_question() {
        let (e, _events) = engine();
        e.on_stt(transcript_ev(0, "Can you explain the activity lifecycle?", true, true));
        let first = e.state.lock().group.as_ref().unwrap().id;
        // They keep talking a moment later: same question, now longer.
        e.on_stt(transcript_ev(0, "Especially what happens on rotation and with fragments", true, true));
        let st = e.state.lock();
        let g = st.group.as_ref().unwrap();
        assert_eq!(g.id, first, "same group");
        assert_eq!(g.turns.len(), 2);
        assert!(g.answered.as_ref().unwrap().0.ends_with("with fragments"));
    }

    #[test]
    fn your_reply_starts_a_new_question() {
        let (e, _events) = engine();
        e.on_stt(transcript_ev(0, "What is a coroutine?", true, true));
        let first = e.state.lock().group.as_ref().unwrap().id;
        e.on_stt(transcript_ev(1, "So basically it's a lightweight thread managed by the runtime", true, true));
        e.on_stt(transcript_ev(0, "And how is it different from RxJava?", true, true));
        assert_ne!(e.state.lock().group.as_ref().unwrap().id, first);
    }

    #[test]
    fn your_own_questions_are_not_auto_answered() {
        let (e, _events) = engine();
        e.on_stt(transcript_ev(1, "What is your timeline for launch?", true, true));
        assert!(e.state.lock().group.is_none());
    }

    #[test]
    fn intro_question_is_answered_instantly_from_saved_intro() {
        let (e, events) = engine();
        {
            let mut st = e.state.lock();
            st.settings.resume = "Android engineer".into();
            st.settings.intro = "Hi, I'm Yash, an Android engineer…".into();
            st.settings.intro_source = st.settings.intro_fingerprint();
        }
        e.on_stt(transcript_ev(0, "Let's start. Tell me about yourself.", true, true));
        let evs = events.lock();
        assert_eq!(starts(&evs), vec![(1, "intro".to_string(), None)]);
        assert!(evs.iter().any(|ev| matches!(ev, UiEvent::AnswerDone { first_word_ms: Some(0), .. })));
    }
}
