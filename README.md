# NarenAI

**A fast, simple real-time copilot for calls on macOS and Windows.**
NarenAI listens to both sides of a call, transcribes them live, and shows a natural, first-person answer, drawn from your resume, the moment a question is finished. When the call ends it gives you a summary and honest feedback on your answers.

- **One button.** Paste two API keys and add your resume once, then press *Start listening*. Answers appear on their own when the other side finishes a question, and update by themselves if they keep talking.
- **Sounds like you.** Spoken answers are one natural paragraph under 100 words, practical rather than bookish, drawn from your resume; your 100-word intro is pre-written and shown instantly.
- **Coding answers in an editor view.** Problem, approach and intuition, then syntax-highlighted code with a comment on every line, then time and space complexity, in the language being discussed in the call.
- **Floating see-through panel.** Opens centred at 30% × 80% of the screen; resize it, move it, and set its opacity and text size. Always dark.
- **Fast.** Native Rust audio, a two-channel streaming transcript, instant answers as soon as a question ends, and a pre-warmed prompt cache. Each answer shows how long its first words took.
- **Live help, one click away.** Recap, Questions to ask, Fact check, and a typed Ask with *Think harder*. In Manual mode, every question they ask becomes a chip you can answer on its own.
- **Private by default.** No account and no NarenAI server, Deepgram's training opt-out on, OpenAI `store: false`, Pause and Clear during a call, auto-stop after 10 quiet minutes, and saved calls kept only on your computer for 30 days (or not at all). See [docs/PRIVACY.md](docs/PRIVACY.md).
- **Small.** Tauri shell with a Rust core. Keys live in the OS keychain and audio never touches the web layer.

<p>
  <img src="docs/screenshots/live.png" width="300" alt="Live interview answer on the see-through panel">
  <img src="docs/screenshots/notes.png" width="300" alt="Summary and feedback after the call">
</p>

> **New here?** [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md) walks you through downloading the installer, getting API keys and running a test call, step by step.
>
> **How NarenAI compares** with ParakeetAI's privacy page and Cluely's Live Insights, feature by feature: [docs/FEATURE_COMPARISON.md](docs/FEATURE_COMPARISON.md).

---

## Using NarenAI

1. **Connect your AI.** NarenAI uses your own keys. You pay providers directly, and keys are stored in Keychain / Credential Manager.
   - Deepgram (live transcription): console.deepgram.com
   - OpenAI (answers; GPT-6.1 Terra by default, fast and low cost): platform.openai.com
2. **Add your resume** (required): upload a PDF/Word file or paste it, and choose whether NarenAI remembers it. NarenAI writes your intro from it; adding a different resume starts fresh.
3. **Start listening** when your call starts. Then use:

| Action | macOS | Windows |
|---|---|---|
| Answer the last question now | ⌘⇧↩ | Ctrl+Shift+Enter |
| Show / hide NarenAI | ⌘⇧Space | Ctrl+Shift+Space |
| Switch Auto / Manual answers | ⌘⇧. | Ctrl+Shift+. |
| Answer now, when NarenAI is focused | Tab | Tab |
| Ask NarenAI | ⌘Enter | Ctrl+Enter |
| Clear the conversation so far | ⌘R | Ctrl+R |
| Stop a streaming answer | Esc | Esc |

During a call the panel shows the current answer, the last thing they said, a row of one-click helpers (**Recap**, **Questions to ask**, **Fact check**, **Ask…**, **Clear**), and the transcript, **Pause** and mic buttons. The **Auto / Manual** button at the top switches answering mode in one click. In **Manual** a big **Answer now** button appears; nothing is answered until you press it, and it then answers everything they asked since you last spoke, so long pauses mid-question don't trigger an early answer. Press **End** to finish, then **Generate Summary/Feedback** for a personal review (by your first name): summary, every question asked, what you did well, where you can improve, and a thank-you email to send. **Continue this call** picks up where you left off, and **Past calls** lets you reread, download or delete earlier calls. **Download now** writes it as a Word file to Downloads (Google Docs opens it directly); **Copy** copies it.

**Permissions on macOS:** the first time you start, macOS asks for *Microphone* and *System Audio Recording* access. Capturing the other side needs macOS 14.6 or later; on older versions NarenAI hears only your microphone and tells you so.

**Tip:** wear headphones. NarenAI filters out your mic picking up the other side's audio, but headphones give the cleanest transcript.

---

## How it's built

```
┌──────────────────────── Tauri 2 window (React, strict CSP) ────────────────────────┐
│ Onboarding · Live view · Feedback · Past calls · Settings ← events / 22 commands   │
└────────────────────────────────────────────┬───────────────────────────────────────┘
                                             │  no audio, no keys, no network here
┌────────────────────────────── Rust core (src-tauri/src) ───────────────────────────┐
│ audio/    cpal capture: system output (WASAPI loopback / Core Audio tap) + mic      │
│           → mono → windowed-sinc low-pass + resample to 16 kHz in the callback      │
│ mixer     40 ms wall-clock frames, ch0 = them, ch1 = you; jitter + drift control    │
│ stt       Deepgram nova-3 WebSocket, multichannel (exact speaker attribution),      │
│           500 ms endpointing, auto-reconnect with audio replay; silence skipped    │
│ transcript turns from interim/final/speech_final; mic-echo suppression            │
│ detector  question detection (conservative)                                         │
│ engine    answers when a question ends; merges only true continuations;         │
│           a new question always starts fresh; one active answer, cancellable     │
│ llm       Answerer: OpenAI Chat Completions or Claude Messages, raw HTTP/SSE:      │
│           streaming,                                                                │
│           cached system+context prefix, pre-warm (max_tokens: 0) at start and       │
│           every 4.5 min, refusal fallbacks, one retry on transient errors           │
│ history   saved calls (local only), retention clean-up, safe delete                 │
│ secrets   OS keychain        settings  JSON in app config dir                       │
└─────────────────────────────────────────────────────────────────────────────────────┘
```

