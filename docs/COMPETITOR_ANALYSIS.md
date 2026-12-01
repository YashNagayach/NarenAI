# Competitor Technology Architecture Assessment
## ParakeetAI · HuddleMate · Cluely · Whis-AI

**Assessment date:** 1 December 2026
**Purpose:** Evidence-based architecture comparison to inform an independently implemented, high-performance Windows and macOS AI assistant.
**Scope rule:** Public documentation and public web content only. No access controls bypassed, no credentials extracted, no proprietary code copied. Short quotations from vendor or researcher pages are used for evidence only.

---

## 0. Executive summary

| | **Cluely** | **ParakeetAI** | **Whis-AI** | **HuddleMate** |
|---|---|---|---|---|
| Desktop framework | **Electron** (confirmed by a third-party security audit) | Probably Electron (inferred from Chromium-style capture behaviour) | Unknown | Unknown |
| Frontend | React + react-markdown (confirmed) | Next.js web app; desktop UI unknown | Plain HTML + Tailwind (website only) | Framer (marketing site); web app at `app.huddlemate.ai` |
| Native code | macOS native recorder and mic monitor behind IPC (confirmed); language unknown | Native capture-exclusion and audio capture (stated); language unknown | OS-level capture exclusion (stated) | Capture exclusion (stated) |
| System audio, macOS | Native recorder producing **24 kHz mono PCM16** (strong evidence) | **Core Audio system-audio capture on macOS 14.2+**, display capture before 14.2 (vendor-stated) | "System audio" toggle (stated) | "Listens privately on device" (stated) |
| System audio, Windows | `getDisplayMedia` loopback (third-party claim) | Display capture (vendor-stated) | Unknown | Unknown |
| Speech-to-text | **Deepgram** (`@deepgram/sdk`, confirmed as of mid-2025) | **Speechmatics** streaming (vendor privacy notice) | Unknown | Unknown |
| LLM providers | Unknown (not disclosed) | **OpenAI, Google, Anthropic, Cerebras**; Pinecone for RAG (vendor privacy notice) | **GPT-4o + Gemini 2.0** (pricing page) | Unknown ("AI service providers") |
| Packaging | Windows `.exe` via `api.v2.cluely.com` redirect; macOS app | One Windows `.exe` for x64 + Arm64; one universal macOS `.dmg` | Separate macOS Apple Silicon, macOS Intel and Windows builds | Not determined |
| Update model | Unknown | Forced-update capable ("once an update becomes required the app stops working") | Unknown | Unknown |
| Claimed latency | 300 ms transcription | "124 ms" (UI mock-up) | "<2 s" answer | "<1 s" (third-party) |

**Overall conclusion.** Where the evidence exists, this category runs on Electron plus a thin native layer for audio capture and window behaviour, with **cloud** streaming STT and **cloud** LLMs. None of the four products shows evidence of on-device ASR or on-device LLM inference. Their real latency comes from network STT finalisation and LLM time-to-first-token, not from the UI framework. The best opening for a new product is therefore:

1. A **native (Rust/C++) audio core** with OS-native loopback capture.
2. **Local VAD** and endpointing.
3. **Speculative LLM prefetch** on partial transcripts.
4. A **lightweight shell**: Tauri 2, or fully native if you have the team for it.
5. Security hardening that at least one competitor demonstrably lacked.

---

## 1. Methodology, legal posture and limitations

### 1.1 What was done
| Step | Result |
|---|---|
| Fetched the REA toolkit source (`github.com/morluto/rea`, commit `eeba69c`) | OK. The README describes `analyze-javascript-application` for extracted Electron/ASAR apps. |
| Installed the REA CLI (`npm install rea-agents`) | **Blocked.** The session's permission policy denied the install as "Unauthorized Access". No workaround was attempted. |
| Fetched the official vendor websites, download pages, privacy policies and terms | OK, after the four vendor domains were added to the network allowlist. |
| Downloaded official installers for static analysis | **Not performed.** Cluely's installer host (`api.v2.cluely.com`) is outside the allowlist. The permission policy also blocked a call to Whis-AI's backend API. Given those denials and the licence terms below, no binaries were obtained. |
| Read the Hacktron security research on Cluely (published 14 Feb 2026, analysis from July 2025) | OK. This is the **only source of first-hand static-analysis evidence** in this report, and it was produced by an independent third party. |
| Web search for secondary sources (reviews, clones, reverse-engineering READMEs) | Used for corroboration only; labelled as low confidence. |

