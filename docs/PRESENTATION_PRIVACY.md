# Presentation Privacy

Enable the setting or select **Redact** before sharing. The focused-window shortcut is **⌘⇧P / Ctrl+Shift+P**. The redacted screen replaces onboarding, settings, resume, notices, history, notes and streaming answers. Listening continues during redaction. Use **End listening** to stop a call. **Hide panel** removes it from the desktop. Restore it with **⌘⇧Space** on Mac or **Ctrl+Shift+Space** on Windows, or open NarenAI again. The running panel skips the Windows taskbar and macOS Dock. A manually pinned launcher belongs to the user. Normal system listings and the meeting app’s picker may identify NarenAI.

## Platform behavior

| Environment | Local behavior and evidence |
|---|---|
| Windows 10 version 2004 or later and Windows 11 | Requests WDA_EXCLUDEFROMCAPTURE for the main HWND, then reads it back. Windows requires desktop composition and a compatible capture path. Only an affirmative receiver check unlocks a local view on this configuration. |
| Earlier Windows 10, unsupported capture, API error or unexpected affinity | Older systems may return monitor-only behavior or show a blank area. Keep content redacted if the panel, marker or a blank area is visible remotely. |
| macOS 13 and later, Intel and Apple Silicon | Local redaction plus an optional native reader for the latest completed answer. Only the reader uses a capture-protected AVFoundation media layer. ScreenCaptureKit filtering belongs to the capturing app. Apple identifies NSWindowSharingNone as legacy. Modern full-display shares may show the safe panel. To keep the entire panel off the desktop, hide the panel after redacting. |
| Other platforms | Local redaction only. |
| Remote desktop, external camera, capture card, mirrored/virtual display, or unknown recorder | Receiver behavior is unverified. Keep content redacted. An external camera can see locally visible content. |

