//! Content metrics, readability scoring, and editorial analysis for creators and writers.
//!
//! Provides text statistics, readability indices (Flesch-Kincaid, Flesch Reading Ease, Gunning Fog),
//! reading/speaking time calculations, social platform limit validation, and tone estimation.

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentMetrics {
    pub character_count: usize,
    pub character_count_no_spaces: usize,
    pub word_count: usize,
    pub sentence_count: usize,
    pub paragraph_count: usize,
    pub syllable_count: usize,
    pub complex_word_count: usize,

    // Time estimates
    pub reading_time_seconds: usize,
    pub reading_time_formatted: String,
    pub speaking_time_seconds: usize,
    pub speaking_time_formatted: String,

    // Readability indices
    pub flesch_reading_ease: f64,
    pub flesch_ease_label: String,
    pub flesch_kincaid_grade: f64,
    pub gunning_fog_index: f64,

    // Tone & style
    pub tone_label: String,
    pub vocabulary_richness: f64, // Type-token ratio

    // Social platform fits
    pub social_limits: SocialPlatformLimits,

    // Extracted metadata
    pub hashtags: Vec<String>,
    pub top_keywords: Vec<KeywordFrequency>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SocialPlatformLimits {
    pub x_twitter_fit: bool,
    pub x_twitter_chars_remaining: i64,
    pub linkedin_fit: bool,
    pub linkedin_chars_remaining: i64,
    pub instagram_caption_fit: bool,
    pub instagram_chars_remaining: i64,
    pub meta_description_fit: bool,
    pub meta_description_chars_remaining: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeywordFrequency {
    pub word: String,
    pub count: usize,
}

/// Analyze text and generate comprehensive content metrics.
pub fn analyze_content(text: &str) -> ContentMetrics {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return empty_metrics();
    }

    let character_count = text.chars().count();
    let character_count_no_spaces = text.chars().filter(|c| !c.is_whitespace()).count();

    let paragraphs: Vec<&str> = text
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let paragraph_count = paragraphs.len().max(1);

    // Words extraction
    let raw_words: Vec<String> = text
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric() && c != '#')
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect();

    let word_count = raw_words.len();
    if word_count == 0 {
        return empty_metrics();
    }

    // Sentences count (split on . ! ?)
    let sentence_count = count_sentences(text).max(1);

    // Syllables and complex words
    let mut total_syllables = 0;
    let mut complex_words = 0;
    let mut unique_words = HashSet::new();
    let mut word_counts: HashMap<String, usize> = HashMap::new();
    let mut hashtags = Vec::new();

    for w in &raw_words {
        if w.starts_with('#') && w.len() > 1 {
            let tag = w.trim_start_matches('#');
            if !tag.is_empty() && !hashtags.contains(&tag.to_string()) {
                hashtags.push(tag.to_string());
            }
        }

        let clean_word = w.trim_matches(|c: char| !c.is_alphabetic());
        if !clean_word.is_empty() {
            unique_words.insert(clean_word.to_string());
            *word_counts.entry(clean_word.to_string()).or_insert(0) += 1;

            let syllables = count_syllables(clean_word);
            total_syllables += syllables;
            if syllables >= 3 {
                complex_words += 1;
            }
        }
    }

    let syllable_count = total_syllables.max(1);

    // Readability calculations
    let words_per_sentence = word_count as f64 / sentence_count as f64;
    let syllables_per_word = syllable_count as f64 / word_count as f64;

    // Flesch Reading Ease: 206.835 - 1.015 * (words/sentences) - 84.6 * (syllables/words)
    let flesch_reading_ease = (206.835 - (1.015 * words_per_sentence) - (84.6 * syllables_per_word))
        .clamp(0.0, 100.0);

    let flesch_ease_label = if flesch_reading_ease >= 90.0 {
        "Very Easy (5th grade)".to_string()
    } else if flesch_reading_ease >= 80.0 {
        "Easy (6th grade)".to_string()
    } else if flesch_reading_ease >= 70.0 {
        "Fairly Easy (7th grade)".to_string()
    } else if flesch_reading_ease >= 60.0 {
        "Standard (8th-9th grade)".to_string()
    } else if flesch_reading_ease >= 50.0 {
        "Fairly Difficult (10th-12th grade)".to_string()
    } else if flesch_reading_ease >= 30.0 {
        "Difficult (College)".to_string()
    } else {
        "Very Difficult (Academic/Professional)".to_string()
    };

    // Flesch-Kincaid Grade Level: 0.39 * (words/sentences) + 11.8 * (syllables/words) - 15.59
    let flesch_kincaid_grade = ((0.39 * words_per_sentence) + (11.8 * syllables_per_word) - 15.59)
        .max(0.0);

    // Gunning Fog Index: 0.4 * ((words/sentences) + 100 * (complex_words/words))
    let complex_ratio = complex_words as f64 / word_count as f64;
    let gunning_fog_index = (0.4 * (words_per_sentence + (100.0 * complex_ratio))).max(0.0);

    // Reading & Speaking times
    // 225 words per minute average silent reading speed
    let reading_time_seconds = ((word_count as f64 / 225.0) * 60.0).ceil() as usize;
    let reading_time_formatted = format_duration_seconds(reading_time_seconds);

    // 130 words per minute average speaking rate
    let speaking_time_seconds = ((word_count as f64 / 130.0) * 60.0).ceil() as usize;
    let speaking_time_formatted = format_duration_seconds(speaking_time_seconds);

    // Vocabulary richness (Type-Token Ratio)
    let vocabulary_richness = if word_count > 0 {
        (unique_words.len() as f64 / word_count as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };

    // Tone classification
    let tone_label = estimate_tone(text, flesch_kincaid_grade, vocabulary_richness);

    // Social limits
    let social_limits = SocialPlatformLimits {
        x_twitter_fit: character_count <= 280,
        x_twitter_chars_remaining: 280 - (character_count as i64),
        linkedin_fit: character_count <= 3000,
        linkedin_chars_remaining: 3000 - (character_count as i64),
        instagram_caption_fit: character_count <= 2200,
        instagram_chars_remaining: 2200 - (character_count as i64),
        meta_description_fit: character_count <= 160,
        meta_description_chars_remaining: 160 - (character_count as i64),
    };

    // Top keywords (excluding common stop words)
    let stop_words = &*STOP_WORDS;
    let mut keyword_vec: Vec<KeywordFrequency> = word_counts
        .into_iter()
        .filter(|(word, _)| word.len() > 3 && !stop_words.contains(word.as_str()))
        .map(|(word, count)| KeywordFrequency { word, count })
        .collect();

    keyword_vec.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.word.cmp(&b.word)));
    keyword_vec.truncate(8);

    ContentMetrics {
        character_count,
        character_count_no_spaces,
        word_count,
        sentence_count,
        paragraph_count,
        syllable_count,
        complex_word_count: complex_words,
        reading_time_seconds,
        reading_time_formatted,
        speaking_time_seconds,
        speaking_time_formatted,
        flesch_reading_ease: (flesch_reading_ease * 10.0).round() / 10.0,
        flesch_ease_label,
        flesch_kincaid_grade: (flesch_kincaid_grade * 10.0).round() / 10.0,
        gunning_fog_index: (gunning_fog_index * 10.0).round() / 10.0,
        tone_label,
        vocabulary_richness: (vocabulary_richness * 100.0).round() / 100.0,
        social_limits,
        hashtags,
        top_keywords: keyword_vec,
    }
}