### 1.2 Licence and terms review (whether inspection is permitted)
| Vendor | Relevant term | Implication |
|---|---|---|
| **ParakeetAI** | Terms §: *"Except as permitted by applicable law, decipher, decompile, disassemble, or reverse engineer any of the software comprising or in any way making up a part of the Services."* | Static analysis of the binary is **contractually prohibited** unless a statutory exception applies (for example, EU Software Directive Art. 6 interoperability). Get legal advice before any binary inspection. |
| **Cluely** | A keyword search of the published Terms found no explicit reverse-engineering clause. The Terms do cover AI features and training on Free/Pro customer data. | This does **not** establish permission. A licence agreement shipped with the installer may differ. Get legal advice. |
| **HuddleMate** (Softground, Inc.) | Terms restrict modifying, creating derivative works from or exploiting "HuddleMate Content". | Treat it as restrictive. |
| **Whis-AI** | Terms page not retrieved. | Unknown. |

**Recommendation:** If deeper inspection is wanted, do it on a machine you control, against installers you obtained legitimately, after a legal review per jurisdiction, and limit it to **metadata** (framework version files, `Info.plist`, `package.json` dependency names, code-signing details). Don't read or reuse proprietary logic. Section 9 includes a checklist for that.

### 1.3 Confidence scale used
- **High:** stated by the vendor in its own documentation, or observed directly in first-hand technical analysis.
- **Medium:** a strong inference from vendor-stated behaviour that matches a specific, documented platform mechanism.
- **Low:** third-party claims, marketing copy, or inference from indirect signals.

---

## 2. Cluely

### 2.1 Evidence
| # | Finding | Source | Confidence |
|---|---|---|---|
| C1 | "Cluely is an **Electron-based** desktop app that acts as an AI overlay." | Hacktron, *Turning Cluely into Malware*, 14 Feb 2026 (analysis of the July 2025 build) | **High** (for mid-2025) |
| C2 | "Standard Electron app with a **React** frontend, using **react-markdown** to render AI responses and **@deepgram/sdk** for real-time transcription." | Hacktron | **High** (for mid-2025) |
| C3 | Preload loaded from `../preload/index.cjs`, and the main process is minified (`class de`). This is the output layout of a Vite-style bundler such as **electron-vite**. | Hacktron code excerpts | Medium |
| C4 | IPC channels: `capture-screenshot`, `mac-set-native-recorder-enabled` (with a `useV2` flag), `mac-set-mic-monitor-enabled`, `mac-native-recorder-data`. | Hacktron | **High** |
| C5 | Native recorder streams **base64 PCM** to the renderer. The researchers' PoC decodes it as **24,000 Hz, mono, 16-bit**. | Hacktron PoC (`encodeWAV(pcmData, 24000, 1, 16)`) | **High** that this is the native output format |
| C6 | `useV2` indicates two native recorder implementations coexisted. One plausibility is ScreenCaptureKit vs Core Audio taps; that part is inference. | Hacktron | Low (inference) |
| C7 | Security defects in the mid-2025 build: main window **lacked a `will-navigate` guard**; preload exposed `send`/`invoke`/`on` with **no channel allowlist**; renderer **not sandboxed**. Hacktron reports a silent patch later. | Hacktron | **High** (historical) |
| C8 | Windows audio uses `getDisplayMedia` with loopback audio (the "1×1-video trick"). Ships **Silero VAD (ONNX)**. Version analysed: **Windows client v2.0.199**. | `MrBri-an/Cluely---reverse-engineered` README | Low (third party; unverified) |
| C9 | macOS helper might be `audiotee` (MIT, Core Audio taps, macOS 14.2+, PCM to stdout, supports 24 kHz). AudioTee's own README does **not** mention Cluely. | Same README; `makeusabrew/audiotee` README | Low |
| C10 | System requirements: macOS 10.15+ (Intel/Apple Silicon); **Windows 11, x64 only**; 500 MB disk; 8 GB RAM recommended. | cluely.com/download | High that the page says this; see C11 |
| C11 | Electron 33+ **does not run on macOS 10.15**. Either the requirements page is stale or the macOS build pins Electron ≤32. The page is probably stale. | Electron 33 release notes | Medium (contradiction noted) |
| C12 | Windows download: `https://api.v2.cluely.com/desktop-download/win/latest.exe`. This is a server-side "latest" redirect, so builds are versioned behind an API. | cluely.com/download page source | High |
| C13 | Website: Next.js behind Cloudflare. iOS app exists (App Store id 6755442775). Claims: **300 ms** transcription response, **12+ languages**, 95% accuracy. Hotkey Cmd/Ctrl+Enter for "Assist". | cluely.com | High that these are claims |
| C14 | Terms: on Free and Pro tiers, Cluely may use Customer Data to train its own and its sub-processors' models. Privacy policy lists "audio transcription providers and processors" without naming them. Payments via Stripe. | cluely.com/terms, /privacy-policy | High |

