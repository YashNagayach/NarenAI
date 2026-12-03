//! Decides whether something the other side said is a question or request
//! that deserves a suggested reply. Deliberately conservative: a false
//! positive costs an API call and distracts the user; a miss is one hotkey away.

const FILLERS: &[&str] = &[
    "so", "ok", "okay", "alright", "all right", "and", "well", "great", "cool", "right", "now",
    "next", "um", "uh", "hmm", "yeah", "yes", "sure", "perfect", "awesome", "got it", "thanks",
    "thank you", "nice", "i see", "interesting", "and then", "also", "but",
];

const OPENERS: &[&str] = &[
    "what", "what's", "whats", "why", "why's", "how", "how's", "when", "where", "who", "whom",
    "whose", "which", "can you", "could you", "would you", "will you", "do you", "did you",
    "does", "do we", "did we", "is there", "are there", "is it", "is that", "are you", "have you",
    "has", "should", "shall", "can we", "could we", "would it", "tell me", "tell us",
    "walk me through", "walk us through", "explain", "describe", "talk me through",
    "talk us through", "give me", "give us", "help me understand", "help us understand",
    "i'd love to hear", "i'd like to hear", "i would like to hear", "i'd like to know",
    "i'm curious", "i am curious", "any thoughts", "thoughts on", "what about", "how about",
    "share",
];

const EMBEDDED: &[&str] = &[
    "what do you think", "how would you", "how do you", "what would you", "can you tell",
    "could you tell", "do you have", "any questions", "what are your", "what's your",
    "what is your", "how much", "how many", "how long", "is that right", "does that make sense",
];

fn normalize(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .replace(['\u{2019}', '\u{2018}'], "'")
}

fn strip_fillers(mut s: &str) -> &str {
    loop {
        let before = s;
        s = s.trim_start_matches([' ', ',', '.', '-', '…']);
        for f in FILLERS {
            if let Some(rest) = s.strip_prefix(f) {
                if rest.is_empty() || rest.starts_with([' ', ',', '.', '-']) {
                    s = rest;
                    break;
                }
            }
        }
        if s == before {
            return s;
        }
    }
}

fn starts_with_word(s: &str, phrase: &str) -> bool {
    s.strip_prefix(phrase)
        .map(|rest| rest.is_empty() || !rest.starts_with(|c: char| c.is_alphanumeric()))
        .unwrap_or(false)
}

/// The last sentence-ish clause, where a question usually lives.
fn last_clause(s: &str) -> &str {
    let trimmed = s.trim_end_matches(['?', '.', '!', ' ']);
    match trimmed.rfind(['.', '!', '?']) {
        Some(i) => &s[i + 1..],
        None => s,
    }
}

const INTRO: &[&str] = &[
    "tell me about yourself", "tell us about yourself", "introduce yourself", "your introduction",
    "brief introduction", "quick introduction", "short introduction", "a bit about yourself",
    "little bit about yourself", "little about yourself", "walk me through your background",
    "walk us through your background", "walk me through your resume", "walk me through your profile",
    "tell me about your background", "tell me something about yourself", "about your background",
];

/// "Tell me about yourself" and friends: answered from the saved intro.
pub fn is_intro_question(text: &str) -> bool {
    let t = normalize(text);
    INTRO.iter().any(|p| t.contains(p))
}

pub fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

pub fn is_question(text: &str) -> bool {
    let t = normalize(text);
    if word_count(&t) < 3 {
        return false;
    }
    if t.trim_end().ends_with('?') {
        return true;
    }
    let clause = strip_fillers(last_clause(&t).trim());
    let whole = strip_fillers(&t);
    if OPENERS
        .iter()
        .any(|p| starts_with_word(clause, p) || starts_with_word(whole, p))
    {
        return true;
    }
    EMBEDDED.iter().any(|p| t.contains(p))
}

/// Word-level similarity in 0..1 (Jaccard over lowercase words).
pub fn similarity(a: &str, b: &str) -> f32 {
    use std::collections::HashSet;
    let words = |s: &str| -> HashSet<String> {
        normalize(s)
            .split(|c: char| !c.is_alphanumeric() && c != '\'')
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect()
    };
    let (wa, wb) = (words(a), words(b));
    if wa.is_empty() && wb.is_empty() {
        return 1.0;
    }
    let inter = wa.intersection(&wb).count() as f32;
    let union = wa.union(&wb).count() as f32;
    inter / union
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_questions() {
        for q in [
            "What's your timeline for the rollout?",
            "so walk me through how pricing works",
            "Okay, can you share the latest numbers",
            "Tell me about the migration plan",
            "How would you handle a churned customer",
            "Great. And what about security reviews",
            "I'd love to hear your thoughts on the roadmap",
            "We shipped it last week. How did customers react",
            "do you have any questions for us",
        ] {
            assert!(is_question(q), "should detect: {q}");
        }
    }

    #[test]
    fn ignores_statements_and_acknowledgements() {
        for s in [
            "Yeah.",
            "Okay sounds good",
            "We shipped the release last Tuesday.",
            "Thanks everyone for joining today",
            "That makes sense to me",
            "Whatever works for the team is fine",
            "Somehow it worked out in the end",
        ] {
            assert!(!is_question(s), "should ignore: {s}");
        }
    }

    #[test]
    fn detects_intro_questions() {
        assert!(is_intro_question("So, to start, can you tell me about yourself?"));
        assert!(is_intro_question("Please give a brief introduction"));
        assert!(is_intro_question("walk me through your background"));
        assert!(!is_intro_question("Tell me about your last project"));
    }

    #[test]
    fn similarity_scores() {
        assert!(similarity("what is the price", "What is the price?") > 0.99);
        assert!(similarity("what is the price", "tell me about security") < 0.2);
    }
}
