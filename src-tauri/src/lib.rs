//! NarenAI: a fast, simple real-time meeting copilot.

pub mod audio;
pub mod detector;
pub mod engine;
pub mod history;
pub mod llm;
pub mod openai;
pub mod prompts;
pub mod report;
pub mod resume;
pub mod secrets;
pub mod settings;
pub mod stt;
pub mod transcript;

use std::sync::Arc;

use serde::Serialize;
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use engine::{Emit, Engine};
use secrets::Provider;
use settings::Settings;

type EngineState<'a> = State<'a, Arc<Engine>>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModelOption {
    id: &'static str,
    label: &'static str,
    provider: llm::AiProvider,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LanguageOption {
    code: &'static str,
    label: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Bootstrap {
    settings: Settings,
    has_anthropic_key: bool,
    has_openai_key: bool,
    has_deepgram_key: bool,
    live: bool,
    platform: &'static str,
    version: &'static str,
    models: Vec<ModelOption>,
    shortcuts: Shortcuts,
    /// The saved intro matches the current resume and style.
    intro_fresh: bool,
    languages: Vec<LanguageOption>,
    keep_days_choices: &'static [u32],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Shortcuts {
    answer: &'static str,
    toggle: &'static str,
    /// Switch between automatic and manual answering.
    mode: &'static str,
}

const fn shortcut_labels() -> Shortcuts {
    if cfg!(target_os = "macos") {
        Shortcuts { answer: "⌘⇧↩", toggle: "⌘⇧Space", mode: "⌘⇧." }
    } else {
        Shortcuts { answer: "Ctrl+Shift+Enter", toggle: "Ctrl+Shift+Space", mode: "Ctrl+Shift+." }
    }
}

#[tauri::command]
fn bootstrap(engine: EngineState<'_>) -> Bootstrap {
    let settings = engine.settings();
    Bootstrap {
        intro_fresh: settings.fresh_intro().is_some(),
        settings,
        has_anthropic_key: engine.secrets.has(Provider::Anthropic),
        has_openai_key: engine.secrets.has(Provider::OpenAi),
        has_deepgram_key: engine.secrets.has(Provider::Deepgram),
        live: engine.is_live(),
        platform: std::env::consts::OS,
        version: env!("CARGO_PKG_VERSION"),
        models: llm::MODELS
            .iter()
            .map(|m| ModelOption {
                id: m.id,
                label: m.label,
                provider: m.provider,
            })
            .collect(),
        shortcuts: shortcut_labels(),
        languages: settings::CALL_LANGUAGES
            .iter()
            .map(|(code, label)| LanguageOption { code, label })
            .collect(),
        keep_days_choices: settings::KEEP_DAYS_CHOICES,
    }
}

#[tauri::command]
fn save_settings(engine: EngineState<'_>, settings: Settings) -> Result<Settings, String> {
    engine.update_settings(settings)
}

/// Validates the key with the provider, then stores it in the OS keychain.
/// Returns an optional warning (e.g. keychain unavailable).
#[tauri::command]
async fn save_key(engine: EngineState<'_>, provider: Provider, key: String) -> Result<Option<String>, String> {
    let key = key.trim().to_string();
    if key.is_empty() {
        return Err("Paste your key first.".into());
    }
    match provider {
        Provider::Anthropic => llm::validate_key(engine.http(), &key).await?,
        Provider::OpenAi => openai::validate_key(engine.http(), &key).await?,
        Provider::Deepgram => stt::validate_key(engine.http(), &key).await?,
    }
    Ok(engine.secrets.set(provider, &key))
}

/// Read a resume file (PDF, .docx or text) and return its text.
#[tauri::command]
async fn import_resume(file_name: String, bytes: Vec<u8>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || resume::extract_text(&file_name, &bytes))
        .await
        .map_err(|e| e.to_string())?
}

/// Save the after-call review as a .docx in Downloads (opens in Google Docs,
/// Word or Pages) and show it in Finder / Explorer. Returns the file path.
#[tauri::command]
async fn export_report(app: AppHandle, markdown: String) -> Result<String, String> {
    use tauri_plugin_opener::OpenerExt;
    let now = chrono::Local::now();
    let title = format!("Interview review — {}", now.format("%-d %B %Y, %H:%M"));
    let bytes = report::docx_bytes(&title, &markdown)?;
    let dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().document_dir())
        .map_err(|e| format!("Couldn't find your Downloads folder: {e}"))?;
    let path = dir.join(format!("NarenAI review {}.docx", now.format("%Y-%m-%d %H-%M")));
    std::fs::write(&path, bytes).map_err(|e| format!("Couldn't save the file: {e}"))?;
    let _ = app.opener().reveal_item_in_dir(&path);
    Ok(path.to_string_lossy().into_owned())
}

