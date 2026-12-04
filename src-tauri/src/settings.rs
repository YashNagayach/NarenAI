//! Non-secret preferences, stored as JSON in the app config directory.
//! API keys never live here; see `secrets`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// How answers sound. The same for every user (not editable).
pub const ANSWER_STYLE: &str = "\
Answer as me, a professional in a real interview, speaking naturally.
- Sound like a real Indian professional talking, not an AI tool and not a textbook. Natural spoken words like \"basically\", \"so\", \"actually\" or \"like\" are fine where a person would really use them, but don't open every answer the same way.
- Talk like a team member: say \"we\" for work done in a team or at a company (\"we moved to Compose\", \"in our app we cache this\"). Use \"I\" rarely, only for a personal view or something I did alone. Never start several sentences with \"I\".
- Don't frame answers with the technology name, like \"In Android…\", \"In Kotlin…\" or \"In React…\"; everyone already knows what the interview is about. Get straight to the point.
- Be practical, the way an experienced senior engineer answers: what we actually do and why, from real work. No bookish definitions, no theory dumps.
- One single paragraph, under 100 words. No bullet points, no headings, no lists, no colons introducing lists.
- Avoid phrases that sound written by AI, such as \"Additionally\", \"Furthermore\", \"In summary\", \"It's worth noting\", \"leverage\" or \"robust\". Plain spoken English.
- Don't pile on examples; one quick real-world detail is enough when it helps.
- For questions about my projects, experience or behaviour, answer from my resume.
- Never say things like \"in an interview I would say\", \"as per my resume\" or \"it's not mentioned in the resume\".