/// Format the content metrics into a clean markdown report.
pub fn format_content_report(metrics: &ContentMetrics) -> String {
    let mut out = String::with_capacity(1024);
    out.push_str("### ✍️ Content Analysis Report\n\n");

    out.push_str("| Metric | Value | Reference / Notes |\n");
    out.push_str("|---|---|---|\n");
    let _ = writeln!(
        out,
        "| **Word Count** | {} words | {} characters ({} without spaces) |",
        metrics.word_count, metrics.character_count, metrics.character_count_no_spaces
    );
    let avg_sentence = if metrics.sentence_count > 0 {
        metrics.word_count as f64 / metrics.sentence_count as f64
    } else {
        0.0
    };
    let _ = writeln!(
        out,
        "| **Structure** | {} sentences, {} paragraphs | {:.1} words/sentence avg |",
        metrics.sentence_count,
        metrics.paragraph_count,
        avg_sentence
    );
    let _ = writeln!(
        out,
        "| **Reading Time** | {} | Silent reading (~225 wpm) |",
        metrics.reading_time_formatted
    );
    let _ = writeln!(
        out,
        "| **Speaking Time** | {} | Voiceover / Podcast (~130 wpm) |",
        metrics.speaking_time_formatted
    );
    let _ = writeln!(
        out,
        "| **Reading Ease** | {:.1} / 100 | **{}** |",
        metrics.flesch_reading_ease, metrics.flesch_ease_label
    );
    let _ = writeln!(
        out,
        "| **Grade Level** | Grade {:.1} | Flesch-Kincaid (Gunning Fog: {:.1}) |",
        metrics.flesch_kincaid_grade, metrics.gunning_fog_index
    );
    let _ = writeln!(
        out,
        "| **Tone & Style** | **{}** | Vocab diversity: {:.0}% unique |",
        metrics.tone_label,
        metrics.vocabulary_richness * 100.0
    );

    out.push_str("\n#### 📱 Social Media Compatibility\n");
    let _ = writeln!(
        out,
        "- **X / Twitter**: {} ({} chars remaining)",
        if metrics.social_limits.x_twitter_fit { "✅ Fits" } else { "❌ Exceeds 280 chars" },
        metrics.social_limits.x_twitter_chars_remaining
    );
    let _ = writeln!(
        out,
        "- **LinkedIn**: {} ({} chars remaining of 3,000)",
        if metrics.social_limits.linkedin_fit { "✅ Fits" } else { "❌ Exceeds" },
        metrics.social_limits.linkedin_chars_remaining
    );
    let _ = writeln!(
        out,
        "- **Meta Description**: {} ({} chars remaining of 160)",
        if metrics.social_limits.meta_description_fit { "✅ Fits" } else { "❌ Exceeds" },
        metrics.social_limits.meta_description_chars_remaining
    );

    if !metrics.top_keywords.is_empty() {
        out.push_str("\n#### 🔑 Top Keywords\n");
        let kw_list: Vec<String> = metrics
            .top_keywords
            .iter()
            .map(|k| format!("`{}` ({})", k.word, k.count))
            .collect();
        out.push_str(&kw_list.join(" · "));
        out.push('\n');
    }

    if !metrics.hashtags.is_empty() {
        out.push_str("\n#### 🏷️ Detected Hashtags\n");
        let tags: Vec<String> = metrics.hashtags.iter().map(|h| format!("#{h}")).collect();
        out.push_str(&tags.join(" "));
        out.push('\n');
    }

    out
}