/// Write (or rewrite) the intro from the current resume.
#[tauri::command]
async fn generate_intro(engine: EngineState<'_>) -> Result<String, String> {
    let engine = engine.inner().clone();
    engine.generate_intro().await
}

#[tauri::command]
fn start_session(engine: EngineState<'_>, continue_call: Option<bool>) -> Result<(), String> {
    engine.start_session(continue_call.unwrap_or(false))
}

#[tauri::command]
fn stop_session(engine: EngineState<'_>) {
    engine.stop_session();
}

#[tauri::command]
fn answer_now(engine: EngineState<'_>) {
    engine.answer_now();
}

#[tauri::command]
fn ask(engine: EngineState<'_>, text: String, think_harder: Option<bool>) {
    engine.ask(text, think_harder.unwrap_or(false));
}

#[tauri::command]
fn quick_action(engine: EngineState<'_>, action: prompts::Action) {
    engine.quick_action(action);
}

#[tauri::command]
fn answer_turn(engine: EngineState<'_>, turn_id: u64) {
    engine.answer_turn(turn_id);
}

#[tauri::command]
fn set_paused(engine: EngineState<'_>, paused: bool) {
    engine.set_paused(paused);
}

#[tauri::command]
fn clear_context(engine: EngineState<'_>) {
    engine.clear_context();
}

#[tauri::command]
fn list_calls(engine: EngineState<'_>) -> Vec<history::PastCall> {
    engine.list_calls()
}

#[tauri::command]
fn read_call(engine: EngineState<'_>, id: String) -> Result<String, String> {
    engine.read_call(&id)
}

#[tauri::command]
fn delete_call(engine: EngineState<'_>, id: String) -> Result<(), String> {
    engine.delete_call(&id)
}

#[tauri::command]
fn delete_all_calls(engine: EngineState<'_>) -> usize {
    engine.delete_all_calls()
}

#[tauri::command]
fn set_auto_answer(engine: EngineState<'_>, on: bool) -> Settings {
    engine.set_auto_answer(on)
}

#[tauri::command]
fn cancel_answer(engine: EngineState<'_>) {
    engine.cancel_answer();
}

#[tauri::command]
fn set_muted(engine: EngineState<'_>, muted: bool) {
    engine.set_muted(muted);
}

#[tauri::command]
fn generate_notes(engine: EngineState<'_>) {
    engine.generate_notes();
}

/// Only NarenAI's own bundled pages may load in its webview.
fn is_app_url(url: &url::Url) -> bool {
    match url.scheme() {
        "tauri" => true,
        "http" | "https" => match url.host_str() {
            Some("tauri.localhost") => true,
            Some("localhost") => cfg!(debug_assertions) && url.port() == Some(1420),
            _ => false,
        },
        _ => false,
    }
}

/// Default panel size: 30% of the screen's width and 80% of its height,
/// centred. After the first launch the user's own size and position are
/// restored by the window-state plugin.
fn default_panel_size(app: &AppHandle) -> (f64, f64) {
    app.primary_monitor()
        .ok()
        .flatten()
        .map(|m| {
            let area = m.work_area().size;
            panel_size(area.width as f64, area.height as f64, m.scale_factor())
        })
        .unwrap_or((420.0, 720.0))
}

