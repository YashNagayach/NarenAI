//! Session orchestration: audio → STT → transcript → question detection →
//! streamed suggestions, plus notes at the end of a call.

use std::collections::HashSet;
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
use crate::history::{self, PastCall};
use crate::prompts::{self, Action};
use crate::secrets::{Provider, Secrets};
use crate::settings::{self, Settings};
use crate::stt::{self, SttConfig, SttEvent, SttStatus};
use crate::transcript::{Speaker, Transcript, Turn};

/// Speech from the other side within this gap (and with no reply from you in
/// between) can continue the same question, e.g. "Explain X? … especially Y".
/// A new, complete question never merges into one that was already answered.
const MERGE_WINDOW: Duration = Duration::from_millis(2000);
/// A grown question gets a fresh answer unless it's this similar to the last one.
const SAME_QUESTION: f32 = 0.8;
/// Re-warm the prompt cache before its 5-minute TTL lapses during a call.
const KEEP_WARM_AFTER: Duration = Duration::from_secs(270);
/// Transcript sent with each live answer (most recent part).
const LIVE_CONTEXT_CHARS: usize = 8_000;
/// Transcript sent for end-of-call notes.
const NOTES_CONTEXT_CHARS: usize = 400_000;
/// With auto-stop on, stop listening after this long with nobody speaking.
const AUTO_STOP_AFTER: Duration = Duration::from_secs(10 * 60);
/// Detected questions offered as one-click chips in manual mode.
const MAX_PENDING: usize = 3;

