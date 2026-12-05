# NarenAI vs ParakeetAI "How It Stays Private" and Cluely "Live Insights"

Reviewed on 4 December 2026 from the public pages:
- ParakeetAI: <https://www.parakeet-ai.com/private>
- Cluely: <https://docs.cluely.com/feature/liveinsights>, plus the pages it links to: [Settings](https://docs.cluely.com/feature/settings), [Undetectability](https://docs.cluely.com/feature/undetectability), [Meeting Notes](https://docs.cluely.com/feature/postcall) and [Coaching](https://docs.cluely.com/feature/coaching).

Status key: **New** = added in v0.5 · **Had** = already in NarenAI · **Better** = NarenAI does it differently on purpose · **Minimal** = left out to keep NarenAI simple · **Declined** = not built, with the reason · **Later** = reasonable, not built yet.

## 1. ParakeetAI: "Why ParakeetAI stays private"

Despite its title, this page is about one thing: making sure the interviewer can't tell that ParakeetAI is running. It has nothing on data retention, deletion, training or where audio goes.

| ParakeetAI claim | NarenAI | Notes |
|---|---|---|
| No bot joins the meeting | **Had** | NarenAI never connects to the meeting app. |
| No browser extension | **Had** | Native desktop app only. |
| Listens from your side (system sound + mic) | **Had** | WASAPI loopback on Windows, a Core Audio tap on macOS. |
| No virtual microphone or audio driver | **Had** | Uses the OS's own capture APIs; nothing is installed. |
| Audio captured on your device | **Had**, and **Better** | Also: long silences are never sent, and Deepgram's training opt-out is on by default. |
| Window left out of screen capture ("Private" switch, on by default) | **Presentation Privacy** | Opt-in redaction on all platforms, plus Windows capture exclusion where supported. [Compatibility](PRESENTATION_PRIVACY.md) |
| No Dock, taskbar, Alt+Tab or Mission Control icon | **Partial** | The running panel skips the taskbar and Dock. Other system listings depend on the OS. |
| Unreadable name and no logo in Activity Monitor / Task Manager | **Declined** | Disguising a process is what malware does; it also triggers antivirus and notarization problems. |
| Clicks and shortcuts don't move focus off the interview tab (beats tab-switch detection) | **Declined** | Built to get around coding-platform integrity checks. |
| Cursor stays an arrow so a shared screen doesn't give it away | **Declined** | Same purpose. |
| Verified invisible on Zoom, Teams, Meet, Webex, Lark, Chime | **Declined** | n/a |
| Browser and phone versions | **Later** | Desktop only for now. The phone idea (nothing on the interview computer) is also mainly about not being seen. |

**Why the stealth rows are declined.** Each one exists so the other side of the call can't tell an assistant is in use. That protects the user from being caught, not the user's data. It breaks most interview platforms' rules and many companies' policies, and it's the feature set that got this category into legal and platform trouble. NarenAI's privacy work instead protects **your data**: see section 3 and [PRIVACY.md](PRIVACY.md).

## 2. Cluely: Live Insights and the pages it links to