fn count_sentences(text: &str) -> usize {
    let mut count = 0;
    let bytes = text.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'.' || b == b'!' || b == b'?' {
            // Check if not an ellipsis or abbreviation like e.g. or numbers
            if i + 1 < bytes.len() {
                let next = bytes[i + 1];
                if next == b'.' || next.is_ascii_digit() {
                    continue;
                }
            }
            count += 1;
        }
    }
    count.max(1)
}

fn count_syllables(word: &str) -> usize {
    if word.len() <= 3 {
        return 1;
    }

    let mut syllables = 0;
    let mut prev_is_vowel = false;

    for b in word.bytes() {
        let is_vowel = matches!(
            b,
            b'a' | b'e' | b'i' | b'o' | b'u' | b'y' | b'A' | b'E' | b'I' | b'O' | b'U' | b'Y'
        );
        if is_vowel && !prev_is_vowel {
            syllables += 1;
        }
        prev_is_vowel = is_vowel;
    }

    // Adjust for trailing 'e' (silent 'e')
    let bytes = word.as_bytes();
    let len = bytes.len();
    if len > 0 && (bytes[len - 1] == b'e' || bytes[len - 1] == b'E') {
        let ends_with_le = len >= 2 && (bytes[len - 2] == b'l' || bytes[len - 2] == b'L');
        if !ends_with_le && syllables > 1 {
            syllables -= 1;
        }
    }

    syllables.max(1)
}

fn format_duration_seconds(sec: usize) -> String {
    if sec < 60 {
        format!("{sec} sec")
    } else {
        let mins = sec / 60;
        let rem_sec = sec % 60;
        if rem_sec > 0 {
            format!("{mins} min {rem_sec}s")
        } else {
            format!("{mins} min")
        }
    }
}