### 2.2 Inferred architecture (Cluely)
```
┌──────────── Electron app (React, react-markdown) ──────────────┐
│ Renderer(s): overlay window + main window                        │
│   ▲ IPC (contextBridge 'electron' → ipcRenderer)                  │
│ Main process (Node, bundled/minified)                             │
│   ├─ capture-screenshot → screen grab → base64 → renderer         │
│   ├─ macOS native recorder (v1/v2) → PCM16 24 kHz mono chunks     │
│   ├─ mic monitor                                                  │
│   └─ Windows: getDisplayMedia loopback (3rd-party claim)          │
│ @deepgram/sdk ──WebSocket──► Deepgram streaming STT               │
│ LLM calls ──HTTPS/SSE──► Cluely backend (providers undisclosed)    │
└──────────────────────────────────────────────────────────────────┘
```
Audio is base64-encoded over Electron IPC, which adds roughly a third to the payload and costs a copy. At 24 kHz × 16-bit mono (48 KB/s) that is negligible for throughput, but it does show that audio crosses the process boundary through JS (see §6).

---

## 3. ParakeetAI

ParakeetAI publishes the most detailed technical and data-flow documentation of the four products.

### 3.1 Evidence
| # | Finding | Source | Confidence |
|---|---|---|---|
| P1 | **STT: Speechmatics.** "Your microphone or call audio is **streamed to Speechmatics**, which returns a transcript." | parakeet-ai.com/privacy-policy | **High** |
| P2 | **Custom vocabulary:** Speechmatics "receives a short list of [names and specialist terms] … chosen by a model served by OpenAI, or by Google if that model is unavailable." | Privacy policy | **High** |
| P3 | **Speaker identification:** an optional voice profile → Speechmatics derives a "voice signature" sent at the start of each call. | Privacy policy | **High** |
| P4 | **LLM routing:** the answer model is user-selected and served by **OpenAI, Google, Anthropic or Cerebras**. The default model is A/B tested against OpenAI. Images go to Google when the chosen model has no vision. Titles and summaries use OpenAI with Google as fallback. Multi-provider failover is used throughout. | Privacy policy | **High** |
| P5 | **RAG:** "Documents … are split into passages that are embedded, stored and searched through **Pinecone**, in a partition reserved for your account." | Privacy policy | **High** |
| P6 | **Client-side preprocessing:** PDFs are turned into page images **on the device** before upload. | Privacy policy | **High** |
| P7 | **Mock interview:** "processed by OpenAI, which also voices the interviewer", plus Speechmatics transcription. This suggests a speech-to-speech/realtime OpenAI model. | Privacy policy | High (provider); Medium (realtime API) |
| P8 | **Backend stack:** Vercel (hosting), Neon (Postgres), Inngest (background jobs), Mixpanel, Sentry, Fingerprint, Cloudflare R2, AWS (in-call images), UploadThing, Postmark, Stripe, RevenueCat, Slack. | Privacy policy | **High** |
| P9 | **Audio/screen capture:** "The desktop app **captures a display** … on Windows and on macOS before 14.2. On **macOS 14.2 or later it only records system audio**, and Screen Recording is only for Screenshot." | parakeet-ai.com/download FAQ | **High** (behaviour) |
| P10 | P9 matches **Chromium/Electron's** capture model exactly: system audio comes via display-capture loopback on Windows and older macOS, and Electron 39+ uses the **Core Audio Tap API by default on macOS 14.2+**. This is the main reason to conclude ParakeetAI's desktop app is **Electron-based**. A native app built on ScreenCaptureKit plus WASAPI would not need display capture on Windows at all. | Electron desktopCapturer docs; P9 | **Medium** |
| P11 | "No virtual microphone or audio driver is added." Capture is from the device's own output and microphone. | parakeet-ai.com/private | High |
| P12 | **Packaging:** Windows 10+ on **x64 or Arm64, "One installer covers both"** (`.exe`). macOS 13+ on Apple Silicon or Intel, **"One app covers both"** (universal `.dmg`, drag to Applications). | /download | **High** |
| P13 | A single multi-architecture Windows `.exe` is a built-in feature of **electron-builder's NSIS target**. That is consistent with P10. | inference | Low–Medium |
| P14 | **Update policy:** "An older Mac keeps the version it has but gets no more updates, and once an update becomes **required** the app stops working there." So there is a server-enforced minimum version. A macOS 13 floor matches Electron's announced move to macOS 13+ (Electron 44), but that link is speculative. | /download; Electron breaking-changes | High (policy); Low (cause) |
| P15 | **Auth:** browser-based sign-in ("your browser opens to finish, and the app carries on"), served by `/auth/desktop`. This is an OAuth/deep-link handoff. | /download; homepage links | High |
| P16 | **Web version:** desktop Chrome only. It hears the call through a shared **tab** (`getDisplayMedia` tab audio). | /download | High |
| P17 | Website is **Next.js** (`/_next/static/immutable/...`) on Vercel. | Page source; P8 | High |
| P18 | Window behaviour: hidden from screen capture (an OS capture-exclusion flag), no Dock, taskbar, Alt+Tab or Mission Control presence, blank process name and icon, cursor kept as default arrow. | /download, /private | High (claims) |
| P19 | Company: ParakeetAI d.o.o., Ljubljana, Slovenia. | Privacy policy | High |

