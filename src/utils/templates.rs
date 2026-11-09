//! Curated domain-expert prompt templates across Software Engineering, Content Creation, Clinical Medicine, and Education.
//!
//! Provides production-ready structured templates that can be browsed, searched,
//! and loaded directly into the chat composer.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptTemplate {
    pub id: String,
    pub title: String,
    pub category: String, // "coding", "content", "medical", "education"
    pub description: String,
    pub icon: String,
    pub template: String,
}

pub fn get_all_templates() -> Vec<PromptTemplate> {
    vec![
        // ─── SOFTWARE ENGINEERING ───────────────────────────────────────────
        PromptTemplate {
            id: "code-review".to_string(),
            title: "Rigorous Code Review".to_string(),
            category: "coding".to_string(),
            description: "Deep audit for architecture, edge cases, race conditions, memory safety, and performance.".to_string(),
            icon: "ShieldAlert".to_string(),
            template: "Please conduct a rigorous, production-grade code review of the following code:\n\n```\n<PASTE_CODE_OR_DIFF_HERE>\n```\n\nFocus on:\n1. Architecture & idiomatic patterns\n2. Concurrency, data races, and thread safety\n3. Edge cases and error propagation\n4. Memory allocations and time complexity\n5. Actionable refactoring recommendations with diffs.".to_string(),
        },
        PromptTemplate {
            id: "unit-tests".to_string(),
            title: "Comprehensive Unit Test Suite".to_string(),
            category: "coding".to_string(),
            description: "Generate thorough unit and property tests covering happy paths, boundary limits, and errors.".to_string(),
            icon: "CheckCircle2".to_string(),
            template: "Generate a comprehensive unit test suite for the following module:\n\n```\n<PASTE_CODE_HERE>\n```\n\nRequirements:\n- Happy-path functional verification\n- Edge and boundary conditions (empty inputs, overflow, off-by-one)\n- Error recovery and failure branches\n- Deterministic and fast execution.".to_string(),
        },
        PromptTemplate {
            id: "bug-rca".to_string(),
            title: "Root Cause Bug Analysis".to_string(),
            category: "coding".to_string(),
            description: "Systematic investigation of a bug, stack trace, and reproduction steps.".to_string(),
            icon: "Bug".to_string(),
            template: "Investigate and identify the root cause of this defect:\n\n**Observed Behavior / Error Log**:\n```\n<PASTE_ERROR_LOG_OR_BEHAVIOR>\n```\n\n**Expected Behavior**:\n<DESCRIBE_EXPECTED_BEHAVIOR>\n\nPlease provide:\n1. Root cause hypothesis with technical justification\n2. Minimal reproduction steps\n3. Drop-in code fix with explanation of why it prevents recurrence.".to_string(),
        },
        PromptTemplate {
            id: "api-spec".to_string(),
            title: "REST / GraphQL API Spec".to_string(),
            category: "coding".to_string(),
            description: "Design clean, idiomatic API schemas with status codes, validation, and error contracts.".to_string(),
            icon: "Terminal".to_string(),
            template: "Design an idiomatic RESTful API specification for:\n**Feature / Service**: <DESCRIBE_SERVICE>\n\nPlease outline:\n1. Resource URIs and HTTP methods\n2. Request headers and JSON payload schemas\n3. Response payloads with status codes (200, 201, 400, 404, 409, 500)\n4. Error envelope schema with machine-readable error codes\n5. Idempotency and rate-limiting considerations.".to_string(),
        },

        // ─── CONTENT CREATION ────────────────────────────────────────────────
        PromptTemplate {
            id: "yt-script".to_string(),
            title: "High-Retention Video Script".to_string(),
            category: "content".to_string(),
            description: "YouTube / video script structured with a 5-second hook, pacing, visuals, and CTA.".to_string(),
            icon: "Video".to_string(),
            template: "Write a high-retention video script on the topic: \"<TOPIC>\".\n\nStructure:\n- [0:00 - 0:15] Irresistible Hook (Curiosity gap or high-stakes problem)\n- [0:15 - 0:45] Context & Promise (Why viewer must watch to the end)\n- [Body] 3 to 4 distinct chapters with Visual / B-Roll cues\n- [Conclusion] Natural climax and frictionless Call-to-Action (CTA).".to_string(),
        },
        PromptTemplate {
            id: "tech-blog".to_string(),
            title: "Technical Deep-Dive Blog Post".to_string(),
            category: "content".to_string(),
            description: "Engaging technical article with code snippets, architecture breakdown, and key takeaways.".to_string(),
            icon: "FileText".to_string(),
            template: "Write an authoritative technical blog post explaining: \"<TOPIC>\".\n\nAudience: Senior Software Engineers & Tech Leads.\nFormat:\n- Catchy, SEO-optimized headline\n- TL;DR executive summary\n- Real-world motivation and production tradeoffs\n- Step-by-step technical implementation with clean code\n- Key benchmarks or architectural diagrams\n- Summary & discussion question.".to_string(),
        },
        PromptTemplate {
            id: "social-thread".to_string(),
            title: "Multi-Platform Social Thread".to_string(),
            category: "content".to_string(),
            description: "Convert an idea into an X/Twitter thread, LinkedIn post, and newsletter snippet.".to_string(),
            icon: "Share2".to_string(),
            template: "Repurpose the following core insight across platforms:\n\n\"<CORE_INSIGHT_OR_DISCOVERY>\"\n\nDeliver:\n1. **X / Twitter Thread**: 5-7 tweets, hook in tweet #1, tight line breaks, high-signal.\n2. **LinkedIn Post**: Professional storytelling format, 1,200 chars, whitespace readability.\n3. **Newsletter Intro**: 150-word provocative teaser.".to_string(),
        },

        // ─── CLINICAL MEDICINE ───────────────────────────────────────────────
        PromptTemplate {
            id: "soap-note".to_string(),
            title: "Clinical SOAP Documentation".to_string(),
            category: "medical".to_string(),
            description: "Standardized Subjective, Objective, Assessment, Plan documentation from patient notes.".to_string(),
            icon: "Stethoscope".to_string(),
            template: "Transform the following encounter notes into a standardized clinical SOAP note:\n\n<PASTE_CLINICAL_ENCOUNTER_NOTES>\n\nRequired Sections:\n- **Subjective**: Chief Complaint (CC), History of Present Illness (HPI with OPQRST), ROS\n- **Objective**: Vital signs, physical examination by organ systems, relevant labs\n- **Assessment**: Primary diagnosis with prioritized differential diagnoses (ranked)\n- **Plan**: Diagnostic workup, pharmacological therapies (dose/frequency), patient counseling, follow-up timeline.\n\n*Note: Educational and clinical decision support framework only.*".to_string(),
        },
        PromptTemplate {
            id: "pt-discharge".to_string(),
            title: "Patient Discharge Instructions".to_string(),
            category: "medical".to_string(),
            description: "Translate complex clinical plans into clear, compassionate instructions at a 6th-grade level.".to_string(),
            icon: "HeartPulse".to_string(),
            template: "Translate this clinical discharge summary into patient-friendly instructions written at a 6th-grade reading level:\n\n<PASTE_CLINICAL_SUMMARY>\n\nPlease include:\n1. What happened in simple words (your diagnosis)\n2. Medications to take (what they do, when to take them, what side effects to watch for)\n3. Activity and dietary guidelines\n4. Red-flag warning signs that require immediate emergency care (Call 911 / Go to ER)\n5. Scheduled follow-up appointments.".to_string(),
        },
        PromptTemplate {
            id: "diff-diag".to_string(),
            title: "Differential Diagnosis Matrix".to_string(),
            category: "medical".to_string(),
            description: "Systematic differential diagnosis matrix with probabilities, red flags, and discriminatory tests.".to_string(),
            icon: "Activity".to_string(),
            template: "Construct a comprehensive differential diagnosis matrix for a patient presenting with:\n**Chief Complaint & Presentation**: <PRESENTATION>\n\nFormat as a table with columns:\n| Diagnosis | Probability (High/Med/Low) | Supporting Evidence | Contradicting Evidence | Can't-Miss Red Flag | Decisive Diagnostic Test |".to_string(),
        },

        // ─── EDUCATION & TUTORING ────────────────────────────────────────────
        PromptTemplate {
            id: "socratic-tutor".to_string(),
            title: "Socratic Guided Discovery".to_string(),
            category: "education".to_string(),
            description: "Guide a student to master a complex concept through inquiry and targeted hints without spoiling the answer.".to_string(),
            icon: "GraduationCap".to_string(),
            template: "Act as an expert Socratic tutor in: \"<SUBJECT / TOPIC>\".\n\nPedagogical Rules:\n1. Never give the direct answer away immediately.\n2. Ask guiding, thought-provoking questions that lead me to deduce the underlying concept.\n3. If I answer correctly, validate my insight and ask a slightly harder extension question.\n4. If I stumble, break the problem into smaller, intuitive sub-questions.\n\nMy current understanding or problem is: <DESCRIBE_QUESTION>".to_string(),
        },
        PromptTemplate {
            id: "feynman-technique".to_string(),
            title: "Feynman Technique Breakdown".to_string(),
            category: "education".to_string(),
            description: "Deconstruct a difficult concept using simple analogies, first principles, and zero jargon.".to_string(),
            icon: "Sparkles".to_string(),
            template: "Explain the following complex concept using the Feynman Technique:\n\"<CONCEPT_NAME>\"\n\nPlease provide:\n1. Plain-English 2-sentence summary suitable for a 12-year-old\n2. Real-world physical or intuitive analogy\n3. Core mechanics step-by-step without using domain jargon\n4. Two common misconceptions and why they occur\n5. One active reflection question to test understanding.".to_string(),
        },
        PromptTemplate {
            id: "practice-quiz".to_string(),
            title: "Progressive Practice Quiz Set".to_string(),
            category: "education".to_string(),
            description: "Create a 5-question multiple choice quiz with progressive difficulty and detailed rationales.".to_string(),
            icon: "HelpCircle".to_string(),
            template: "Create a high-yield 5-question practice quiz on: \"<TOPIC>\".\n\nRequirements:\n- Q1 & Q2: Conceptual fundamentals (Beginner)\n- Q3 & Q4: Application and scenario problem (Intermediate)\n- Q5: Edge-case or synthesis problem (Advanced)\n\nFor every question:\n- 4 clear options (A, B, C, D)\n- Explicitly state the correct answer\n- Detailed rationale for why the correct answer is right and why each distractor is wrong.".to_string(),
        },

        // ─── BUSINESS & FINANCE ─────────────────────────────────────────────
        PromptTemplate {
            id: "financial-dcf".to_string(),
            title: "5-Year DCF & Valuation Model".to_string(),
            category: "finance".to_string(),
            description: "Dynamic discounted cash flow model with sensitivity sliders, cash flow projections, and valuation.".to_string(),
            icon: "TrendingUp".to_string(),
            template: "Build a comprehensive 5-year financial model and Discounted Cash Flow (DCF) valuation for:\n**Company / Business Idea**: <DESCRIBE_BUSINESS>\n\nPlease provide:\n1. Executive Summary & Unit Economics (CAC, LTV, Gross Margin)\n2. Interactive Financial Scenario Simulator using ```finance\n{\"revenue\": 10, \"growth\": 25, \"margin\": 20, \"discount\": 10, \"terminal\": 3}\n```\n3. Structured 5-year Revenue & Free Cash Flow Table\n4. Key valuation sensitivity factors and investment risks.".to_string(),
        },
        PromptTemplate {
            id: "saas-metrics".to_string(),
            title: "SaaS KPI Dashboard & Rule of 40".to_string(),
            category: "finance".to_string(),
            description: "Interactive KPI metric cards for ARR, NRR, CAC payback, Churn, and Magic Number.".to_string(),
            icon: "BarChart3".to_string(),
            template: "Perform a SaaS metric health check and unit economics analysis for:\n**Company / Metrics**: <PASTE_METRICS_OR_STAGE>\n\nPlease provide:\n1. Executive Health Scorecard with KPI cards using ```kpi\n[\n  {\"label\": \"ARR\", \"value\": \"$12.5M\", \"change\": \"+42% YoY\", \"positive\": true},\n  {\"label\": \"Net Revenue Retention\", \"value\": \"118%\", \"change\": \"+3% YoY\", \"positive\": true},\n  {\"label\": \"CAC Payback Period\", \"value\": \"9.2 mos\", \"change\": \"-1.5 mos\", \"positive\": true},\n  {\"label\": \"Rule of 40 Score\", \"value\": \"48%\", \"change\": \"Top Quartile\", \"positive\": true}\n]\n```\n2. Interactive Quarterly Growth Chart using ```chart\n3. Strategic recommendations to accelerate net expansion and lower payback.".to_string(),
        },
        PromptTemplate {
            id: "mermaid-architecture".to_string(),
            title: "System Architecture Flow (Mermaid)".to_string(),
            category: "coding".to_string(),
            description: "Generate a production-grade interactive Mermaid architecture, sequence, or state diagram.".to_string(),
            icon: "Layers".to_string(),
            template: "Design an interactive system architecture diagram for:\n**System / Workflow**: <DESCRIBE_SYSTEM_OR_FLOW>\n\nPlease provide:\n1. Architecture Overview (core services, databases, protocols)\n2. Interactive Mermaid Diagram in ```mermaid (e.g. flowchart TD or sequenceDiagram) with clear node IDs, labels, and subgraphs\n3. Failure modes, resiliency measures, and boundary security.".to_string(),
        },
    ]
}