fn estimate_tone(text: &str, grade_level: f64, vocab_richness: f64) -> String {
    let lower = text.to_lowercase();
    let exclamation_count = text.chars().filter(|&c| c == '!').count();
    let question_count = text.chars().filter(|&c| c == '?').count();

    if grade_level >= 13.0 || lower.contains("methodology") || lower.contains("furthermore") {
        "Academic & Rigorous".to_string()
    } else if exclamation_count > 3 || lower.contains("awesome") || lower.contains("excited") {
        "Enthusiastic & High-Energy".to_string()
    } else if question_count >= 3 {
        "Inquisitive & Socratic".to_string()
    } else if grade_level <= 7.0 && vocab_richness < 0.5 {
        "Casual & Conversational".to_string()
    } else if lower.contains("specifically") || lower.contains("consequently") || lower.contains("therefore") {
        "Professional & Authoritative".to_string()
    } else {
        "Clear & Balanced".to_string()
    }
}

fn empty_metrics() -> ContentMetrics {
    ContentMetrics {
        character_count: 0,
        character_count_no_spaces: 0,
        word_count: 0,
        sentence_count: 0,
        paragraph_count: 0,
        syllable_count: 0,
        complex_word_count: 0,
        reading_time_seconds: 0,
        reading_time_formatted: "0 sec".to_string(),
        speaking_time_seconds: 0,
        speaking_time_formatted: "0 sec".to_string(),
        flesch_reading_ease: 100.0,
        flesch_ease_label: "Empty".to_string(),
        flesch_kincaid_grade: 0.0,
        gunning_fog_index: 0.0,
        tone_label: "Neutral".to_string(),
        vocabulary_richness: 0.0,
        social_limits: SocialPlatformLimits {
            x_twitter_fit: true,
            x_twitter_chars_remaining: 280,
            linkedin_fit: true,
            linkedin_chars_remaining: 3000,
            instagram_caption_fit: true,
            instagram_chars_remaining: 2200,
            meta_description_fit: true,
            meta_description_chars_remaining: 160,
        },
        hashtags: Vec::new(),
        top_keywords: Vec::new(),
    }
}

static STOP_WORDS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "the", "be", "to", "of", "and", "a", "in", "that", "have", "i", "it", "for", "not",
        "on", "with", "he", "as", "you", "do", "at", "this", "but", "his", "by", "from",
        "they", "we", "say", "her", "she", "or", "an", "will", "my", "one", "all", "would",
        "there", "their", "what", "so", "up", "out", "if", "about", "who", "get", "which",
        "go", "me", "when", "make", "can", "like", "time", "no", "just", "him", "know", "take",
        "people", "into", "year", "your", "good", "some", "could", "them", "see", "other",
        "than", "then", "now", "look", "only", "come", "its", "over", "think", "also",
    ]
    .into_iter()
    .collect()
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyzes_simple_content() {
        let sample = "Nexus is a state of the art workspace for developers, creators, and professionals. #coding #nexus";
        let metrics = analyze_content(sample);
        assert!(metrics.word_count >= 13);
        assert!(metrics.reading_time_seconds >= 1);
        assert!(metrics.social_limits.x_twitter_fit);
        assert_eq!(metrics.hashtags.len(), 2);
        assert!(metrics.hashtags.contains(&"coding".to_string()));
        assert!(metrics.hashtags.contains(&"nexus".to_string()));
    }

    #[test]
    fn calculates_readability_metrics() {
        let complex = "The epidemiological manifestations of severe respiratory syndromes necessitate multidisciplinary pharmacological interventions.";
        let metrics = analyze_content(complex);
        assert!(metrics.complex_word_count >= 3);
        assert!(metrics.flesch_reading_ease < 50.0);
        assert!(metrics.flesch_kincaid_grade > 10.0);
    }

    #[test]
    fn formats_markdown_report() {
        let text = "Short clear sentence. Another quick sentence.";
        let metrics = analyze_content(text);
        let report = format_content_report(&metrics);
        assert!(report.contains("Content Analysis Report"));
        assert!(report.contains("Word Count"));
        assert!(report.contains("Reading Ease"));
    }
}