### 3.2 Inferred architecture (ParakeetAI)
```
Desktop app (probably Electron, universal macOS / multi-arch Win installer)
 ├─ Capture: macOS ≥14.2 Core Audio tap │ Win & macOS<14.2 display-capture loopback │ mic
 ├─ ──WebSocket──► Speechmatics RT (custom vocab from LLM, speaker voice signature)
 ├─ Question detection ("Auto Answer") → backend
 └─ Screenshot on demand (local until user sends)
Backend (Vercel + Neon + Inngest)
 ├─ LLM router: OpenAI | Google | Anthropic | Cerebras (+ fallbacks, A/B tests)
 ├─ Pinecone RAG over user documents
 └─ R2 / AWS object storage
```
**What stands out:** Cerebras is offered for very fast token generation, an LLM picks the vocabulary hints sent to STT, and providers fail over to one another. This is the most mature pipeline of the four.

---

## 4. Whis-AI

| # | Finding | Source | Confidence |
|---|---|---|---|
| W1 | Desktop apps for **Windows 10/11** and **macOS Intel and Apple Silicon** (separate `download-mac-arm` and `download-mac-intel` links, so **not a universal binary**). Linux "coming soon". Browser version for practice only. | whis-ai.com, /index3.html | **High** |
| W2 | "Powered by **GPT-4o + Gemini 2.0**." | Pricing cards | Medium (marketing; may be dated) |
| W3 | STT provider **not disclosed**. | — | Unknown |
| W4 | Workflow: Cmd/Ctrl+L toggles system-audio listening; Cmd/Ctrl+J "app drops to 0% opacity, snaps … screenshot … and restores"; Cmd/Ctrl+Enter sends and streams the answer; Cmd/Ctrl+H hides the app. These are global hotkeys plus a full-screen capture that briefly hides its own window instead of using a capture-exclusion API for screenshots. | Homepage | High (stated) |
| W5 | Answers are streamed ("streams the … answer back"); claimed "<2 s answer speed". | Homepage | Medium |
| W6 | Website: static HTML + **Tailwind via CDN**, Google Identity Services sign-in, **Razorpay** payments (India-focused), API at `api.whis-ai.com`. Download links are fetched from a backend config endpoint or sent by email. | Page source | High |
| W7 | Usage metered at **10 h/month** with a "Ghost Timer". | Homepage | High |
| W8 | Desktop framework **unknown**. Separate per-architecture macOS builds are the default for Electron, Tauri and native alike, so this tells us nothing. | — | Unknown |

The product is explicitly marketed to evade **proctored assessments** (HackerRank) and interviewers. See §8.

---

## 5. HuddleMate (Softground, Inc.)

| # | Finding | Source | Confidence |
|---|---|---|---|
| H1 | Desktop and web app (`app.huddlemate.ai`). Feature matrix marks "Invisible to Screen Share", "Always On Top Overlay" and "Adjustable Transparency" as **desktop-only**. Also "Works in mobile". | huddlemate.ai/features, homepage | High |
| H2 | Listens to the conversation **and analyses the screen** ("Screen Analyzer for coding"). | Homepage | High (stated) |
| H3 | Per-minute billing ($9.99/hour; 5 free minutes per hour; purchased minutes never expire). | Homepage pricing | High |
| H4 | Privacy policy names **no** providers; it says only that AI service providers act as "Subprocessors". | /privacy-policy | High (absence) |
| H5 | Marketing site built with **Framer**; assets on `assets.huddlemate.ai`. | Page source | High |
| H6 | "Response latency under 1 second." | lastroundai.com (third party) | Low |
| H7 | Desktop framework, STT and LLM providers, OS versions and packaging: **not determined**. The download link on the public site points to an on-page anchor; the installer appears to be delivered from the web app. | — | Unknown |

---

## 6. Cross-cutting analysis