/// A question they asked that hasn't been answered yet.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PendingQuestion {
    pub id: u64,
    pub text: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum UiEvent {
    Status { state: &'static str, message: Option<String> },
    /// Auto/manual answering was switched (from the UI or the shortcut).
    AutoAnswer { on: bool },
    /// Listening was paused or resumed: while paused no audio leaves the computer.
    Paused { on: bool },
    /// Questions they asked that haven't been answered yet (oldest first).
    Pending { questions: Vec<PendingQuestion> },
    /// "Clear": the transcript and answers so far were forgotten; the call goes on.
    ContextCleared,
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
    Action,
    Intro,
}

impl AnswerKind {
    fn as_str(self) -> &'static str {
        match self {
            AnswerKind::Auto => "auto",
            AnswerKind::Manual => "manual",
            AnswerKind::Ask => "ask",
            AnswerKind::Action => "action",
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


struct State {
    settings: Settings,
    transcript: Arc<Mutex<Transcript>>,
    live: Option<Live>,
    answer: Option<AnswerJob>,
    notes_task: Option<JoinHandle<()>>,
    next_id: u64,
    group: Option<Group>,
    next_group: u64,
    /// Highest transcript turn already covered by an answer.
    answered_through: u64,
    last_llm: Instant,
    session_started: Option<chrono::DateTime<chrono::Local>>,
    last_notes: String,
    /// Listening paused: neither side's audio is sent anywhere.
    paused: bool,
    /// Your microphone alone is paused.
    mic_muted: bool,
    /// When anyone last said something (for auto-stop).
    last_heard: Instant,
    /// Questions answered one by one from their chips.
    asked_turns: HashSet<u64>,
    /// The pending questions the UI last saw.
    pending_sent: Vec<PendingQuestion>,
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
        let purged = history::purge(&history::dir(&data_dir), settings.keep_days, std::time::SystemTime::now());
        if purged > 0 {
            log::info!("deleted {purged} saved calls older than {} days", settings.keep_days);
        }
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
                group: None,
                next_group: 0,
                answered_through: 0,
                last_llm: Instant::now(),
                session_started: None,
                last_notes: String::new(),
                paused: false,
                mic_muted: false,
                last_heard: Instant::now(),
                asked_turns: HashSet::new(),
                pending_sent: Vec::new(),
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
        let (rewarm, purge) = {
            let mut st = self.state.lock();
            let changed = st.settings.intro_fingerprint() != new.intro_fingerprint()
                || st.settings.model != new.model
                || st.settings.turbo != new.turbo;
            let purge = st.settings.keep_days != new.keep_days;
            st.settings = new.clone();
            (changed && st.live.is_some(), purge)
        };
        if purge {
            history::purge(&self.history_dir(), new.keep_days, std::time::SystemTime::now());
        }
        if rewarm {
            self.prewarm();
        }
        Ok(new)
    }

    // ----- session lifecycle -------------------------------------------------

    /// Start listening. `continue_call` keeps the transcript of the call that
    /// just ended, so a call that carries on doesn't lose its context.
    pub fn start_session(self: &Arc<Self>, continue_call: bool) -> Result<(), String> {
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
            let resume = continue_call && !st.transcript.lock().is_empty() && st.session_started.is_some();
            if resume {
                let mut t = st.transcript.lock();
                t.close(Speaker::Them);
                t.close(Speaker::You);
            } else {
                st.transcript = Arc::new(Mutex::new(Transcript::new()));
                st.answered_through = 0;
                st.asked_turns.clear();
                st.session_started = Some(chrono::Local::now());
            }
            st.group = None;
            st.last_notes.clear();
            st.paused = false;
            st.mic_muted = false;
            st.last_heard = Instant::now();
            st.pending_sent.clear();
            (st.settings.clone(), resume)
        };
        let (settings, resumed) = settings;
        if !resumed {
            self.send(UiEvent::TranscriptCleared);
        }
        self.send(UiEvent::Paused { on: false });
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
            language: settings.call_language.clone(),
            key_terms: Vec::new(),
            endpoint: stt::DEEPGRAM_URL.into(),
            opt_out_of_training: settings.opt_out_of_training,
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
        self.send(UiEvent::Status { state: "idle", message: None });
    }

    pub fn set_muted(&self, muted: bool) {
        let mut st = self.state.lock();
        st.mic_muted = muted;
        Self::apply_mutes(&st);
    }

    /// Pause or resume listening to both sides. While paused nothing is
    /// captured into the stream, so no audio leaves the computer.
    pub fn set_paused(&self, on: bool) {
        {
            let mut st = self.state.lock();
            if st.live.is_none() {
                return;
            }
            st.paused = on;
            st.last_heard = Instant::now();
            Self::apply_mutes(&st);
        }
        self.send(UiEvent::Paused { on });
    }

    fn apply_mutes(st: &State) {
        if let Some(live) = &st.live {
            let mut m = live.mixer.lock();
            m.set_muted(Source::Them, st.paused);
            m.set_muted(Source::You, st.paused || st.mic_muted);
        }
    }

    /// Forget the transcript and answers so far; the call carries on.
    pub fn clear_context(&self) {
        self.cancel_answer();
        {
            let mut st = self.state.lock();
            st.transcript = Arc::new(Mutex::new(Transcript::new()));
            st.group = None;
            st.answered_through = 0;
            st.asked_turns.clear();
            st.pending_sent.clear();
        }
        self.send(UiEvent::ContextCleared);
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
        if !update.turn.full_text().is_empty() {
            self.state.lock().last_heard = Instant::now();
        }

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
            if update.closed {
                self.publish_pending();
            }
            return;
        }
        // Answer only once they've finished speaking (the recogniser's
        // end-of-speech signal). Answering partial questions early caused an
        // answer to appear and then be replaced.
        if update.closed {
            self.on_group_paused(group_id, &text);
        }
    }

    /// Put a turn from the other side into the current question group (or a
    /// new one) and return the group's id and full text.
    fn add_to_group(&self, turn: &Turn) -> (u64, String) {
        let mut st = self.state.lock();
        let now = Instant::now();
        let standalone_question = is_question(&turn.full_text());
        // A complete new question after one we've already answered is its own
        // question, even if it arrives quickly and you haven't spoken yet.
        let split = st.group.as_mut().is_some_and(|g| {
            let later_turn = g.turns.first().is_some_and(|first| *first != turn.id);
            if g.turns.contains(&turn.id) && later_turn && g.answered.is_some() && standalone_question {
                g.turns.retain(|id| *id != turn.id);
                true
            } else {
                false
            }
        });
        let joins = !split
            && st.group.as_ref().is_some_and(|g| {
                g.turns.contains(&turn.id)
                    || (!g.sealed
                        && now.duration_since(g.last_activity) <= MERGE_WINDOW
                        && !(g.answered.is_some() && standalone_question))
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
            {
                let mut st = self.state.lock();
                if let Some(max) = st.group.as_ref().and_then(|g| g.turns.iter().max().copied()) {
                    st.answered_through = st.answered_through.max(max);
                }
            }
            let id = self.answer_question(AnswerKind::Auto, text.to_string(), replaces);
            self.remember_answer(group_id, id);
        }
        self.publish_pending();
    }

    /// Questions they asked (closed turns) since the last answer that
    /// haven't been answered one by one: the chips shown in manual mode.
    fn pending_questions(&self) -> Vec<PendingQuestion> {
        let st = self.state.lock();
        let t = st.transcript.lock();
        let mut out: Vec<PendingQuestion> = t
            .turns()
            .iter()
            .rev()
            .take_while(|turn| turn.id > st.answered_through)
            .filter(|turn| turn.speaker == Speaker::Them && !turn.open && !st.asked_turns.contains(&turn.id))
            .filter_map(|turn| {
                let text = turn.full_text();
                (is_question(&text) || is_intro_question(&text)).then_some(PendingQuestion { id: turn.id, text })
            })
            .take(MAX_PENDING)
            .collect();
        out.reverse();
        out
    }

    /// Tell the UI about pending questions when the list changes.
    fn publish_pending(&self) {
        let questions = self.pending_questions();
        {
            let mut st = self.state.lock();
            if st.pending_sent == questions {
                return;
            }
            st.pending_sent = questions.clone();
        }
        self.send(UiEvent::Pending { questions });
    }

    /// Answer one detected question (a chip), whatever else is pending.
    pub fn answer_turn(self: &Arc<Self>, turn_id: u64) {
        let text = {
            let mut st = self.state.lock();
            let text = st
                .transcript
                .lock()
                .turns()
                .iter()
                .find(|t| t.id == turn_id)
                .map(|t| t.full_text())
                .filter(|t| !t.is_empty());
            if text.is_some() {
                st.asked_turns.insert(turn_id);
            }
            text
        };
        if let Some(q) = text {
            self.answer_question(AnswerKind::Manual, q, None);
        }
        self.publish_pending();
    }

    fn remember_answer(&self, group_id: u64, answer_id: Option<u64>) {
        if let Some(g) = self.state.lock().group.as_mut().filter(|g| g.id == group_id) {
            if let Some((_, id)) = g.answered.as_mut() {
                *id = answer_id;
            }
        }
    }

    fn on_tick(self: &Arc<Self>) {
        let (warm, quiet) = {
            let st = self.state.lock();
            let live = st.live.is_some();
            (
                live && st.last_llm.elapsed() >= KEEP_WARM_AFTER,
                live && st.settings.auto_stop && !st.paused && st.last_heard.elapsed() >= AUTO_STOP_AFTER,
            )
        };
        if quiet {
            self.stop_session();
            self.send(UiEvent::Notice {
                level: "info",
                message: "Stopped listening: nobody has spoken for 10 minutes.".into(),
            });
            return;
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
        self.fire(kind, question, replaces)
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

    /// Everything the other side said since you last spoke and since the last
    /// answer, however long they paused in between: the question to answer
    /// when you press Answer now. Returns the text and the last turn it covers.
    fn unanswered_question(&self) -> Option<(String, u64)> {
        let st = self.state.lock();
        let t = st.transcript.lock();
        let mut parts: Vec<(u64, String)> = Vec::new();
        for turn in t.turns().iter().rev() {
            if turn.id <= st.answered_through {
                break;
            }
            match turn.speaker {
                // A real reply from you ends the question; a stray word doesn't.
                Speaker::You if word_count(&turn.full_text()) >= 3 => break,
                Speaker::You => continue,
                Speaker::Them => {
                    let text = turn.full_text();
                    if !text.is_empty() {
                        parts.push((turn.id, text));
                    }
                }
            }
        }
        let last = parts.first()?.0;
        parts.reverse();
        Some((parts.into_iter().map(|(_, t)| t).collect::<Vec<_>>().join(" "), last))
    }

    /// "Answer now": answer everything they've asked since you last spoke.
    /// Pressed again with nothing new, it re-answers the latest question.
    pub fn answer_now(self: &Arc<Self>) {
        let fresh = self.unanswered_question();
        let question = match fresh {
            Some((q, last)) => {
                let mut st = self.state.lock();
                st.answered_through = st.answered_through.max(last);
                Some(q)
            }
            None => {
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
            }
        };
        match question {
            Some(q) => {
                self.answer_question(AnswerKind::Manual, q, None);
                self.publish_pending();
            }
            None => self.send(UiEvent::Notice {
                level: "info",
                message: "Nothing to answer yet. NarenAI answers what the other side just said.".into(),
            }),
        }
    }

    /// Switch between automatic and manual answering, and tell the UI.
    pub fn set_auto_answer(&self, on: bool) -> Settings {
        let settings = {
            let mut st = self.state.lock();
            st.settings.auto_answer = on;
            st.settings.clone()
        };
        if let Err(e) = settings::save(&self.config_dir, &settings) {
            log::warn!("couldn't save settings: {e}");
        }
        self.send(UiEvent::AutoAnswer { on });
        settings
    }

    pub fn toggle_auto_answer(&self) {
        let on = !self.state.lock().settings.auto_answer;
        self.set_auto_answer(on);
    }

    /// A typed question. `think_harder` gives the model more reasoning time
    /// (slower, better for tricky or coding questions).
    pub fn ask(self: &Arc<Self>, text: String, think_harder: bool) {
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let q = text.clone();
        self.fire_with(AnswerKind::Ask, text, None, !think_harder, move |t| prompts::direct_question(t, &q));
    }

    /// One-click help: recap, questions to ask, fact check.
    pub fn quick_action(self: &Arc<Self>, action: Action) {
        let empty = self.state.lock().transcript.lock().is_empty();
        if empty {
            self.send(UiEvent::Notice {
                level: "info",
                message: "Nothing has been said yet.".into(),
            });
            return;
        }
        // Fact-checking benefits from a little more reasoning.
        let live = action != Action::FactCheck;
        self.fire_with(AnswerKind::Action, action.label().into(), None, live, move |t| prompts::action(action, t));
    }

    pub fn cancel_answer(&self) {
        let job = self.state.lock().answer.take();
        if let Some(job) = job {
            job.handle.abort();
            self.send(UiEvent::AnswerCancelled { id: job.id });
        }
    }

    /// Stream a suggested reply. Returns the answer id, or None if it couldn't start.
    fn fire(self: &Arc<Self>, kind: AnswerKind, question: String, replaces: Option<u64>) -> Option<u64> {
        let q = question.clone();
        self.fire_with(kind, question, replaces, true, move |t| prompts::suggest_reply(t, &q))
    }

    /// Stream an AI answer whose request is built from the recent transcript.
    /// `live`: lowest-latency reasoning; otherwise a little more thinking.
    fn fire_with(
        self: &Arc<Self>,
        kind: AnswerKind,
        question: String,
        replaces: Option<u64>,
        live: bool,
        make_request: impl FnOnce(&str) -> String,
    ) -> Option<u64> {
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

        let user_text = make_request(&transcript_text);
        self.send(UiEvent::AnswerStart {
            id,
            kind: kind.as_str(),
            question: question.clone(),
            replaces,
        });

        let this = self.clone();
        let handle = async_runtime::spawn(async move {
            let prompt = Prompt {
                system: prompts::SYSTEM.into(),
                context: prompts::context_block(&settings),
                user_text,
                image_b64: None,
            };
            let answerer = Answerer::new(this.http.clone(), &settings.model, key);
            let mut first: Option<Duration> = None;
            let emit = this.emit.clone();
            let result = answerer
                .stream(&Self::options(&settings, "low"), &prompt, live, |t| {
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

    // ----- saved calls -------------------------------------------------------

    fn history_dir(&self) -> PathBuf {
        history::dir(&self.data_dir)
    }

    pub fn list_calls(&self) -> Vec<PastCall> {
        history::list(&self.history_dir())
    }

    pub fn read_call(&self, id: &str) -> Result<String, String> {
        history::read(&self.history_dir(), id)
    }

    pub fn delete_call(&self, id: &str) -> Result<(), String> {
        history::delete(&self.history_dir(), id)
    }

    pub fn delete_all_calls(&self) -> usize {
        history::delete_all(&self.history_dir())
    }

    /// Write the transcript (and notes, if any) to a Markdown file, unless
    /// saving calls is turned off.
    fn save_session(&self) -> Option<String> {
        let (started, transcript, notes) = {
            let st = self.state.lock();
            if !st.settings.save_history {
                return None;
            }
            let t = st.transcript.lock();
            if t.is_empty() {
                return None;
            }
            (st.session_started?, t.render_all(), st.last_notes.clone())
        };
        let dir = self.history_dir();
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
    let mut gate = mixer::SilenceGate::new();
    while !stop.load(Ordering::Relaxed) {
        let out = {
            let mut m = mixer.lock();
            while let Ok(c) = chunk_rx.try_recv() {
                m.push(c.source, &c.samples);
            }
            m.tick()
        };
        // Only audio around speech goes to Deepgram (billed per audio minute);
        // long silences are held back. The STT keep-alive holds the line open.
        for frame_bytes in gate.process(mixer::to_le_bytes(&out.pcm), out.levels) {
            match audio_tx.try_send(frame_bytes) {
                Ok(()) => {}
                Err(mpsc::error::TrySendError::Full(_)) => log::warn!("STT backlog; dropping a frame"),
                Err(mpsc::error::TrySendError::Closed(_)) => return,
            }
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
    fn nothing_is_answered_while_they_are_still_speaking() {
        let (e, _events) = engine();
        e.on_stt(transcript_ev(0, "so how does pricing work", false, false));
        e.on_stt(transcript_ev(0, "so how does pricing work for", false, false));
        assert!(e.state.lock().group.as_ref().unwrap().answered.is_none());
    }

    #[test]
    fn closed_statement_does_not_fire() {
        let (e, events) = engine();
        e.on_stt(transcript_ev(0, "We shipped it last week.", true, true));
        let evs = events.lock();
        assert!(evs.iter().any(|ev| matches!(ev, UiEvent::Turn { .. })));
        assert!(starts(&evs).is_empty());
        assert!(e.state.lock().group.as_ref().unwrap().answered.is_none());
    }

    #[test]
    fn a_new_question_right_after_an_answered_one_is_separate() {
        let (e, _events) = engine();
        e.on_stt(transcript_ev(0, "Can you explain the activity lifecycle?", true, true));
        let first = e.state.lock().group.as_ref().unwrap().id;
        // Back-to-back question, no reply from you, within the merge window.
        e.on_stt(transcript_ev(0, "What is the difference between Compose and XML?", true, true));
        let st = e.state.lock();
        let g = st.group.as_ref().unwrap();
        assert_ne!(g.id, first);
        assert_eq!(g.answered.as_ref().unwrap().0, "What is the difference between Compose and XML?");
    }

    #[test]
    fn a_question_that_starts_as_a_fragment_is_split_out_once_complete() {
        let (e, _events) = engine();
        e.on_stt(transcript_ev(0, "Can you explain the activity lifecycle?", true, true));
        let first = e.state.lock().group.as_ref().unwrap().id;
        // First interim is too short to look like a question, so it joins…
        e.on_stt(transcript_ev(0, "What is", false, false));
        assert_eq!(e.state.lock().group.as_ref().unwrap().id, first);
        // …then grows into a full question and moves to its own group.
        e.on_stt(transcript_ev(0, "What is the difference between Compose and XML?", true, true));
        let st = e.state.lock();
        let g = st.group.as_ref().unwrap();
        assert_ne!(g.id, first);
        assert_eq!(g.turns.len(), 1);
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
    fn manual_mode_collects_a_question_asked_with_long_pauses() {
        let (e, events) = engine();
        e.set_auto_answer(false);
        // Three separate pauses: each part closes its own turn.
        e.on_stt(transcript_ev(0, "Tell me about", true, true));
        e.on_stt(transcript_ev(0, "the caching layer in your payments app", true, true));
        e.on_stt(transcript_ev(0, "and how you invalidated it.", true, true));
        assert!(starts(&events.lock()).is_empty(), "manual mode never answers by itself");
        let (q, _) = e.unanswered_question().unwrap();
        assert_eq!(q, "Tell me about the caching layer in your payments app and how you invalidated it.");
        assert!(events.lock().iter().any(|ev| matches!(ev, UiEvent::AutoAnswer { on: false })));
    }

    #[test]
    fn answer_now_starts_after_your_reply_and_after_the_last_answer() {
        let (e, _events) = engine();
        e.set_auto_answer(false);
        e.on_stt(transcript_ev(0, "What is a coroutine?", true, true));
        e.on_stt(transcript_ev(1, "So basically it's a lightweight thread", true, true));
        e.on_stt(transcript_ev(0, "How does cancellation work?", true, true));
        assert_eq!(e.unanswered_question().unwrap().0, "How does cancellation work?");
        e.answer_now(); // no key in tests: it still marks the question as handled
        assert!(e.unanswered_question().is_none(), "nothing new to answer");
    }

    fn last_pending(events: &[UiEvent]) -> Option<Vec<String>> {
        events.iter().rev().find_map(|ev| match ev {
            UiEvent::Pending { questions } => Some(questions.iter().map(|q| q.text.clone()).collect()),
            _ => None,
        })
    }

    #[test]
    fn manual_mode_offers_each_question_as_a_chip() {
        let (e, events) = engine();
        e.set_auto_answer(false);
        e.on_stt(transcript_ev(0, "What is a coroutine?", true, true));
        e.on_stt(transcript_ev(0, "Okay, let me share my screen.", true, true));
        e.on_stt(transcript_ev(0, "How does cancellation work?", true, true));
        assert_eq!(
            last_pending(&events.lock()).unwrap(),
            vec!["What is a coroutine?", "How does cancellation work?"],
            "only questions, oldest first"
        );
        let first = e.pending_questions()[0].id;
        e.answer_turn(first);
        assert_eq!(last_pending(&events.lock()).unwrap(), vec!["How does cancellation work?"]);
        e.answer_now();
        assert_eq!(last_pending(&events.lock()).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn clear_forgets_the_conversation_so_far() {
        let (e, events) = engine();
        e.set_auto_answer(false);
        e.on_stt(transcript_ev(0, "What is a coroutine?", true, true));
        e.clear_context();
        assert!(events.lock().iter().any(|ev| matches!(ev, UiEvent::ContextCleared)));
        assert!(e.unanswered_question().is_none());
        assert!(e.state.lock().transcript.lock().is_empty());
    }

    #[test]
    fn calls_are_saved_only_when_history_is_on() {
        let (e, _events) = engine();
        e.on_stt(transcript_ev(0, "What is a coroutine?", true, true));
        e.state.lock().session_started = Some(chrono::Local::now());
        e.state.lock().settings.save_history = false;
        assert!(e.save_session().is_none());
        assert!(e.list_calls().is_empty());
        e.state.lock().settings.save_history = true;
        assert!(e.save_session().is_some());
        let calls = e.list_calls();
        assert_eq!(calls.len(), 1);
        assert!(e.read_call(&calls[0].id).unwrap().contains("Them: What is a coroutine?"));
        assert_eq!(e.delete_all_calls(), 1);
        assert!(e.list_calls().is_empty());
    }

    #[test]
    fn quick_actions_need_something_said_first() {
        let (e, events) = engine();
        e.quick_action(Action::Recap);
        assert!(events
            .lock()
            .iter()
            .any(|ev| matches!(ev, UiEvent::Notice { message, .. } if message.contains("Nothing has been said"))));
    }

    #[test]
    fn toggling_auto_answer_flips_the_setting() {
        let (e, _events) = engine();
        assert!(e.settings().auto_answer);
        e.toggle_auto_answer();
        assert!(!e.settings().auto_answer);
        e.toggle_auto_answer();
        assert!(e.settings().auto_answer);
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