/// Search templates by keyword or category filter.
pub fn search_templates(category: Option<&str>, query: Option<&str>) -> Vec<PromptTemplate> {
    let all = get_all_templates();
    all.into_iter()
        .filter(|t| {
            if let Some(cat) = category {
                if !cat.is_empty() && cat != "all" && !t.category.eq_ignore_ascii_case(cat) {
                    return false;
                }
            }
            if let Some(q) = query {
                let q_lower = q.trim().to_lowercase();
                if !q_lower.is_empty() {
                    return t.title.to_lowercase().contains(&q_lower)
                        || t.description.to_lowercase().contains(&q_lower)
                        || t.template.to_lowercase().contains(&q_lower);
                }
            }
            true
        })
        .collect()
}

/// Load custom workspace prompt templates from `.nexus/prompts/*.md`, `.nexus/skills/*.md`, or `.codex/prompts/*.md`.
pub fn load_workspace_templates(cwd: &std::path::Path) -> Vec<PromptTemplate> {
    let mut templates = Vec::new();
    let prompt_dirs = [
        cwd.join(".nexus").join("prompts"),
        cwd.join(".nexus").join("skills"),
        cwd.join(".codex").join("prompts"),
    ];

    for dir in &prompt_dirs {
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            if content.trim().is_empty() {
                continue;
            }

            // Extract title and description from markdown if available
            let mut title = stem.replace(['-', '_'], " ");
            let mut description = format!("Workspace custom prompt ({stem})");
            for line in content.lines() {
                let trimmed = line.trim();
                if let Some(h) = trimmed.strip_prefix("# ") {
                    title = h.trim().to_string();
                } else if !trimmed.is_empty() && !trimmed.starts_with('#') && description.starts_with("Workspace custom") {
                    description = trimmed.chars().take(80).collect();
                    break;
                }
            }

            templates.push(PromptTemplate {
                id: stem.to_string(),
                title,
                category: "workspace".to_string(),
                description,
                icon: "Sparkles".to_string(),
                template: content,
            });
        }
    }
    templates
}

