//! Live transcript model built from streaming STT results.
//!
//! Deepgram sends interim hypotheses, then `is_final` segments that add up to
//! an utterance, then `speech_final` (or a separate `UtteranceEnd`) when the
//! speaker pauses. Each speaker has at most one open turn at a time.

use serde::Serialize;

use crate::detector::similarity;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Speaker {
    Them,
    You,
}

impl Speaker {
    pub fn from_channel(ch: usize) -> Self {
        if ch == 0 {
            Speaker::Them
        } else {
            Speaker::You
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Speaker::Them => "Them",
            Speaker::You => "You",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub id: u64,
    pub speaker: Speaker,
    /// Finalised text.
    pub text: String,
    /// Current interim hypothesis appended after `text`.
    pub interim: String,
    pub open: bool,
    /// Session-relative start time in seconds.
    pub start: f64,
}

impl Turn {
    pub fn full_text(&self) -> String {
        join(&self.text, &self.interim)
    }
}

fn join(a: &str, b: &str) -> String {
    match (a.trim().is_empty(), b.trim().is_empty()) {
        (true, _) => b.trim().to_string(),
        (_, true) => a.trim().to_string(),
        _ => format!("{} {}", a.trim(), b.trim()),
    }
}

#[derive(Default)]
pub struct Transcript {
    turns: Vec<Turn>,
    next_id: u64,
}

/// What changed, so callers can react (UI update, question detection).
#[derive(Debug, Clone)]
pub struct Update {
    pub turn: Turn,
    /// The turn just closed (speaker paused).
    pub closed: bool,
}

impl Transcript {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn turns(&self) -> &[Turn] {
        &self.turns
    }

    fn open_turn_mut(&mut self, speaker: Speaker) -> Option<&mut Turn> {
        self.turns
            .iter_mut()
            .rev()
            .find(|t| t.speaker == speaker && t.open)
    }

    fn open_or_create(&mut self, speaker: Speaker, start: f64) -> &mut Turn {
        if self.open_turn_mut(speaker).is_none() {
            self.next_id += 1;
            self.turns.push(Turn {
                id: self.next_id,
                speaker,
                text: String::new(),
                interim: String::new(),
                open: true,
                start,
            });
        }
        self.open_turn_mut(speaker).expect("just created")
    }

    /// Apply one STT result. Returns the updated turn, if anything changed.
    pub fn apply_result(
        &mut self,
        speaker: Speaker,
        text: &str,
        is_final: bool,
        speech_final: bool,
        start: f64,
    ) -> Option<Update> {
        let text = text.trim();
        if text.is_empty() {
            // An empty final can still end the turn.
            if speech_final {
                return self.close(speaker);
            }
            return None;
        }

        // Echo guard: if you're on speakers, the mic re-hears the other side.
        // Drop "You" text that just repeats recent "Them" speech.
        if speaker == Speaker::You && is_final && self.is_echo(text, start) {
            return None;
        }

        let turn = self.open_or_create(speaker, start);
        if is_final {
            turn.text = join(&turn.text, text);
            turn.interim.clear();
        } else {
            turn.interim = text.to_string();
        }
        if speech_final {
            turn.open = false;
        }
        Some(Update {
            turn: turn.clone(),
            closed: speech_final,
        })
    }

    /// Speaker paused (UtteranceEnd). Closes their open turn.
    pub fn close(&mut self, speaker: Speaker) -> Option<Update> {
        let turn = self.open_turn_mut(speaker)?;
        if !turn.interim.is_empty() {
            turn.text = join(&turn.text, &turn.interim);
            turn.interim.clear();
        }
        turn.open = false;
        let turn = turn.clone();
        if turn.text.is_empty() {
            self.turns.retain(|t| t.id != turn.id);
            return None;
        }
        Some(Update { turn, closed: true })
    }

    fn is_echo(&self, text: &str, start: f64) -> bool {
        if crate::detector::word_count(text) < 3 {
            return false;
        }
        self.turns
            .iter()
            .rev()
            .take(6)
            .filter(|t| t.speaker == Speaker::Them && (start - t.start).abs() < 30.0)
            .any(|t| similarity(&t.full_text(), text) >= 0.6 || t.full_text().to_lowercase().contains(&text.to_lowercase()))
    }

    /// Most recent conversation as plain text, newest last, capped in size.
    pub fn render_recent(&self, max_chars: usize) -> String {
        let mut lines: Vec<String> = Vec::new();
        let mut used = 0;
        for t in self.turns.iter().rev() {
            let body = t.full_text();
            if body.is_empty() {
                continue;
            }
            let line = format!("{}: {}", t.speaker.label(), body);
            if used + line.len() > max_chars && !lines.is_empty() {
                break;
            }
            used += line.len() + 1;
            lines.push(line);
        }
        lines.reverse();
        lines.join("\n")
    }

    /// The whole transcript for notes and saving.
    pub fn render_all(&self) -> String {
        self.render_recent(usize::MAX)
    }

    /// The latest thing the other side said (open or closed).
    pub fn last_from(&self, speaker: Speaker) -> Option<&Turn> {
        self.turns
            .iter()
            .rev()
            .find(|t| t.speaker == speaker && !t.full_text().is_empty())
    }

    pub fn is_empty(&self) -> bool {
        self.turns.iter().all(|t| t.full_text().is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_turns_from_interims_and_finals() {
        let mut t = Transcript::new();
        t.apply_result(Speaker::Them, "what is", false, false, 0.0);
        let u = t.apply_result(Speaker::Them, "what is your", false, false, 0.1).unwrap();
        assert_eq!(u.turn.full_text(), "what is your");
        t.apply_result(Speaker::Them, "What is your timeline", true, false, 0.0);
        let u = t
            .apply_result(Speaker::Them, "for launch?", true, true, 1.2)
            .unwrap();
        assert!(u.closed);
        assert_eq!(u.turn.text, "What is your timeline for launch?");
        assert_eq!(t.turns().len(), 1);
        // Next speech opens a new turn.
        t.apply_result(Speaker::Them, "Also", false, false, 3.0);
        assert_eq!(t.turns().len(), 2);
    }

    #[test]
    fn speakers_have_independent_turns() {
        let mut t = Transcript::new();
        t.apply_result(Speaker::Them, "How are you", true, false, 0.0);
        t.apply_result(Speaker::You, "Doing well thanks", true, false, 0.5);
        assert_eq!(t.turns().len(), 2);
        assert_eq!(t.render_recent(1000), "Them: How are you\nYou: Doing well thanks");
    }

    #[test]
    fn utterance_end_closes_and_promotes_interim() {
        let mut t = Transcript::new();
        t.apply_result(Speaker::Them, "tell me about pricing", false, false, 0.0);
        let u = t.close(Speaker::Them).unwrap();
        assert!(u.closed);
        assert_eq!(u.turn.text, "tell me about pricing");
    }

    #[test]
    fn drops_mic_echo_of_other_side() {
        let mut t = Transcript::new();
        t.apply_result(Speaker::Them, "Can you walk me through the security model", true, true, 0.0);
        assert!(t
            .apply_result(Speaker::You, "walk me through the security model", true, false, 0.3)
            .is_none());
        assert!(t
            .apply_result(Speaker::You, "Sure, we encrypt everything at rest", true, false, 2.0)
            .is_some());
    }

    #[test]
    fn render_recent_caps_size_keeping_newest() {
        let mut t = Transcript::new();
        for i in 0..50 {
            t.apply_result(Speaker::Them, &format!("sentence number {i}"), true, true, i as f64);
        }
        let r = t.render_recent(100);
        assert!(r.len() <= 130);
        assert!(r.ends_with("sentence number 49"));
    }
}