### 6.1 Audio capture and processing
| Concern | What competitors do | Best available platform mechanism |
|---|---|---|
| macOS system audio | Cluely: native recorder (24 kHz PCM16). ParakeetAI: Core Audio system audio on 14.2+, display capture before that. | **Core Audio process taps** (`AudioHardwareCreateProcessTap`, macOS 14.2+; requires `NSAudioCaptureUsageDescription` and the System Audio Recording permission). Fallback: **ScreenCaptureKit** audio (macOS 13+). |
| Windows system audio | Display-capture loopback (Chromium path) | **WASAPI process loopback** (`AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK`, Windows 10 2004+). It can *exclude your own process* or *include only the meeting app's process tree*. Fallback: endpoint loopback. |
| Microphone | Separate stream (Cluely mic monitor; ParakeetAI "your microphone") | Separate channel. Keep "them" and "me" as **two streams** so diarization is free and accurate. |
| VAD / endpointing | Cluely reportedly Silero ONNX (low confidence) | Silero VAD v5 through ONNX Runtime in the native core. Use < 1 ms per 30 ms frame on CPU. |
| Echo / bleed | Not documented | When users are on speakers, the mic picks up the far end. Use macOS VoiceProcessingIO or a WebRTC AEC (APM) on the mic channel with loopback as the reference. |
| Sample format | 24 kHz mono PCM16 (Cluely) | Resample once, natively, to whatever the STT provider prefers (usually 16 kHz PCM16 or Opus). Avoid base64 over IPC. |

### 6.2 Speech recognition
| Product | Provider | Notes |
|---|---|---|
| Cluely | Deepgram (mid-2025) | Deepgram states sub-300 ms streaming latency for Nova-3. That matches Cluely's "300 ms" claim. |
| ParakeetAI | Speechmatics | Custom vocabulary plus speaker identification. Multilingual strength. |
| Whis-AI, HuddleMate | Undisclosed | — |

None of the four shows evidence of **on-device ASR**. On-device ASR is a differentiator (privacy, offline use, no per-minute STT cost), for example NVIDIA Parakeet-TDT or Whisper-turbo through whisper.cpp/CoreML on Apple Silicon. The trade-off is CPU/GPU/NPU load during calls and weaker accuracy on low-end Windows machines.

### 6.3 AI model integrations
- **Multi-provider routing with fallback** is the norm (ParakeetAI explicitly; Whis-AI uses GPT-4o and Gemini).
- **Specialised fast inference** (Cerebras at ParakeetAI) targets time-to-first-token, which is the largest share of perceived latency.
- **RAG** over resumes and documents (ParakeetAI: Pinecone; HuddleMate: "custom knowledge").
- **Vision**: on-demand screenshots go to a vision model (all four).

### 6.4 Networking and streaming
| Path | Typical transport |
|---|---|
| Client → STT | WebSocket, binary PCM frames (Deepgram SDK; Speechmatics RT) |
| Client → LLM | HTTPS with SSE token streaming through the vendor backend |
| Auth | Browser OAuth handoff → deep link (ParakeetAI); Google Identity (Whis-AI) |
| Telemetry | Sentry, Mixpanel (ParakeetAI) |

Calling STT straight from the client, without a hop through the vendor's backend, saves a round trip. Do it with **short-lived scoped tokens**, never long-lived API keys in the client.

### 6.5 Packaging and updates
| Product | Windows | macOS | Updates |
|---|---|---|---|
| Cluely | `latest.exe` through an API redirect; Win 11 x64 only | Intel + Apple Silicon | Unknown |
| ParakeetAI | One `.exe` for x64 + Arm64 | Universal `.dmg`, macOS 13+ | Forced minimum version |
| Whis-AI | Win 10/11 | Separate arm64 and x64 builds | Unknown |
| HuddleMate | ? | ? | ? |

### 6.6 Likely performance bottlenecks (category-wide)
| # | Bottleneck | Why it matters | Mitigation |
|---|---|---|---|
| B1 | **STT finalisation latency** (waiting for an "end of utterance") | Dominates time-to-answer. Typically 300–800 ms after speech stops. | Local VAD endpointing plus speculative LLM calls on stable partials; cancel and retry if the transcript changes. |
| B2 | **LLM time-to-first-token** | 300–1500 ms depending on model and provider. | Fast-inference providers, prompt caching of resume/JD/system prompt, smaller "first-sentence" model then a larger model. |
| B3 | Audio over **JS/IPC** (base64 chunks, as in Cluely) | GC pressure and jitter in the renderer or main process. | Keep audio entirely in the native core, and send only text and events to the UI. |
| B4 | **Chromium display-capture** for audio (Windows and old macOS) | Starts a video pipeline just to get audio (the "1×1 video" trick), costing CPU and battery. | WASAPI process loopback / Core Audio taps directly. |
| B5 | Full-screen **screenshot → vision model** | Multi-MB uploads; vision models are slower. | Downscale and crop on device, OCR locally (Apple Vision / Windows.Media.Ocr), send text plus a small image only if needed. |
| B6 | Electron baseline footprint | Roughly 100–400 MB RAM idle and 80–300 MB installer in third-party benchmarks; runs next to Zoom/Teams (also Chromium) on 8 GB machines. Cluely itself recommends 8 GB RAM. | Tauri or native shell; one window process; lazy-load UI. |
| B7 | Multi-hop backend proxying | Each hop adds 20–100 ms plus TLS setup. | Persistent HTTP/2 connections, region-pinned edge, direct-to-STT with ephemeral tokens. |
| B8 | Cold-start of WebSocket/TLS at question time | 100–300 ms one-off. | Pre-warm connections when a session starts. |