### Latency design
Time-to-answer in this category is dominated by end-of-speech detection and the model's time to first token, not the UI framework. NarenAI attacks both:

| Stage | What NarenAI does |
|---|---|
| Capture → STT | Resampled natively in the audio callback; 40 ms frames over a persistent WebSocket. No base64, no JS in the audio path. |
| End of speech | 500 ms endpointing (long enough that a mid-sentence pause doesn't split a question), with `UtteranceEnd` as a backstop. The answer starts the moment the question ends. A follow-on fragment within 2 s ("…especially on rotation") re-answers the whole question; a new complete question always gets its own answer. |
| First token | Effort `low` for live answers. The system prompt plus your context form a cached prefix that is pre-warmed at session start and kept warm, and HTTP connections are reused. On OpenAI, live answers use `reasoning_effort: none` on Terra and Luna (`low` on Sol and Astra), and the instructions plus your context are sent as the opening `developer` messages so OpenAI's automatic prompt cache reuses them. Optional *Turbo* uses the provider's fast mode (about 2× price). |
| Render | Text deltas stream straight into the card. Audio meters bypass React state, so the UI doesn't re-render 8 times a second. |

### Security
NarenAI applies the specific lessons from the public Cluely audit (see [`docs/COMPETITOR_ANALYSIS.md`](docs/COMPETITOR_ANALYSIS.md)):
- **Navigation lock:** the webview may only load NarenAI's own pages (`on_navigation`); new windows are denied.
- **No generic IPC bridge:** 22 explicit commands. The webview's capabilities are just events, two window controls and two allow-listed console URLs.
- **Model output can't navigate:** Markdown is rendered to React elements by a small parser that turns links into plain text.
- **Prompt-injection guard:** the system prompt treats the transcript as data, and the model is told never to output links.
- **Strict CSP** and a frozen prototype. Keys stay in the keychain and in Rust.

### Deliberately not included
NarenAI is a visible assistant. It does **not** hide itself from screen sharing, the Dock/taskbar or Activity Monitor, and it doesn't try to evade proctoring or interview-integrity checks. Those features are what several competitors sell. They create legal and platform risk (fraud, terms violations, notarization and anti-virus problems) and they aren't needed for meetings, sales or support. The idle screen reminds users to tell others when they're transcribing.

---

## Development

Requirements: Node 22+, Rust (stable), and on Linux for development: `libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev libxdo-dev`.

```bash
npm install
npm run tauri dev        # run the desktop app with hot reload
npm run dev              # UI only, in a browser, with a scripted demo backend
                         #   http://localhost:1420/?demo=onboarding | idle | live | ended
```

Tests:

```bash
npm run typecheck && npm test                          # frontend: store, markdown, streaming pace, saved calls (26 tests)
cd src-tauri && cargo test                             # Rust: 82 unit + 8 integration tests
cargo clippy --all-targets -- -D warnings
```

The integration tests (`src-tauri/tests/network.rs`) run the real OpenAI and Claude streaming clients and the real Deepgram WebSocket client against local mock servers. They cover streaming, the request shape, retry on overload, auth and refusal errors, audio upload, the flush after `CloseStream`, and fail-fast on a bad key.

### Building installers
`.github/workflows/ci.yml` tests on Linux, then builds:
- **macOS** universal (Apple Silicon + Intel) `.dmg`, minimum macOS 13
- **Windows** x64 `.exe` (NSIS) + `.msi`, and an Arm64 `.exe`

To sign and notarize macOS builds, add these repository secrets: `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`. Windows code signing (e.g. Azure Trusted Signing) isn't wired up yet; unsigned installers trigger SmartScreen warnings.

Local release build: `npm run tauri build`.

---

## Status

What was verified while building this (on Linux):
- All Rust unit and integration tests and the frontend tests pass; clippy is clean with warnings as errors.
- The full Tauri app builds, launches, and loads its UI through the Rust backend under the strict CSP.
- Every screen was exercised in a browser against the demo backend, in light and dark mode and at the minimum window size, with no console errors.

Not yet verified (needs real hardware and keys):
- Live audio capture on macOS and Windows, including permission prompts and Core Audio tap behaviour.
- A real call through Deepgram and OpenAI or Claude, and end-to-end latency numbers.
- Signed and notarized builds.

## Roadmap
1. **Hosted mode:** an optional NarenAI account so users don't need API keys. A small backend would mint short-lived Deepgram tokens and proxy the AI provider with usage metering.
2. **Auto-update** with signed updates (`tauri-plugin-updater`), staged rollouts and a soft minimum version.
3. **macOS 13–14.5 system audio** through ScreenCaptureKit, and **per-app capture** (WASAPI process loopback) so NarenAI hears only the meeting app.
4. **Echo cancellation** on the mic channel for people on speakers.
6. **On-device transcription** option (Apple Silicon / NPU) for privacy and offline use.
7. Configurable shortcuts and a searchable session history.