Tauri exposes a content-protection setter. Its return type reports whether the call succeeded. Windows additionally provides native readback, which is why the adapter uses the documented Win32 calls. A matching value says nothing about the receiver. Tauri issue 14200 reports ScreenCaptureKit capturing protected windows on macOS 15+. [Tauri window API](https://docs.rs/tauri/latest/tauri/webview/struct.WebviewWindow.html#method.set_content_protected) · [Microsoft setter](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity) · [Microsoft readback](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getwindowdisplayaffinity) · [Apple AppKit](https://developer.apple.com/documentation/appkit/nswindow/sharingtype-swift.enum/none) · [Apple ScreenCaptureKit](https://developer.apple.com/documentation/screencapturekit/sccontentfilter) · [Tauri #14200](https://github.com/tauri-apps/tauri/issues/14200)

ParakeetAI describes a desktop Private switch and a Zoom window-filtering requirement. Cluely documents device, Windows edition and full-display exceptions in its Live Insights guide. These are vendor descriptions of their products. NarenAI compatibility requires a receiver observation for the specific app, build and source. [ParakeetAI desktop FAQ](https://www.parakeet-ai.com/download) · [Cluely Live Insights](https://docs.cluely.com/feature/liveinsights)

### Mac private answer reader (preview)

Start listening and enable Presentation Privacy before sharing. On Mac the protected reader opens automatically. Esc hides the entire window before restoring the redacted controls. Show those controls after sharing with **⌘⇧Space**. This replaces the regular webview with one native video surface inside the same borderless window. A consenting receiver should already be watching the intended display with a changing, harmless document behind the panel. Locally, read the **BLUE CIRCLE** marker. Ask what the receiver sees at that position. Press **⌘ Return** only when the receiver sees the moving document through the whole panel. A visible marker, black rectangle, frozen document, or missing local marker fails the check. Press **Esc** to hide the panel. If an opaque empty panel prevents reading the instructions, Esc still works.

After confirmation, the reader shows the latest completed answer and question. Left/right arrows page through a long answer. Settings, history, partial transcripts, and streaming tokens stay out of the reader. Move, resize, display reconfiguration, concealment and system sleep reset the reader to the marker. The meeting client controls its capture source. Return to redaction and recheck before changing that source, recording mode, meeting client or receiver. Anyone pointing a camera at the physical display can see the local reader.

Apple documents capture protection for **AVSampleBufferDisplayLayer**. NarenAI rasterizes text into a bounded BGRA frame on demand, sets the layer’s capture protection before attachment, and submits frames only to that layer. The webview stays redacted underneath and is hidden while the reader is open. A rendering error returns to redaction. No system recording permission is needed for this reader. AssistBee describes OS display protection in its public materials and labels its demo simulated. Its page supplies no Mac API name or reproducible receiver test. [Apple media-layer protection](https://developer.apple.com/documentation/avfoundation/avsamplebufferdisplaylayer/preventscapture) · [AssistBee](https://www.assistbee.app/)

If the reader fails the receiver test, another option on a Mac is to use two extended displays. Put NarenAI on the second display and share only the first. Check from the receiver before opening notes. Mirroring duplicates the panel.

## Verify a share

1. Use synthetic meeting notes and a consenting receiver on a second device. Record both client versions, OS builds, CPU, display topology and exact source. Start with redaction enabled.
2. Put a harmless document behind NarenAI. Select **Verify shared view**. Share the intended source, then ask the receiver to identify what occupies the marker’s exact position. Show the marker locally throughout the observation.
3. Record **document only**, **marker/panel**, **blank area**, **frozen frame**, or **sensitive content visible**. Confirm the receiver sees live changes to the underlying document. A presenter preview alone is insufficient.
4. On eligible Windows systems, choose **Receiver saw the document only** only after that observation. A fresh OS check runs before reveal. Focus loss, resize, window movement, page visibility changes and reload invalidate the local confirmation. For a new source, capture backend or resumed meeting, redact first and repeat. NarenAI cannot observe changes inside a meeting client.
5. For a failed or inconclusive check, choose **Keep content redacted**. To resume normal use, end the share and use **Turn off presentation privacy…**. Previously captured frames, exported documents and other applications require separate handling.

## Manual compatibility matrix

In a reported v0.6.3 Google Meet full-display test, the receiver could see the ordinary NarenAI window or privacy controls. The protected marker and answer were not identified in that report. Receiver tests of the revised automatic reader flow remain pending. Native automated checks exercise frame creation, bounded pagination, capture flag setup, webview replacement, display invalidation, and return to redaction with synthetic content. They do not observe a meeting participant’s screen. Run each client/source combination on every applicable OS/CPU row. Mark unavailable hardware or unsupported client versions explicitly. A passing build establishes packaging only.

| OS / architecture | Coverage |
|---|---|
| Windows 10 x64 | Pre-2004 fallback if available, 2004+, latest installed 10 build |
| Windows 11 | x64 and Arm64 where the meeting client supports them |
| macOS 13, 14 | Each major on a supported Intel Mac and Apple Silicon |
| macOS 15, 26, and newer supported releases | Each installed major on Apple Silicon and supported Intel hardware; include a ScreenCaptureKit full-display share |

| Meeting client | Sources to repeat | Status |
|---|---|---|
| Google Meet, Chrome | Tab, another window, NarenAI if selectable, entire display | Untested |
| Google Meet, Edge | Same sources | Untested |
| Zoom desktop | App window, NarenAI if selectable, entire display; record capture setting | Untested |
| Microsoft Teams desktop | Window, NarenAI if selectable, entire display | Untested |
| Teams web, Chrome and Edge | Each offered tab, window and display option | Untested |

| Lifecycle and disclosure check | Receiver observation to record |
|---|---|
| Live answer during redaction; settings, resume and history already open | Remote frames contain no synthetic secrets, also during transitions. |
| Two monitors with different scales | Move, unplug, reconnect and change shared monitor. Redact before source changes and recheck exclusion. |
| Resize, minimize/restore, existing global show/hide shortcut, second-instance launch | Reopening shows safe content until a fresh authorized reveal. Inspect preview thumbnails. |
| Quit and relaunch with privacy on, then off | Verify saved preference and inspect first visible frame. |
| Sleep/wake during a test call | Before sleep redact. Verify the resumed share before showing notes. Record whether focus/visibility notifications were delivered. |
| Install preview over prior version and reinstall over enabled preview | Legacy install starts opted out. Enabled preference survives an in-place update; receiver confirmation expires. |
| Failed save, failed capture setter/readback, receiver sees marker/black/frozen pixels | Keep display redacted; record warning and recovery. |

Result record: build/tag, OS/build/CPU, client + version, capture source/options, display/scale, lifecycle event, local state, receiver pixels, evidence and tester/date. Use synthetic data for evidence.

## Implementation and latency

Rust owns the window policy. An empty opt-in marker next to settings.json avoids a stale debounced settings write undoing a privacy decision. Missing means off for existing installs. Read errors default to redaction. Setting changes serialize, run away from the UI thread and surface persistence/readback failures. The bootstrap carries status before the sensitive React tree mounts. The webview holds the receiver acknowledgment only in memory.

There is no capture probe, meeting-client inspection, polling timer, external request or audio processing in this feature. The Windows binding already occurs in the dependency graph. The Mac reader allocates frames only when opened and on page, answer or verification changes. It renders completed answers off the UI thread. Privacy adds one filesystem metadata check at startup and a native affinity request/readback at startup only when enabled on Windows. Audio capture, STT, endpointing and LLM streaming continue in the existing engine.

End-to-end startup, transcription and AI timing on real hardware remain unmeasured. For a paired comparison, test the base and candidate on the same machine with the same audio, model, network and warmed cache. Alternate builds, run at least 30 trials separately for cold launch, warm launch and a fixed utterance, then compare median and p95 time to usable UI, first transcript and first answer token. Repeat with privacy off, redacted and, where supported, receiver-checked. Report sample size and variation with each delta.

### Automated Mac capture acceptance test

On a Mac running macOS 14.4 or later with an active display and existing screen-recording permission for the test process, run `sh src-tauri/native/tests/capture.sh`. This developer test captures only two synthetic windows owned by the test process. It presents a red ordinary window over a green background and requires the capture to contain red before opening the actual NarenAI native reader. Once the protected layer reports a displayed frame, it checks for green and then blue through the reader. Black, frozen, visible or partly masked output fails. Exit 0 means this local ScreenCaptureKit path passed, 1 means the expected pixels were missing, and 77 means the environment or positive control was unavailable. No images are saved. This does not classify a Meet, Zoom or Teams receiver.

ParakeetAI describes default-on privacy and Zoom's advanced capture with window filtering. Its FAQ acknowledges capture paths that ignore the setting. Cluely's Live Insights guide lists device and full-display exceptions. AssistBee attributes its overlay to OS display protection and labels its public demo simulated. The reviewed vendor pages do not establish identical native implementations. [ParakeetAI](https://www.parakeet-ai.com/download) · [Cluely](https://docs.cluely.com/feature/liveinsights) · [AssistBee](https://www.assistbee.app/)