### 6.7 Architectural trade-offs observed
| Choice | Benefit | Cost |
|---|---|---|
| Electron (Cluely, likely ParakeetAI) | Fastest iteration, one React codebase shared with the web app, Chromium media APIs for free | RAM and disk footprint; large attack surface (see C7); audio through JS |
| Cloud STT and LLMs (all four) | Best accuracy, zero device requirements | Per-minute cost, privacy exposure, network-bound latency |
| Many providers with failover (ParakeetAI) | Resilience, model choice, price arbitrage | More complex prompts, evaluation and compliance (more sub-processors) |
| Server-enforced minimum version (ParakeetAI) | Lets backend contracts change freely | Users locked out on old OS versions |
| Per-arch vs universal builds | Smaller download per arch vs one simple download | Distribution complexity |

---

## 7. Electron vs Tauri vs fully native for this workload

| Criterion | **Electron** | **Tauri 2** | **Fully native** (Swift/AppKit + C++/WinUI 3 or Win32) |
|---|---|---|---|
| Installer size | 80–300 MB (third-party benchmarks) | ~3–60 MB | ~5–30 MB |
| Idle RAM | Highest; Chromium plus Node | Lower on macOS (WKWebView); **similar to Electron on Windows** (WebView2 is Chromium) | Lowest |
| System-audio capture | Built in through Chromium (display-capture loopback; Core Audio tap on 14.2+ from Electron 39) but coarse; process include/exclude needs a native addon | Write it in Rust (`windows` crate for WASAPI; `objc2`/`coreaudio-sys` for taps) | Direct API access, no bridging |
| Real-time audio path | JS/IPC unless a native addon is used | Native Rust threads; send only events to the webview | Native |
| Overlay window control (always-on-top, click-through, transparency) | Mature APIs | Supported; some platform quirks (transparency on Windows) | Full control |
| Rendering consistency | Identical everywhere | WKWebView vs WebView2 differences | Two UIs to build |
| Security posture | Large surface; needs sandbox, context isolation, IPC allowlists, navigation guards | Capability/permission allowlists by default; smaller surface | Smallest web attack surface |
| Updates | electron-updater / Squirrel (mature) | `tauri-plugin-updater` with signed updates | Sparkle (macOS) + MSIX/WinGet/own updater (Windows) |
| Team velocity | Highest (one web team) | High (web UI + Rust core) | Lowest (two native codebases) |
| Shared code with web app | Maximum | High (same UI) | Low |

**Verdict for a "high-performance Windows + macOS assistant":**
**Tauri 2 shell + Rust native core** is the best fit. The capture, VAD, resampling, network streaming and inference orchestration all live in Rust, where performance matters. The UI is a thin React/Svelte webview that renders text. Fully native is worth it only if you want the smallest possible footprint and can staff two native UI teams. Electron fits only if you must share a large existing web UI and can still move audio into a native addon.

---

## 8. Ethics, compliance and product-positioning notes

Three of the four products (Cluely, ParakeetAI, Whis-AI) and HuddleMate's own copy market **undetectability during interviews and assessments**: capture exclusion, hidden Dock/taskbar entries, blanked process names, and in Whis-AI's case explicit claims about defeating HackerRank and browser proctoring. This report does not analyse or recommend those detection-evasion techniques. For an independent product:

- **Don't build features whose purpose is evading proctoring, interview integrity checks or process inspection** (process-name blanking, cursor masking, anti-proctoring claims). They create legal exposure (fraud, terms violations with employers and assessment platforms) and platform risk (app-store and notarization rejection, AV flagging).
- Excluding a **private notes panel from screen share** has legitimate uses (presenter notes, privacy). If you offer it, make it visible and user-controlled, and say so openly.
- **Recording and consent law:** capturing the other party's audio triggers wiretap and consent rules (US two-party-consent states, GDPR Art. 6/9 for voice and biometric data such as speaker voice signatures). Provide consent prompts and disclosure options.
- **Training on customer data** (Cluely Free/Pro terms) is a trust liability. A "no training, zero-retention" stance is a credible differentiator.

