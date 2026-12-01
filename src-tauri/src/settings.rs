//! Non-secret preferences, stored as JSON in the app config directory.
//! API keys never live here; see `secrets`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    General,
    Sales,
    Support,
    Technical,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnswerLength {
    #[default]
    Short,
    Detailed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Who the user is, what the meeting is about, notes to draw on.
    pub context: String,
    /// Comma- or newline-separated names and jargon for the recogniser.
    pub key_terms: String,
    pub mode: Mode,
    pub answer_length: AnswerLength,
    /// Suggest replies automatically when the other side asks something.
    pub auto_answer: bool,
    /// Speech language ("en", "es", … or "multi").
    pub language: String,
    pub model: String,
    /// Claude fast mode (premium pricing).
    pub turbo: bool,
    pub always_on_top: bool,
    pub onboarded: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            context: String::new(),
            key_terms: String::new(),
            mode: Mode::General,
            answer_length: AnswerLength::Short,
            auto_answer: true,
            language: "en".into(),
            model: crate::llm::DEFAULT_MODEL.into(),
            turbo: false,
            always_on_top: true,
            onboarded: false,
        }
    }
}

impl Settings {
    pub fn key_terms_list(&self) -> Vec<String> {
        self.key_terms
            .split([',', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// Clamp anything a hand-edited file could break.
    pub fn sanitized(mut self) -> Self {
        if !crate::llm::MODELS.iter().any(|(id, _)| *id == self.model) {
            self.model = crate::llm::DEFAULT_MODEL.into();
        }
        if self.language.trim().is_empty() {
            self.language = "en".into();
        }
        const MAX_CONTEXT: usize = 60_000;
        if self.context.len() > MAX_CONTEXT {
            let mut cut = MAX_CONTEXT;
            while !self.context.is_char_boundary(cut) {
                cut -= 1;
            }
            self.context.truncate(cut);
        }
        self
    }
}

pub fn path(config_dir: &Path) -> PathBuf {
    config_dir.join("settings.json")
}

pub fn load(config_dir: &Path) -> Settings {
    std::fs::read_to_string(path(config_dir))
        .ok()
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .unwrap_or_default()
        .sanitized()
}

pub fn save(config_dir: &Path, settings: &Settings) -> std::io::Result<()> {
    std::fs::create_dir_all(config_dir)?;
    let tmp = config_dir.join("settings.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(settings)?)?;
    std::fs::rename(tmp, path(config_dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_fills_defaults() {
        let dir = std::env::temp_dir().join(format!("narenai-settings-{}", std::process::id()));
        let s = Settings {
            context: "PM at Acme".into(),
            mode: Mode::Sales,
            ..Default::default()
        };
        save(&dir, &s).unwrap();
        assert_eq!(load(&dir), s);
        std::fs::write(path(&dir), r#"{"mode":"technical"}"#).unwrap();
        let partial = load(&dir);
        assert_eq!(partial.mode, Mode::Technical);
        assert!(partial.auto_answer);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn sanitizes_unknown_model_and_splits_terms() {
        let s = Settings {
            model: "gpt-whatever".into(),
            key_terms: "Acme, Kubernetes\nJane Doe,,".into(),
            ..Default::default()
        }
        .sanitized();
        assert_eq!(s.model, crate::llm::DEFAULT_MODEL);
        assert_eq!(s.key_terms_list(), vec!["Acme", "Kubernetes", "Jane Doe"]);
    }
}
