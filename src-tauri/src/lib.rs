//! NarenAI: a fast, simple real-time meeting copilot.

pub mod audio;
pub mod detector;
pub mod engine;
pub mod llm;
pub mod openai;
pub mod prompts;
pub mod screen;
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
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Shortcuts {
    answer: &'static str,
    screen: &'static str,
    toggle: &'static str,
}

const fn shortcut_labels() -> Shortcuts {
    if cfg!(target_os = "macos") {
        Shortcuts { answer: "⌘⇧↩", screen: "⌥⌘↩", toggle: "⌘⇧Space" }
    } else {
        Shortcuts { answer: "Ctrl+Shift+Enter", screen: "Ctrl+Alt+Enter", toggle: "Ctrl+Shift+Space" }
    }
}

#[tauri::command]
fn bootstrap(engine: EngineState<'_>) -> Bootstrap {
    Bootstrap {
        settings: engine.settings(),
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

#[tauri::command]
fn start_session(engine: EngineState<'_>) -> Result<(), String> {
    engine.start_session()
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
fn explain_screen(engine: EngineState<'_>) {
    engine.explain_screen();
}

#[tauri::command]
fn ask(engine: EngineState<'_>, text: String, with_screen: bool) {
    engine.ask(text, with_screen);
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

fn create_main_window(app: &AppHandle, on_top: bool) -> tauri::Result<()> {
    #[allow(unused_mut)]
    let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("NarenAI")
        .inner_size(400.0, 660.0)
        .min_inner_size(340.0, 440.0)
        .resizable(true)
        .always_on_top(on_top)
        .on_navigation(is_app_url)
        .on_new_window(|_, _| NewWindowResponse::Deny);
    #[cfg(target_os = "macos")]
    {
        builder = builder
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true);
    }
    builder.build()?;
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
fn shortcut_screen() -> Shortcut {
    Shortcut::new(Some(primary_mod() | Modifiers::ALT), Code::Enter)
}
fn shortcut_toggle() -> Shortcut {
    Shortcut::new(Some(primary_mod() | Modifiers::SHIFT), Code::Space)
}

fn on_shortcut(app: &AppHandle, shortcut: &Shortcut) {
    let engine = app.state::<Arc<Engine>>().inner().clone();
    if *shortcut == shortcut_answer() {
        engine.answer_now();
    } else if *shortcut == shortcut_screen() {
        engine.explain_screen();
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
                (shortcut_screen(), "screen"),
                (shortcut_toggle(), "show/hide"),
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
            explain_screen,
            ask,
            cancel_answer,
            set_muted,
            generate_notes
        ])
        .run(tauri::generate_context!())
        .expect("error while running NarenAI");
}

#[cfg(test)]
mod tests {
    use super::*;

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
