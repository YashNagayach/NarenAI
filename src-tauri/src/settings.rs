//! Non-secret preferences, stored as JSON in the app config directory.
//! API keys never live here; see `secrets`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// How answers should sound. Shown (and editable) in Settings.
pub const DEFAULT_STYLE: &str = "\
Answer as me, a professional in a real interview, speaking naturally.
- Sound like a real Indian professional talking, not an AI tool and not a textbook. Natural spoken words like \"basically\", \"so\", \"actually\" or \"like\" are fine where a person would really use them.
- Be practical, the way an experienced senior engineer answers: what I actually do and why, from real work. No bookish theory.
- One single paragraph, under 100 words. No bullet points, no headings, no lists.
- Don't pile on examples; one quick real-world detail is enough when it helps.
- No code unless the question asks for code.
- For questions about my projects, experience or behaviour, answer from my resume in the first person.
- Never say things like \"in an interview I would say\", \"as per my resume\" or \"it's not mentioned in the resume\".";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextSize {
    Small,
    #[default]
    Medium,
    Large,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Resume text. Required before a call.
    pub resume: String,
    /// Keep the resume for future calls (otherwise it lives only until quit).
    pub remember_resume: bool,
    /// Optional extra notes: the role you're interviewing for, the company…
    pub context: String,
    /// How answers should sound.
    pub answer_style: String,
    /// Pre-written intro (under 100 words), generated from the resume.
    pub intro: String,
    /// Fingerprint of the resume + style the intro was written from.
    pub intro_source: u64,
    /// Comma- or newline-separated names and jargon for the recogniser.
    pub key_terms: String,
    /// Answer automatically when the other side finishes a question.
    pub auto_answer: bool,
    /// Speech language ("en", "es", … or "multi").
    pub language: String,
    pub model: String,
    /// Provider fast mode (premium pricing).
    pub turbo: bool,
    pub always_on_top: bool,
    /// Background opacity of the floating panel, 0.3–1.0.
    pub overlay_opacity: f32,
    pub text_size: TextSize,
    pub theme: Theme,
    pub onboarded: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            resume: String::new(),
            remember_resume: true,
            context: String::new(),
            answer_style: DEFAULT_STYLE.into(),
            intro: String::new(),
            intro_source: 0,
            key_terms: String::new(),
            auto_answer: true,
            language: "en".into(),
            model: crate::llm::DEFAULT_MODEL.into(),
            turbo: false,
            always_on_top: true,
            overlay_opacity: 0.82,
            text_size: TextSize::Medium,
            theme: Theme::Dark,
            onboarded: false,
        }
    }
}

fn truncate(s: &mut String, max: usize) {
    if s.len() > max {
        let mut cut = max;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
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

    /// Fingerprint of what the intro depends on, to know when it's stale.
    pub fn intro_fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.resume.trim().hash(&mut h);
        self.answer_style.trim().hash(&mut h);
        self.context.trim().hash(&mut h);
        h.finish()
    }

    /// The intro, if it was written from the current resume and style.
    pub fn fresh_intro(&self) -> Option<&str> {
        let intro = self.intro.trim();
        (!intro.is_empty() && self.intro_source == self.intro_fingerprint()).then_some(intro)
    }

    /// Clamp anything a hand-edited file could break.
    pub fn sanitized(mut self) -> Self {
        if !crate::llm::MODELS.iter().any(|m| m.id == self.model) {
            self.model = crate::llm::DEFAULT_MODEL.into();
        }
        if self.language.trim().is_empty() {
            self.language = "en".into();
        }
        if self.answer_style.trim().is_empty() {
            self.answer_style = DEFAULT_STYLE.into();
        }
        if !self.overlay_opacity.is_finite() {
            self.overlay_opacity = 0.82;
        }
        self.overlay_opacity = self.overlay_opacity.clamp(0.3, 1.0);
        truncate(&mut self.resume, 60_000);
        truncate(&mut self.context, 20_000);
        truncate(&mut self.answer_style, 8_000);
        self
    }

    /// What goes to disk: the resume and intro only if the user wants them remembered.
    fn for_disk(&self) -> Settings {
        let mut s = self.clone();
        if !s.remember_resume {
            s.resume.clear();
            s.intro.clear();
            s.intro_source = 0;
        }
        s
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
    std::fs::write(&tmp, serde_json::to_vec_pretty(&settings.for_disk())?)?;
    std::fs::rename(tmp, path(config_dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("narenai-settings-{tag}-{}", std::process::id()))
    }

    #[test]
    fn round_trips_and_ignores_old_fields() {
        let dir = tmpdir("rt");
        let s = Settings {
            resume: "Android engineer, 5 years".into(),
            context: "Interviewing at Acme".into(),
            ..Default::default()
        };
        save(&dir, &s).unwrap();
        assert_eq!(load(&dir), s);
        // Files from v0.1 had mode/answerLength; they must still load.
        std::fs::write(path(&dir), r#"{"mode":"sales","answerLength":"short","autoAnswer":false}"#).unwrap();
        let old = load(&dir);
        assert!(!old.auto_answer);
        assert_eq!(old.answer_style, DEFAULT_STYLE);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn forgets_resume_on_disk_when_not_remembered() {
        let dir = tmpdir("forget");
        let s = Settings {
            resume: "secret resume".into(),
            intro: "Hi, I'm…".into(),
            remember_resume: false,
            ..Default::default()
        };
        save(&dir, &s).unwrap();
        let loaded = load(&dir);
        assert!(loaded.resume.is_empty());
        assert!(loaded.intro.is_empty());
        assert!(!loaded.remember_resume);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn intro_goes_stale_when_resume_changes() {
        let mut s = Settings {
            resume: "v1".into(),
            intro: "Hello".into(),
            ..Default::default()
        };
        s.intro_source = s.intro_fingerprint();
        assert_eq!(s.fresh_intro(), Some("Hello"));
        s.resume = "v2".into();
        assert_eq!(s.fresh_intro(), None);
    }

    #[test]
    fn sanitizes_values() {
        let s = Settings {
            model: "gpt-whatever".into(),
            key_terms: "Acme, Kubernetes\nJane Doe,,".into(),
            overlay_opacity: 5.0,
            answer_style: "  ".into(),
            ..Default::default()
        }
        .sanitized();
        assert_eq!(s.model, crate::llm::DEFAULT_MODEL);
        assert_eq!(s.key_terms_list(), vec!["Acme", "Kubernetes", "Jane Doe"]);
        assert_eq!(s.overlay_opacity, 1.0);
        assert_eq!(s.answer_style, DEFAULT_STYLE);
    }
}
