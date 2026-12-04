# Testing NarenAI: a beginner's guide

You don't need to know Rust, React or Tauri to test NarenAI. There are three ways to try it, from easiest to most technical:

| Option | What you get | Time | Needs |
|---|---|---|---|
| **A. Install the app** (recommended) | The real app on your Mac or PC | ~15 min | A GitHub login, two API keys |
| **B. Look at the screens in a browser** | The interface with a fake, scripted call | ~10 min | Node.js |
| **C. Run from the source code** | The real app, and you can change the code | ~45 min first time | Node.js, Rust and build tools |

> **What's what, in one line each**
> **Rust** is the language of NarenAI's "engine": audio capture, transcription and talking to the AI.
> **React** is the library the window's screens are built with.
> **Tauri** wraps the two into one small desktop app.
> **GitHub Actions** is GitHub's build service; it builds the installers for you, so you don't have to.

---

## Before you start: get your two API keys

NarenAI uses two online services. You create a free account with each and copy a "key" (a long password that lets NarenAI use your account).

1. **Deepgram** (turns speech into text)
   - Go to **console.deepgram.com**, sign up, and open **API Keys**.
   - Click **Create a New API Key**, give it any name, and copy it.
   - New accounts get free credit, which is plenty for testing.
2. **OpenAI** (writes the answers, using GPT)
   - Go to **platform.openai.com** and sign up (this is separate from a ChatGPT subscription; ChatGPT Plus doesn't include API use).
   - Open **Settings → Billing** and add a small amount of credit. A few dollars is plenty for testing: with the default model (GPT-6.1 Terra) one answer typically costs well under one cent.
   - Open **API keys** (platform.openai.com/api-keys), click **Create new secret key**, give it a name such as "NarenAI", and copy it. It starts with `sk-`. OpenAI shows it only once, so paste it somewhere safe right away.


Keep both somewhere safe for a few minutes (a note is fine), and don't share them with anyone. NarenAI stores them in your computer's keychain once you paste them in.

---

## Option A: install the app (recommended)

### 1. Download the installer
1. Open your repository on GitHub, then click **Releases** on the right-hand side.
2. Open the newest **NarenAI … (test build)** release and download the file for your computer:
   - **Mac:** `NarenAI_…_universal.dmg`
   - **Windows:** `NarenAI_…_x64-setup.exe`. Use `arm64-setup.exe` only on Arm laptops such as Snapdragon models.
   - Ignore `NarenAI_universal.app.tar.gz`; it's for automatic updates later.

If there's no release yet, open the **Actions** tab. If no **Release** run is listed, click **Release → Run workflow → Run workflow** to start one. A build takes about 15–25 minutes; wait for the green tick.

### 2. Install it

**Mac**
1. Double-click the `.dmg`, then drag **NarenAI** into **Applications**.
2. Open NarenAI from Applications. Because this test build isn't notarized by Apple yet, macOS will refuse the first time ("NarenAI can't be opened…"). That's expected.
3. Open **System Settings → Privacy & Security**, scroll down, and click **Open Anyway** next to the message about NarenAI. Confirm with your password.
4. If macOS instead says the app "is damaged", open the **Terminal** app, paste this line and press Enter, then open NarenAI again:
   ```
   xattr -dr com.apple.quarantine /Applications/NarenAI.app
   ```

**Windows**
1. Double-click the `.exe`.
2. Windows SmartScreen may show "Windows protected your PC", because the test build isn't code-signed yet. Click **More info → Run anyway**.
3. Finish the installer. NarenAI appears in the Start menu.

### 3. Set up NarenAI (one time)
1. **Get started**, then paste your **Deepgram** key and click **Connect**. Then paste your **OpenAI** key and click **Connect**. Both should turn green with ✓ Connected.
2. **Add your resume** (required): click **Upload resume** and pick your PDF or Word (.docx) file, or paste the text into the box.
   - Leave **Remember my resume for future calls** on, so you only do this once. You can change it any time in **Settings → Your resume**.
3. Click **Finish setup**. NarenAI writes your 100-word intro from the resume (it appears under **Your intro** a few seconds later). It shows this intro instantly whenever someone says "tell me about yourself".

### 4. Run a test call (no meeting needed)
1. Put on **headphones** for the cleanest transcript. Speakers work too.
2. Open a video in your browser where people ask questions, such as a podcast interview or a mock interview on YouTube. This plays the role of the other side ("Them").
3. In NarenAI, press **Start listening**.
   - **Mac, first time only:** allow **Microphone** and **System Audio Recording** when asked. If you missed the prompts, go to System Settings → Privacy & Security, turn NarenAI on in both lists, and then quit and reopen NarenAI.
4. Play the video. You should see:
   - The **Them** and **You** level bars moving.
   - Lines appearing in the transcript, tagged **THEM** (the video) and **YOU** (your voice).
   - When the video asks a question, a **Suggested reply** card that streams in, with "First words in X s" underneath.
5. Try the other features:
   - **Answer now:** ⌘⇧↩ on Mac, Ctrl+Shift+Enter on Windows.
   - **Auto / Manual:** click the **Auto** button at the top (or press ⌘⇧. on Mac, Ctrl+Shift+. on Windows) to switch to **Manual**. In Manual, NarenAI waits: nothing is answered until you press **Answer now**, and it then answers everything they asked since you last spoke, even if they paused a lot. Handy for interviewers who think out loud. Press it again to go back to Auto.
   - In **Manual**, each question they ask also appears as a small chip above the buttons. Click one to answer just that question.
   - The chips **Recap**, **Questions to ask** and **Fact check** give one-click help. **Ask…** (or ⌘Enter / Ctrl+Enter) lets you type a question; the ⚡ button makes NarenAI think harder (slower, better for tricky or coding questions).
   - **Pause** (⏸) stops NarenAI hearing both sides until you press ▶. **Clear** (⌘R / Ctrl+R) makes it forget the conversation so far.
   - Tap the **lines icon** to show the full transcript.
6. Press **End**, then **Generate Summary/Feedback**. You get a personal review: a summary, every question you were asked, what you did well, where you can improve, tips, and a thank-you email you can send. Click **Download now** to get it as a Word file in Downloads; drag that into Google Drive to open it in Google Docs.
   - If the call carries on, **Continue this call** starts listening again without losing the transcript.
   - **Past calls** lists your saved calls. Open one to read, copy, download or delete it.
7. Have a look at **Settings → Language** (the language spoken on your calls, and the language for answers) and **Settings → Privacy** (how long calls are kept, the Deepgram training opt-out, auto-stop and Delete all). What each one does is in [PRIVACY.md](PRIVACY.md).

### 5. Tell me what you saw
Copy this checklist into a message and fill it in:

```
Computer: (e.g. MacBook Air M2, macOS 15 / Windows 11 laptop)
Setup and keys worked:            yes / no (error message: …)
"Them" transcript appeared:       yes / no
"You" transcript appeared:        yes / no
Suggested reply appeared by itself: yes / no
"First words in … s" numbers:     …, …, …
Answer now shortcut worked:       yes / no
Auto/Manual switch worked:        yes / no
Recap / Questions / Fact check:   yes / no
Pause and Clear worked:           yes / no
Past calls listed the call:       yes / no
Notes after End worked:           yes / no
Anything confusing or slow:       …
```

Screenshots of anything odd help a lot.

### Common problems

| What you see | What to do |
|---|---|
| "NarenAI can't hear your meeting audio" (Mac) | System Settings → Privacy & Security → **Screen & System Audio Recording**: turn on NarenAI, then quit and reopen NarenAI. Hearing the other side needs **macOS 14.6 or newer**. |
| No **You** transcript | Check the microphone permission (Mac), or Windows Settings → Privacy & security → Microphone → *Let desktop apps access your microphone*. |
| **Them** works only with speakers, not headphones | NarenAI records your computer's default output. Make the headphones the default output device before you press Start. |
| "Deepgram rejected your API key" / "OpenAI rejected your API key" | Settings (gear icon) → API keys → **Replace key**, then paste it again. Make sure there are no spaces. |
| "Your OpenAI account is out of credit" / "Rate limit" | Add credit at platform.openai.com → Billing (or the other provider's console), or wait a minute. New OpenAI accounts can have low rate limits for the first few days. |
| "This model isn't available on your OpenAI account" | Settings → *AI for answers* → pick another model. |
| Shortcuts do nothing | Another app may already use that key combination. Use the buttons in the window instead, and tell me so we can make shortcuts configurable. |
| The window covers something | Drag it by its top bar, and resize it from the bottom-right corner. The pin icon switches "always on top" on and off. |
| Text is hard to read over my screen | Settings (gear icon) → **Appearance**: raise **Background opacity** or choose **Large** text. |

---

## Option B: see the screens in a browser (no keys needed)

This shows every screen with a fake, scripted call. It's good for judging the look and feel.

1. Install **Node.js** (the "LTS" version) from **nodejs.org** and run the installer.
2. Download the code: on GitHub click **Code → Download ZIP**, then unzip it.
3. Open a terminal **in that folder**:
   - **Mac:** open the **Terminal** app, type `cd ` (with a space), drag the unzipped folder onto the window, and press Enter.
   - **Windows:** open the folder in File Explorer, click the address bar, type `cmd`, and press Enter.
4. Run these two commands (the first takes a minute):
   ```
   npm install
   npm run dev
   ```
5. Open these in your browser:
   - `http://localhost:1420/?demo=onboarding`: first-run setup
   - `http://localhost:1420/?demo=idle`: the start screen
   - `http://localhost:1420/?demo=live`: a live call with a suggested reply
   - `http://localhost:1420/?demo=ended`: after the call, with notes

   Make the browser window narrow (about 400 px) to match the app.
6. Press **Ctrl+C** in the terminal to stop it.

---

## Option C: run the real app from source

Use this when you want to change code and see it immediately.

### One-time setup

**Mac**
1. Open Terminal and install Apple's developer tools: `xcode-select --install` (click Install, wait).
2. Install **Node.js LTS** from nodejs.org.
3. Install **Rust**: paste this into Terminal, press Enter, and accept the defaults:
   ```
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```
   Then close and reopen Terminal.

**Windows**
1. Install **Microsoft C++ Build Tools** from visualstudio.microsoft.com/visual-cpp-build-tools. In the installer, tick **Desktop development with C++** and install.
2. Install **Node.js LTS** from nodejs.org.
3. Install **Rust** from **rustup.rs** (download `rustup-init.exe` and accept the defaults).
4. Restart your computer.

### Get the code and run it
```
git clone https://github.com/YashNagayach/NarenAI.git
cd NarenAI
npm install
npm run tauri dev
```
The first run compiles everything and takes **5–10 minutes**; later runs take seconds. The NarenAI window opens by itself. Edit files in `src/` (screens) and the window updates live; edits in `src-tauri/` (engine) rebuild automatically.

If `git` isn't installed, use **Code → Download ZIP** on GitHub instead of `git clone`.

### Run the automated tests
```
npm test
cd src-tauri
cargo test
```

### Build your own installer
```
npm run tauri build
```
The installer appears in `src-tauri/target/release/bundle/` (`dmg/` on Mac, `nsis/` on Windows).

---

## Making a new test build later

You don't need a terminal for this; it's all on the GitHub website.

1. **Pick a new version number.** In your repository, open `src-tauri/tauri.conf.json`, click the pencil icon, change `"version": "0.1.0"` to the next number (for example `0.1.1`), and click **Commit changes**.
2. **Start the build.** Open the **Actions** tab, click **Release** in the left list, then **Run workflow → Run workflow**.
3. Wait about 15–25 minutes for the green tick. The installers then appear on the **Releases** page as *NarenAI v0.1.1 (test build)*.

If you skip step 1, the build reuses the existing version's release page.
