//! API keys live in the OS credential store (macOS Keychain, Windows
//! Credential Manager), never in settings files and never in the webview.

use std::collections::HashMap;

use parking_lot::Mutex;

const SERVICE: &str = "app.narenai.desktop";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Anthropic,
    Deepgram,
    OpenAi,
}

impl Provider {
    /// The key needed to answer with this AI provider.
    pub fn for_ai(ai: crate::llm::AiProvider) -> Self {
        match ai {
            crate::llm::AiProvider::Anthropic => Provider::Anthropic,
            crate::llm::AiProvider::OpenAi => Provider::OpenAi,
        }
    }

    fn account(self) -> &'static str {
        match self {
            Provider::Anthropic => "anthropic-api-key",
            Provider::Deepgram => "deepgram-api-key",
            Provider::OpenAi => "openai-api-key",
        }
    }
}

/// Keychain-backed store with an in-memory cache, so the keychain is read
/// once per launch rather than on every request.
#[derive(Default)]
pub struct Secrets {
    cache: Mutex<HashMap<Provider, String>>,
}

impl Secrets {
    pub fn get(&self, p: Provider) -> Option<String> {
        if let Some(v) = self.cache.lock().get(&p) {
            return Some(v.clone());
        }
        let value = keyring::Entry::new(SERVICE, p.account())
            .and_then(|e| e.get_password())
            .ok()
            .filter(|v| !v.trim().is_empty())?;
        self.cache.lock().insert(p, value.clone());
        Some(value)
    }

    /// Stores the key. If the OS store is unavailable the key is kept for this
    /// launch only, and the returned warning says so.
    pub fn set(&self, p: Provider, value: &str) -> Option<String> {
        let value = value.trim().to_string();
        self.cache.lock().insert(p, value.clone());
        match keyring::Entry::new(SERVICE, p.account()).and_then(|e| e.set_password(&value)) {
            Ok(()) => None,
            Err(e) => {
                log::warn!("credential store unavailable: {e}");
                Some("Your system keychain isn't available, so this key will be forgotten when NarenAI quits.".into())
            }
        }
    }

    pub fn has(&self, p: Provider) -> bool {
        self.get(p).is_some()
    }
}