| Cluely feature | NarenAI | How |
|---|---|---|
| Start a session from a calendar alert or the dashboard | **Had** (Start listening). Calendar: **Later** | Calendar access would mean reading your whole calendar; not worth it for one button. |
| Move (drag) the widget | **Had** | Drag the top bar. |
| Audio toggle (turn Listen on/off) | **Minimal** | The mic button pauses your mic; End stops listening. A separate pause-everything button was left out to keep the panel simple. |
| End Session button with a timer | **Had** | Timer in the status pill, End in the dock. |
| Close (X) hides the widget; ⌘\ hides | **Had** | ⌘⇧Space / Ctrl+Shift+Space shows and hides NarenAI. |
| Customize Cluely mode dropdown (prompt presets) | **Better** | One profile built from your resume plus a fixed answer style. You asked for "resume instead of modes", so there's nothing to pick mid-call. |
| Show Transcript toggle | **Had** | Lines icon in the dock. |
| Default action: What should I say next | **Had** | **Answer now** (⌘⇧↩, Ctrl+Shift+Enter). |
| Default action: Follow-up questions | **Minimal** | Left out to keep the panel simple. |
| Default action: Fact check | **Minimal** | Left out to keep the panel simple. |
| Default action: Recap | **Minimal** | Left out; the review after the call covers it. |
| Default action: Who am I talking to | **Later** | Cluely uses calendar and web lookups on the people in the meeting. NarenAI doesn't collect data about the other side. |
| Ask AI chat bar, ⌘Enter | **Minimal** | Left out: NarenAI answers what they ask, with no typing during the call. |
| Smart Mode (lightning icon) for coding | **Better** | No mode to switch: coding questions automatically get the problem / approach / commented code / complexity structure. |
| Get Answer, ⌘⇧Enter, "undetectable answers during invisibility mode" from what's on your screen | **Declined** | It reads the screen (e.g. a coding test) and is designed to work unseen. |
| Dynamic Insights: questions detected from the transcript as clickable chips; Tab answers the top one | **Minimal** | Left out. In Manual mode, **Answer now** answers everything they asked since you last spoke, however long they paused. |
| Auto-end at the end of the meeting (calendar, mic change) | **New**: auto-stop | Stops after 10 minutes with nobody speaking (Settings → Privacy, on by default). |
| Invisibility toggle (hidden from screen share and taskbar) | **Partial** | Taskbar omission and capture compatibility are covered in section 1. |
| Settings: output language | **Minimal** | Left out; answers are in English. |
| Settings: meeting audio language | **Minimal** | Left out; calls are transcribed as English. |
| Settings: change display | **Had** | Drag the window to any monitor; size and position are remembered. |
| Settings: disable auto launch | **Better** | NarenAI never launches by itself. |
| Settings: app version, Update and restart | **Had** / **Later** | Version is shown in Settings; signed auto-update is on the roadmap. |
| Shortcut: ⌘R clear session context | **Minimal** | Left out. Each new call starts fresh. |
| Shortcut: ⌘← / ⌘→ move the widget | **Declined** | As system-wide shortcuts these take over "start/end of line" in every other app. Drag instead. |
| Customizable shortcuts | **Later** | |
| Meeting notes: summary, insights, next steps | **Had** | The personal review: summary, numbered questions, what went well, where to improve, tips. |
| Activity list of past meetings | **New** | **Past calls** on the home and call-ended screens. |
| Resume Session (continue a stopped session with its context) | **New** | **Continue this call** on the call-ended screen keeps the transcript. Cluely notes that long transcripts slow answers; NarenAI sends only the most recent ~8,000 characters with each live answer, so speed doesn't degrade. |
| Share notes (public link) | **Declined** | A public link means uploading your interview to a server. **Download now** (.docx, opens in Google Docs) and **Copy** keep it in your hands. |
| Delete a meeting | **New** | Per call, plus **Delete all saved calls**. |
| View and copy transcript | **New** | In Past calls (and on the call-ended screen as before). |
| Manual edit of the summary | **Better** | Edit the downloaded Word file. |
| Notes only generated if the session was started and stopped properly | **Better** | NarenAI saves the transcript whenever listening stops, including after an auto-stop, and **Generate Summary/Feedback** is offered on the call-ended screen however the call ended. |
| Coaching: Missed Opportunities, score cards | **Had** (personal) | "Where you can improve" in the review. Team score cards and ROI dashboards are for sales teams; not relevant to one person preparing for interviews. |
| Pre-call briefs, Knowledge Base, CRM/ATS, directory sync, roles | **Later** / not relevant | Enterprise and team features. |

## 3. Privacy commitments NarenAI makes that neither page does

Neither page says how long calls are kept, how to delete them, or whether audio is used for training. NarenAI commits to these, and each is implemented and tested:

1. **No account and no NarenAI server.** Calls go only to Deepgram and OpenAI, with your own keys.
2. **Training opt-outs on by default.** Deepgram `mip_opt_out=true` (can be turned off to save money) and OpenAI `store: false`.
3. **Local-only history with automatic deletion.** 30 days by default; 1, 7, 90 days or forever; saving can be turned off; delete one call or all.
4. **Auto-stop** after 10 quiet minutes, so NarenAI never keeps listening after a call.
5. **Silence is never uploaded.** It's held back on your computer, which also saves Deepgram cost.
6. **Keys in the OS keychain** and a locked-down webview: navigation lock, strict CSP, no generic IPC, model output can't create links.
7. **No telemetry or analytics.**

Details and the files that implement each one: [PRIVACY.md](PRIVACY.md).
