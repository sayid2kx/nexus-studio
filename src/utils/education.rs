//! Socratic education, interactive quiz generation, flashcards, and pedagogical tools.
//!
//! Provides structured models and parsers for quizzes, flashcards (Leitner system),
//! Feynman technique explanations, and Socratic evaluation rubrics.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuizQuestionType {
    MultipleChoice,
    TrueFalse,
    ShortAnswer,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizQuestion {
    pub id: String,
    pub question: String,
    pub question_type: QuizQuestionType,
    pub options: Vec<String>,
    pub correct_index: usize,
    pub explanation: String,
    pub distractor_rationales: Vec<String>,
    pub difficulty: String, // "Beginner", "Intermediate", "Advanced"
    pub topic: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizDeck {
    pub title: String,
    pub topic: String,
    pub questions: Vec<QuizQuestion>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Flashcard {
    pub id: String,
    pub front: String,
    pub back: String,
    pub hint: Option<String>,
    pub category: String,
    pub box_level: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlashcardDeck {
    pub title: String,
    pub topic: String,
    pub cards: Vec<Flashcard>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeynmanExplainer {
    pub concept: String,
    pub target_audience: String,
    pub simple_summary: String,
    pub real_world_analogy: String,
    pub core_principles: Vec<String>,
    pub common_pitfalls: Vec<String>,
    pub reflection_question: String,
}

/// Format a quiz deck into an interactive, readable Markdown document.
pub fn format_quiz_markdown(deck: &QuizDeck) -> String {
    let mut out = String::with_capacity(2048);
    out.push_str(&format!("### 🎓 Interactive Quiz: {}\n", deck.title));
    out.push_str(&format!("**Topic**: `{}` · **Questions**: {}\n\n", deck.topic, deck.questions.len()));

    for (i, q) in deck.questions.iter().enumerate() {
        out.push_str(&format!(
            "#### Question {} ({})\n**{}**\n\n",
            i + 1,
            q.difficulty,
            q.question
        ));

        for (opt_idx, opt) in q.options.iter().enumerate() {
            let label = match opt_idx {
                0 => "A",
                1 => "B",
                2 => "C",
                3 => "D",
                4 => "E",
                _ => "?",
            };
            out.push_str(&format!("- **[{label}]** {opt}\n"));
        }

        out.push_str("\n<details>\n<summary><b>💡 Click to Reveal Answer & Rationale</b></summary>\n\n");
        let correct_label = match q.correct_index {
            0 => "A",
            1 => "B",
            2 => "C",
            3 => "D",
            4 => "E",
            _ => "?",
        };
        out.push_str(&format!("**Correct Answer**: **[{correct_label}]** {}\n\n", q.options.get(q.correct_index).unwrap_or(&"".to_string())));
        out.push_str(&format!("**Explanation**: {}\n", q.explanation));

        if !q.distractor_rationales.is_empty() {
            out.push_str("\n*Why other options are incorrect:*\n");
            for rationale in &q.distractor_rationales {
                out.push_str(&format!("- {rationale}\n"));
            }
        }
        out.push_str("\n</details>\n\n---\n\n");
    }

    out
}

/// Format flashcards into a study sheet.
pub fn format_flashcards_markdown(deck: &FlashcardDeck) -> String {
    let mut out = String::with_capacity(2048);
    out.push_str(&format!("### 🗂️ Flashcard Deck: {}\n", deck.title));
    out.push_str(&format!("**Topic**: `{}` · **Total Cards**: {}\n\n", deck.topic, deck.cards.len()));

    out.push_str("| # | Front (Prompt / Question) | Back (Concept / Solution) | Hint |\n");
    out.push_str("|---|---|---|---|\n");

    for (i, card) in deck.cards.iter().enumerate() {
        out.push_str(&format!(
            "| {} | **{}** | {} | {} |\n",
            i + 1,
            card.front.replace('|', "\\|"),
            card.back.replace('|', "\\|"),
            card.hint.as_deref().unwrap_or("—").replace('|', "\\|")
        ));
    }

    out
}

/// Format a Feynman technique breakdown into structured Markdown.
pub fn format_feynman_markdown(feynman: &FeynmanExplainer) -> String {
    let mut out = String::with_capacity(1024);
    out.push_str(&format!("### 🧠 Feynman Concept Breakdown: {}\n", feynman.concept));
    out.push_str(&format!("**Target Audience**: *{}*\n\n", feynman.target_audience));

    out.push_str("#### 💡 Plain English Summary\n");
    out.push_str(&format!("{}\n\n", feynman.simple_summary));

    out.push_str("#### 🌐 Intuitive Real-World Analogy\n");
    out.push_str(&format!("{}\n\n", feynman.real_world_analogy));

    out.push_str("#### 🧩 Core Principles Demystified\n");
    for (i, p) in feynman.core_principles.iter().enumerate() {
        out.push_str(&format!("{}. {}\n", i + 1, p));
    }
    out.push('\n');

    if !feynman.common_pitfalls.is_empty() {
        out.push_str("#### ⚠️ Common Pitfalls & Misconceptions\n");
        for pitfall in &feynman.common_pitfalls {
            out.push_str(&format!("- {}\n", pitfall));
        }
        out.push('\n');
    }

    out.push_str("#### 🎯 Socratic Self-Check Question\n");
    out.push_str(&format!("> {}\n", feynman.reflection_question));

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_quiz_deck() {
        let deck = QuizDeck {
            title: "Rust Ownership & Lifetimes".to_string(),
            topic: "Rust".to_string(),
            questions: vec![QuizQuestion {
                id: "q1".to_string(),
                question: "What happens when a variable with Heap data goes out of scope?".to_string(),
                question_type: QuizQuestionType::MultipleChoice,
                options: vec![
                    "Garbage collector sweeps it".to_string(),
                    "drop() is called and memory is freed immediately".to_string(),
                    "It becomes a memory leak".to_string(),
                    "It is moved to thread-local storage".to_string(),
                ],
                correct_index: 1,
                explanation: "Rust uses RAII: Drop trait is invoked when the owning variable exits its scope.".to_string(),
                distractor_rationales: vec![
                    "A: Rust has no garbage collector runtime.".to_string(),
                    "C: Rust prevents standard heap leaks via deterministic dropping.".to_string(),
                ],
                difficulty: "Intermediate".to_string(),
                topic: "Rust Ownership".to_string(),
            }],
        };

        let md = format_quiz_markdown(&deck);
        assert!(md.contains("Interactive Quiz: Rust Ownership"));
        assert!(md.contains("drop() is called"));
        assert!(md.contains("Click to Reveal Answer"));
    }

    #[test]
    fn formats_flashcard_deck() {
        let deck = FlashcardDeck {
            title: "Cardiology Basics".to_string(),
            topic: "Medicine".to_string(),
            cards: vec![
                Flashcard {
                    id: "c1".to_string(),
                    front: "What is the primary pacemaker of the heart?".to_string(),
                    back: "Sinoatrial (SA) Node".to_string(),
                    hint: Some("Located in right atrium".to_string()),
                    category: "Electrophysiology".to_string(),
                    box_level: 1,
                },
            ],
        };

        let md = format_flashcards_markdown(&deck);
        assert!(md.contains("Flashcard Deck: Cardiology Basics"));
        assert!(md.contains("Sinoatrial (SA) Node"));
    }
}