Coding questions are the exception. When I'm asked to write code or solve a coding problem, don't use the paragraph style; use this structure in Markdown:
**Problem**: restate what's being asked in one or two sentences.
**Approach**: explain the approach properly in about 80 to 100 words: the idea, the intuition for why it works, the key steps in order, and any edge cases worth handling. Write it the way I'd explain it out loud before coding.
Then the complete solution in one fenced code block tagged with its language (for example ```kotlin), with a short one-line comment for every line of code explaining what it does. Put each comment on its own line directly above the code it explains (not at the end of the line), so lines stay short. Keep lines under about 60 characters. The code must be correct and produce the right output.
**Complexity**: time and space complexity, each with a one-line reason.
Write the code in the programming language being discussed in this conversation; if none has come up, use the language my resume shows I use most.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextSize {
    Small,
    #[default]
    Medium,
    Large,
}

/// Languages Deepgram nova-3 transcribes live: (code, label). "multi" follows
/// speakers who switch between English and other supported languages.
pub const CALL_LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("multi", "Mixed (switches language)"),
    ("hi", "Hindi"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("pt", "Portuguese"),
    ("it", "Italian"),
    ("nl", "Dutch"),
    ("ru", "Russian"),
    ("ja", "Japanese"),
];

/// How long saved calls are kept; 0 means until you delete them.
pub const KEEP_DAYS_CHOICES: &[u32] = &[1, 7, 30, 90, 0];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Resume text. Required before a call.
    pub resume: String,
    /// Keep the resume for future calls (otherwise it lives only until quit).
    pub remember_resume: bool,
    /// Pre-written intro (under 100 words), generated from the resume.
    pub intro: String,
    /// Fingerprint of the resume the intro was written from.
    pub intro_source: u64,
    /// Answer automatically when the other side finishes a question.
    pub auto_answer: bool,
    pub model: String,
    /// OpenAI fast mode (priority processing): faster answers, about 2× the price.
    pub turbo: bool,
    pub always_on_top: bool,
    /// Background opacity of the floating panel, 0.3–1.0.
    pub overlay_opacity: f32,
    pub text_size: TextSize,
    pub onboarded: bool,
    /// Language spoken on calls (a `CALL_LANGUAGES` code).
    pub call_language: String,
    /// Language for answers and reviews; empty means the language of the call.
    pub answer_language: String,
    /// Save each call's transcript and review on this computer.
    pub save_history: bool,
    /// Delete saved calls older than this many days (0: keep until deleted).
    pub keep_days: u32,
    /// Ask Deepgram not to use call audio to improve its models (`mip_opt_out`).
    pub opt_out_of_training: bool,
    /// Stop listening after 10 minutes with nobody speaking.
    pub auto_stop: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            resume: String::new(),
            remember_resume: true,
            intro: String::new(),
            intro_source: 0,
            auto_answer: true,
            model: crate::llm::DEFAULT_MODEL.into(),
            turbo: false,
            always_on_top: true,
            overlay_opacity: 0.6,
            text_size: TextSize::Medium,
            onboarded: false,
            call_language: "en".into(),
            answer_language: String::new(),
            save_history: true,
            keep_days: 30,
            opt_out_of_training: true,
            auto_stop: true,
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
    /// Fingerprint of what the intro depends on, to know when it's stale.
    pub fn intro_fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.resume.trim().hash(&mut h);
        ANSWER_STYLE.hash(&mut h);
        if !self.answer_language.is_empty() {
            self.answer_language.hash(&mut h);
        }
        h.finish()
    }

    /// The intro, if it was written from the current resume.
    pub fn fresh_intro(&self) -> Option<&str> {
        let intro = self.intro.trim();
        (!intro.is_empty() && self.intro_source == self.intro_fingerprint()).then_some(intro)
    }

    /// Clamp anything a hand-edited file could break.
    pub fn sanitized(mut self) -> Self {
        if !crate::llm::MODELS.iter().any(|m| m.id == self.model) {
            self.model = crate::llm::DEFAULT_MODEL.into();
        }
        if !self.overlay_opacity.is_finite() {
            self.overlay_opacity = 0.6;
        }
        self.overlay_opacity = self.overlay_opacity.clamp(0.3, 1.0);
        truncate(&mut self.resume, 60_000);
        if !CALL_LANGUAGES.iter().any(|(c, _)| *c == self.call_language) {
            self.call_language = "en".into();
        }
        let answer_ok = self.answer_language.is_empty()
            || CALL_LANGUAGES.iter().any(|(c, _)| *c == self.answer_language && *c != "multi");
        if !answer_ok {
            self.answer_language.clear();
        }
        if !KEEP_DAYS_CHOICES.contains(&self.keep_days) {
            self.keep_days = 30;
        }
        // A new resume means a fresh start: the old intro no longer applies.
        if self.fresh_intro().is_none() {
            self.intro.clear();
            self.intro_source = 0;
        }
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
            ..Default::default()
        };
        save(&dir, &s).unwrap();
        assert_eq!(load(&dir), s);
        // Files from older versions had mode/context/answerStyle/theme/language.
        std::fs::write(
            path(&dir),
            r#"{"mode":"sales","context":"x","answerStyle":"y","theme":"light","language":"hi","autoAnswer":false,"model":"claude-opus-5-5"}"#,
        )
        .unwrap();
        let old = load(&dir);
        assert!(!old.auto_answer);
        assert_eq!(old.model, crate::llm::DEFAULT_MODEL, "Anthropic models are no longer offered");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn forgets_resume_on_disk_when_not_remembered() {
        let dir = tmpdir("forget");
        let mut s = Settings {
            resume: "secret resume".into(),
            intro: "Hi, I'm…".into(),
            remember_resume: false,
            ..Default::default()
        };
        s.intro_source = s.intro_fingerprint();
        save(&dir, &s).unwrap();
        let loaded = load(&dir);
        assert!(loaded.resume.is_empty());
        assert!(loaded.intro.is_empty());
        assert!(!loaded.remember_resume);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_new_resume_drops_the_old_intro() {
        let mut s = Settings {
            resume: "v1".into(),
            intro: "Hello".into(),
            ..Default::default()
        };
        s.intro_source = s.intro_fingerprint();
        assert_eq!(s.fresh_intro(), Some("Hello"));
        s.resume = "v2".into();
        assert_eq!(s.fresh_intro(), None);
        let s = s.sanitized();
        assert!(s.intro.is_empty(), "stale intro is cleared");
    }

    #[test]
    fn sanitizes_values() {
        let s = Settings {
            model: "gpt-whatever".into(),
            overlay_opacity: 5.0,
            ..Default::default()
        }
        .sanitized();
        assert_eq!(s.model, crate::llm::DEFAULT_MODEL);
        assert_eq!(s.overlay_opacity, 1.0);
    }

    #[test]
    fn privacy_defaults_and_unknown_languages() {
        let d = Settings::default();
        assert!(d.opt_out_of_training && d.auto_stop && d.save_history);
        assert_eq!(d.keep_days, 30);
        let s = Settings {
            call_language: "xx".into(),
            answer_language: "multi".into(),
            keep_days: 12,
            ..Default::default()
        }
        .sanitized();
        assert_eq!(s.call_language, "en");
        assert_eq!(s.answer_language, "");
        assert_eq!(s.keep_days, 30);
    }

    #[test]
    fn style_covers_coding_questions() {
        assert!(ANSWER_STYLE.contains("**Problem**"));
        assert!(ANSWER_STYLE.contains("comment for every line"));
        assert!(ANSWER_STYLE.contains("directly above the code"));
        assert!(ANSWER_STYLE.contains("**Complexity**"));
        assert!(ANSWER_STYLE.contains("language being discussed"));
        assert!(ANSWER_STYLE.contains("80 to 100 words"));
    }

    #[test]
    fn style_sounds_like_a_team_member_without_tech_framing() {
        assert!(ANSWER_STYLE.contains("say \"we\""));
        assert!(ANSWER_STYLE.contains("\"In Android…\""));
    }
}
