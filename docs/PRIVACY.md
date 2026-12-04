# NarenAI privacy

What NarenAI does with your calls, in plain words. Every promise below describes what the code does today (v0.6.0), and points to where.

## The short version

- **Nothing joins your call.** No bot, no browser extension, no virtual microphone or audio driver. NarenAI hears the call the way you do, from your computer's sound output and your microphone.
- **No NarenAI account and no NarenAI server.** Audio goes from your computer straight to Deepgram, and text straight to OpenAI, using your own API keys. We don't run anything that sees your calls.
- **Nothing is sent while nothing is said.** Long silences are held back on your computer, and NarenAI stops listening by itself after 10 quiet minutes.
- **Your calls stay on your computer**, are deleted automatically after 30 days by default, and can be deleted one by one or all at once. You can also turn saving off.
- **Training opt-outs are on by default.** NarenAI asks Deepgram not to use your audio to improve its models, and asks OpenAI not to store answers.
- **Keys live in your system keychain** (macOS Keychain / Windows Credential Manager), never in a file or in the app's web layer.

## Where your data goes

| Data | Where it goes | How long it's kept |
|---|---|---|
| Call audio (both sides) | Deepgram, for live transcription, over an encrypted WebSocket. Long silences are never sent. | Opted out of Deepgram's Model Improvement Program by default (`mip_opt_out=true`), so per Deepgram it's kept only as long as needed to process it. |
| Transcript text, your resume, your questions | OpenAI, for answers and the end-of-call review, over HTTPS. | Sent with `store: false`. Under OpenAI's API data policy, API data isn't used to train its models by default and may be kept for up to 30 days for abuse monitoring. |
| Transcripts and reviews | A Markdown file per call in NarenAI's app-data folder on your computer. | 30 days by default (1, 7, 30 or 90 days, or until you delete them). Nothing is written if saving is off. |
| Your resume and intro | NarenAI's settings file on your computer. | Until you change it, or never written to disk if you turn off **Remember my resume**. |
| API keys | Your OS keychain. | Until you replace them. |
| Exported reviews | Your Downloads folder, only when you click **Download now**. | Yours to keep or delete. |

NarenAI has no analytics, telemetry or crash reporting. It never contacts any host other than Deepgram and OpenAI (and the provider consoles if you click their links).

## Your controls

**During a call** (bottom of the panel):
- **Mic** (🎙): stops capturing just your microphone.
- **End**: stops listening. With **Stop listening after 10 quiet minutes** on (the default), NarenAI also stops by itself if nobody speaks for 10 minutes, so it never keeps listening after a call.

**Settings → Privacy:**
- **Save calls on this computer** (on by default). Off: nothing from a call is written to disk.
- **Keep saved calls for**: 1, 7, 30 (default) or 90 days, or until you delete them. Older calls are deleted when NarenAI starts and when you change this.
- **Don't let Deepgram train on my calls** (on by default). Deepgram may charge a higher rate for opted-out audio; turn it off if you'd rather pay the standard rate.
- **Stop listening after 10 quiet minutes** (on by default).
- **Delete all saved calls.**

**Past calls** (on the home and call-ended screens): open any call to read, copy or download its review and transcript, or delete it.

## Presentation Privacy

Select **Redact** before sharing. This replaces all meeting content, including open Settings and Past calls, with a safe screen. Listening continues until you end the call. **Verify shared view** displays a harmless marker for a consenting participant to check. **Minimize** takes the redacted panel off your desktop.

On Windows the app requests capture exclusion and reads back the native window setting. On macOS it uses local redaction. Get consent before transcribing and follow the meeting organizer’s rules. [Compatibility and verification](PRESENTATION_PRIVACY.md)

## Where this is implemented

- Deepgram opt-out: `src-tauri/src/stt.rs` (`mip_opt_out`), setting in `src-tauri/src/settings.rs`.
- OpenAI `store: false`: `src-tauri/src/openai.rs`.
- Auto-stop: `src-tauri/src/engine.rs` (`on_tick`).
- Silence never sent: `SilenceGate` in `src-tauri/src/audio/mixer.rs`.
- Saved calls, retention and deletion: `src-tauri/src/history.rs` (the file name is checked so deletion can never reach outside the calls folder).
- Keys: `src-tauri/src/secrets.rs`.