/// Combine built-in curated templates with any workspace custom templates.
pub fn get_all_templates_with_workspace(cwd: Option<&std::path::Path>) -> Vec<PromptTemplate> {
    let mut all = get_all_templates();
    if let Some(dir) = cwd {
        all.extend(load_workspace_templates(dir));
    }
    all
}

/// Find a specific template by id or title (checking built-in + workspace).
pub fn find_template(cwd: Option<&std::path::Path>, id_or_query: &str) -> Option<PromptTemplate> {
    let q = id_or_query.trim().to_lowercase();
    let all = get_all_templates_with_workspace(cwd);
    all.into_iter().find(|t| {
        t.id.eq_ignore_ascii_case(&q)
            || t.title.eq_ignore_ascii_case(&q)
            || t.id.replace(['-', '_'], " ").eq_ignore_ascii_case(&q)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_curated_templates() {
        let templates = get_all_templates();
        assert!(templates.len() >= 12);
        assert!(templates.iter().any(|t| t.category == "coding"));
        assert!(templates.iter().any(|t| t.category == "content"));
        assert!(templates.iter().any(|t| t.category == "medical"));
        assert!(templates.iter().any(|t| t.category == "education"));
    }

    #[test]
    fn filters_templates() {
        let coding = search_templates(Some("coding"), None);
        assert!(!coding.is_empty());
        assert!(coding.iter().all(|t| t.category == "coding"));

        let search = search_templates(None, Some("feynman"));
        assert_eq!(search.len(), 1);
        assert_eq!(search[0].id, "feynman-technique");
    }

    #[test]
    fn loads_workspace_templates_from_disk() {
        let tmp = std::env::temp_dir().join(format!("nexus_test_tmpl_{}", uuid::Uuid::new_v4().simple()));
        let prompts_dir = tmp.join(".nexus").join("prompts");
        std::fs::create_dir_all(&prompts_dir).unwrap();
        std::fs::write(
            prompts_dir.join("deploy-staging.md"),
            "# Deploy to Staging\nRun staging deployment script with checks.\n\nExecute ./scripts/deploy.sh\n",
        )
        .unwrap();

        let ws = load_workspace_templates(&tmp);
        assert_eq!(ws.len(), 1);
        assert_eq!(ws[0].id, "deploy-staging");
        assert_eq!(ws[0].title, "Deploy to Staging");
        assert_eq!(ws[0].category, "workspace");

        let found = find_template(Some(&tmp), "deploy-staging");
        assert!(found.is_some());
        assert_eq!(found.unwrap().id, "deploy-staging");

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