/// 30% × 80% of the usable screen area, in logical pixels, within sane bounds.
fn panel_size(physical_w: f64, physical_h: f64, scale: f64) -> (f64, f64) {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let (w, h) = (physical_w / scale, physical_h / scale);
    ((w * 0.30).clamp(360.0, 720.0), (h * 0.80).clamp(460.0, 1400.0))
}

fn create_main_window(app: &AppHandle, on_top: bool) -> tauri::Result<()> {
    let (w, h) = default_panel_size(app);
    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("NarenAI")
        .inner_size(w, h)
        .min_inner_size(320.0, 380.0)
        .center()
        .resizable(true)
        // A floating, see-through panel: the page draws its own translucent
        // background (opacity is a setting) and its own title bar.
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(on_top)
        .on_navigation(is_app_url)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()?;
    Ok(())
}

fn primary_mod() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers::SUPER
    } else {
        Modifiers::CONTROL
    }
}

fn shortcut_answer() -> Shortcut {
    Shortcut::new(Some(primary_mod() | Modifiers::SHIFT), Code::Enter)
}
fn shortcut_mode() -> Shortcut {
    Shortcut::new(Some(primary_mod() | Modifiers::SHIFT), Code::Period)
}
fn shortcut_toggle() -> Shortcut {
    Shortcut::new(Some(primary_mod() | Modifiers::SHIFT), Code::Space)
}

fn on_shortcut(app: &AppHandle, shortcut: &Shortcut) {
    let engine = app.state::<Arc<Engine>>().inner().clone();
    if *shortcut == shortcut_answer() {
        engine.answer_now();
    } else if *shortcut == shortcut_mode() {
        engine.toggle_auto_answer();
    } else if *shortcut == shortcut_toggle() {
        if let Some(w) = app.get_webview_window("main") {
            if w.is_visible().unwrap_or(true) && w.is_focused().unwrap_or(false) {
                let _ = w.hide();
            } else {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE | tauri_plugin_window_state::StateFlags::POSITION,
                )
                .build(),
        )
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        on_shortcut(app, shortcut);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let data_dir = app.path().app_data_dir()?;
            let handle = app.handle().clone();
            let emit: Emit = Arc::new(move |ev| {
                let _ = handle.emit("narenai", ev);
            });
            let engine = Engine::new(emit, config_dir, data_dir);
            let on_top = engine.settings().always_on_top;
            app.manage(engine);
            create_main_window(app.handle(), on_top)?;

            let gs = app.global_shortcut();
            for (sc, name) in [
                (shortcut_answer(), "answer"),
                (shortcut_toggle(), "show/hide"),
                (shortcut_mode(), "auto/manual"),
            ] {
                if let Err(e) = gs.register(sc) {
                    log::warn!("couldn't register {name} shortcut: {e}");
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            save_settings,
            save_key,
            start_session,
            stop_session,
            answer_now,
            ask,
            quick_action,
            answer_turn,
            set_paused,
            clear_context,
            list_calls,
            read_call,
            delete_call,
            delete_all_calls,
            cancel_answer,
            set_auto_answer,
            set_muted,
            generate_notes,
            import_resume,
            generate_intro,
            export_report
        ])
        .run(tauri::generate_context!())
        .expect("error while running NarenAI");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_panel_is_30_by_80_percent_of_the_screen() {
        // 1440×900 laptop screen (Retina reports physical pixels at 2×).
        assert_eq!(panel_size(2880.0, 1800.0, 2.0), (432.0, 720.0));
        assert_eq!(panel_size(1920.0, 1080.0, 1.0), (576.0, 864.0));
        // Tiny or huge screens stay usable.
        assert_eq!(panel_size(1024.0, 600.0, 1.0), (360.0, 480.0));
        assert_eq!(panel_size(5120.0, 2880.0, 1.0).0, 720.0);
    }

    #[test]
    fn navigation_is_locked_to_app_pages() {
        let ok = |s: &str| is_app_url(&url::Url::parse(s).unwrap());
        assert!(ok("tauri://localhost/index.html"));
        assert!(ok("http://tauri.localhost/"));
        assert!(!ok("https://attacker.example/exploit"));
        assert!(!ok("http://localhost:8080/"));
        assert!(!ok("file:///etc/passwd"));
    }
}