---

## 9. Unknowns and how to resolve them (legally)

| Unknown | Products | Lawful resolution path |
|---|---|---|
| Exact Electron version | Cluely, ParakeetAI | After a legal review, read the `version` file or `Electron Framework.framework/Versions/A/Resources/Info.plist` (macOS), or the `electron.exe` file properties (Windows). Metadata only. |
| Desktop framework | Whis-AI, HuddleMate | Same metadata check: look for an `app.asar` / `resources/` folder (Electron), a WebView2 runtime dependency plus a small binary (Tauri), or neither. |
| Frontend dependencies | All | REA `analyze-javascript-application` on an extracted ASAR, **if** licence and law permit, limited to dependency names and versions. |
| Native modules and languages | All | List `*.node`, `*.dylib`, `*.dll` file names and code-signing identities. Don't disassemble. |
| Update feed / mechanism | All | Look for `app-update.yml` (electron-updater), `Update.exe` (Squirrel), `SUFeedURL` (Sparkle). Observe the app's own update prompts. |
| STT/LLM providers | Whis-AI, HuddleMate, Cluely LLMs | Ask the vendor for its sub-processor list (GDPR Art. 28 entitles customers to it). |
| Current Cluely state | Cluely | Hacktron's evidence is from July 2025; the architecture may have changed since. |

**Static-inspection checklist (only when authorized):**
1. Get the installer from the official URL; record its SHA-256 and code-signing certificate.
2. Inspect in an isolated VM with no network.
3. Read metadata only: `Info.plist`, `package.json` (name, version, dependency names), framework version files, file listing.
4. Record evidence (path, hash, line) without copying source.
5. Don't run deobfuscation, patching, or credential and endpoint extraction.

---

## 10. Recommendations: reference architecture for an independent product

### 10.1 Target architecture
```
┌──────────────────────── Tauri 2 shell ─────────────────────────┐
│  UI (React/Svelte, strict CSP, no remote content, no navigation)│
│        ▲  typed events / commands (allowlisted capabilities)    │
├────────┴──────────────── Rust core ─────────────────────────────┤
│ capture/  macOS: Core Audio process tap (14.2+) → SCK fallback  │
│           Windows: WASAPI process-loopback (exclude self) + mic │
│ dsp/      lock-free ring buffers → resample 16 kHz → AEC (mic)  │
│ vad/      Silero VAD (ONNX Runtime) → endpoint + speaker turns  │
│ stt/      provider trait: Deepgram | Speechmatics | AssemblyAI  │
│           | local (whisper.cpp / Parakeet-TDT, optional)       │
│ agent/    question detector → speculative LLM on stable partial │
│           → cancel/replace; prompt cache; provider failover     │
│ screen/   on-demand capture → local OCR → crop/downscale        │
│ net/      pre-warmed HTTP/2 + WebSocket pools, ephemeral tokens │
└─────────────────────────────────────────────────────────────────┘
             │ WebSocket (PCM/Opus)        │ HTTPS SSE
             ▼                              ▼
       STT provider                 Your LLM gateway (keys server-side,
                                    routing, quotas, zero-retention)
```

### 10.2 Concrete recommendations
1. **Latency budget.** Target **≤ 800 ms from end of the interviewer's speech to first visible token** (p50) and ≤ 1.5 s at p95. Instrument every stage: capture → VAD endpoint → STT final → LLM TTFT → first render.
2. **Two-channel capture** (system and mic as separate streams). Diarization comes for free, and the model can tell questions from your own answers.
3. **Speculative generation.** When VAD detects end of speech and the partial transcript has been stable for about 150 ms, start the LLM request. Cancel if the final transcript differs materially. This beats waiting on STT finalisation, which is the biggest structural gap in the category.
4. **STT abstraction with a cloud default and a local option.** Start with a sub-300 ms streaming provider (Deepgram Nova-3 or Speechmatics RT). Add on-device ASR on Apple Silicon (CoreML/ANE) and capable Windows GPUs/NPUs as a privacy tier. Feed it custom vocabulary from the user's documents (ParakeetAI's pattern).
5. **LLM gateway.** Multi-provider routing with health-based failover, prompt caching for the static context (resume, job description, instructions), and a fast-TTFT model for the first sentence. Keep provider keys **out of the client**.
6. **Screen understanding.** Run local OCR first (Apple Vision; `Windows.Media.Ocr`) and send text. Send a downscaled crop to a vision model only when layout matters.
7. **Security baseline.** Lessons from the Hacktron findings:
   - deny all navigation and new windows;
   - never expose a generic IPC bridge, and allowlist each command;
   - sandbox the webview; apply a strict CSP;
   - **treat LLM output as untrusted**: render markdown without live links, or with link confirmation;
   - assume **prompt injection** through screen text and meeting audio;
   - run a vulnerability disclosure program.
8. **Packaging.**
   - macOS: universal binary, Developer ID signing plus notarization, `.dmg`, minimum macOS 13 (with the 14.2+ tap path).
   - Windows: signed NSIS or MSIX, x64 + Arm64, minimum Windows 10 2004 for process loopback.
   - Use signed delta updates (`tauri-plugin-updater` or Sparkle/WinSparkle), staged rollouts, and a *soft* minimum-version gate with a grace period, not a hard lockout.
9. **Privacy differentiators.** No model training on customer data, configurable retention, a published sub-processor list (ParakeetAI's level of transparency is the benchmark), on-device processing where possible, and a clear consent and disclosure UX.
10. **Resource targets.** Idle < 120 MB RAM, < 3% CPU while listening on an M1 or a 4-core x86 laptop, installer < 40 MB. Verify in CI with a scripted 60-minute call on both OSes.

### 10.3 Phased plan
| Phase | Deliverable |
|---|---|
| 0 (2 wks) | Spike: Rust capture on both OSes → VAD → one cloud STT; measure the end-to-end latency budget |
| 1 (6 wks) | Tauri shell, LLM gateway, speculative generation, RAG over user docs, signed builds and updater |
| 2 (6 wks) | Local OCR + vision, AEC, second STT provider, telemetry and latency dashboards |
| 3 | On-device ASR tier, enterprise privacy controls, external security review |

---

## 11. Sources

**Primary: vendor**
- ParakeetAI: homepage, download/FAQ, technical privacy overview, privacy policy, terms. <https://www.parakeet-ai.com/>, <https://www.parakeet-ai.com/download>, <https://www.parakeet-ai.com/private>, <https://www.parakeet-ai.com/privacy-policy>, <https://www.parakeet-ai.com/terms-and-conditions>
- Cluely: <https://cluely.com/>, <https://cluely.com/download>, <https://cluely.com/privacy-policy>, <https://cluely.com/terms>, <https://cluely.com/undetectability>
- Whis-AI: <https://whis-ai.com/>, <https://whis-ai.com/index3.html>
- HuddleMate: <https://huddlemate.ai/>, <https://huddlemate.ai/features>, <https://huddlemate.ai/privacy-policy>, <https://huddlemate.ai/terms-of-use>

**Primary: independent technical analysis**
- Hacktron, *Turning Cluely into Malware* (14 Feb 2026). <https://www.hacktron.ai/blog/cluely-malware>

**Platform documentation**
- Electron `desktopCapturer` (Core Audio Tap default on macOS 14.2+ since Electron 39). <https://www.electronjs.org/docs/latest/api/desktop-capturer>
- Electron 33 release (macOS 10.15 dropped). <https://electronjs.org/blog/electron-33-0>
- Electron breaking changes (macOS 13+ from Electron 44). <https://electronjs.org/docs/latest/breaking-changes>
- Microsoft: application loopback capture sample, `AUDIOCLIENT_ACTIVATION_TYPE`. <https://learn.microsoft.com/en-us/samples/microsoft/windows-classic-samples/applicationloopbackaudio-sample/>, <https://learn.microsoft.com/windows/win32/api/audioclientactivationparams/ne-audioclientactivationparams-audioclient_activation_type>
- Apple: Core Audio taps. <https://developer.apple.com/documentation/coreaudio/audiohardwaretap>
- Deepgram streaming latency. <https://developers.deepgram.com/docs/measuring-streaming-latency>

**Secondary (low confidence)**
- `MrBri-an/Cluely---reverse-engineered` README. <https://github.com/MrBri-an/Cluely---reverse-engineered>
- `makeusabrew/audiotee`. <https://github.com/makeusabrew/audiotee>
- Tauri vs Electron benchmarks: Better Stack <https://betterstack.com/community/guides/scaling-nodejs/tauri-vs-electron-vs-deno-vs-electrobun/>, Hopp <https://dev.to/gethopp/tauri-vs-electron-performance-bundle-size-and-the-real-trade-offs-1el4>, Tauri issue #5889 <https://github.com/tauri-apps/tauri/issues/5889>
- Review sites: favtutor.com/parakeet-ai-review, lastroundai.com/compare/huddlemate-ai, crackinterviewai.in/compare/whis-ai
