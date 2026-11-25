//! Render registry — single source of truth for visual fence languages,
//! progressive prompt snippets, slash command metadata, and structural checks.

use crate::types::TaskMode;

#[derive(Debug, Clone, Copy)]
pub struct CdnLibraryDef {
    pub name: &'static str,
    pub category: &'static str,
    pub host: &'static str,
    pub tag: &'static str,
    pub description: &'static str,
}

/// Single source of truth for pinned CDN libraries allowed inside the Codex Canvas CSP.
pub static LIBRARIES: &[CdnLibraryDef] = &[
    CdnLibraryDef {
        name: "Tailwind CSS",
        category: "CSS",
        host: "https://cdn.tailwindcss.com",
        tag: r#"<script src="https://cdn.tailwindcss.com/3.4.17" crossorigin="anonymous"></script>"#,
        description: "Utility-first CSS framework (v3.4.17)",
    },
    CdnLibraryDef {
        name: "Font Awesome 6",
        category: "Icons",
        host: "https://cdnjs.cloudflare.com",
        tag: r#"<link rel="stylesheet" href="https://cdnjs.cloudflare.com/ajax/libs/font-awesome/6.7.2/css/all.min.css" crossorigin="anonymous" referrerpolicy="no-referrer">"#,
        description: "Vector icons and social logos (v6.7.2)",
    },
    CdnLibraryDef {
        name: "Chart.js",
        category: "Charts",
        host: "https://cdn.jsdelivr.net",
        tag: r#"<script src="https://cdn.jsdelivr.net/npm/chart.js@4.4.9/dist/chart.umd.min.js" crossorigin="anonymous"></script>"#,
        description: "Responsive HTML5 charts (v4.4.9)",
    },
    CdnLibraryDef {
        name: "D3.js",
        category: "Data Viz",
        host: "https://cdn.jsdelivr.net",
        tag: r#"<script src="https://cdn.jsdelivr.net/npm/d3@7.9.0/dist/d3.min.js" crossorigin="anonymous"></script>"#,
        description: "Data-driven document visualizer (v7.9.0)",
    },
    CdnLibraryDef {
        name: "Canvas Confetti",
        category: "Effects",
        host: "https://cdn.jsdelivr.net",
        tag: r#"<script src="https://cdn.jsdelivr.net/npm/canvas-confetti@1.9.3/dist/confetti.browser.min.js" crossorigin="anonymous"></script>"#,
        description: "Celebration confetti animation (v1.9.3)",
    },
    CdnLibraryDef {
        name: "Lucide Icons",
        category: "Icons",
        host: "https://unpkg.com",
        tag: r#"<script src="https://unpkg.com/lucide@0.475.0/dist/umd/lucide.min.js" crossorigin="anonymous"></script>"#,
        description: "Clean open-source icon set (v0.475.0)",
    },
];

#[derive(Debug, Clone, Copy)]
pub struct RenderSlashDef {
    pub id: &'static str,
    pub name: &'static str,
    pub syntax: &'static str,
    pub icon: &'static str,
    pub description: &'static str,
    pub detailed_help: Option<&'static str>,
    pub aliases: &'static [&'static str],
}

#[derive(Debug, Clone, Copy)]
pub struct RenderKind {
    pub id: &'static str,
    /// Accepted fenced code block language tags / aliases (lowercase).
    pub fences: &'static [&'static str],
    /// Whether the frontend holds back an unclosed fence while streaming.
    pub hold_during_stream: bool,
    /// Task modes that include this renderable in their system prompt index.
    pub modes: &'static [TaskMode],
    /// Optional slash command exposed in the catalog & palette.
    pub slash: Option<RenderSlashDef>,
    /// Case-insensitive keywords in a user prompt that load `prompt_full` on demand.
    pub intent_keywords: &'static [&'static str],
    /// Compact 1-line index entry included in the system prompt (~20–40 tokens).
    pub prompt_short: &'static str,
    /// Full schema/contract appended per-turn only when triggered.
    pub prompt_full: &'static str,
    /// Structural validator returning a short machine error code (never message text).
    pub validate: fn(&str) -> Result<(), &'static str>,
}

const ALL_MODES: &[TaskMode] = &TaskMode::ALL;
const ANALYTICAL_MODES: &[TaskMode] = &[
    TaskMode::Code,
    TaskMode::Architect,
    TaskMode::General,
    TaskMode::Tutor,
];

pub static REGISTRY: &[RenderKind] = &[
    RenderKind {
        id: "chart",
        fences: &[
            "chart",
            "chart:bar",
            "chart:line",
            "chart:area",
            "chart:pie",
            "chart:donut",
            "dataviz",
        ],
        hold_during_stream: true,
        modes: ALL_MODES,
        slash: Some(RenderSlashDef {
            id: "/chart",
            name: "/chart",
            syntax: "/chart <topic or data>",
            icon: "📊",
            description: "Generate interactive visual chart (Bar, Line, Area, Donut, KPI, or Financial)",
            detailed_help: Some("/chart <topic, data or business query> (alias /visualize, /viz)"),
            aliases: &["/visualize", "/viz"],
        }),
        intent_keywords: &[
            "chart",
            "plot",
            "bar graph",
            "line graph",
            "area graph",
            "donut chart",
            "pie chart",
            "visualize",
            "benchmark",
        ],
        prompt_short: "`chart` / `chart:bar|line|area|donut` JSON (`{type,title,labels,series}`) for benchmarks & comparisons.",
        prompt_full: r#"### Interactive Chart Contract (`chart`)
- Emit a ```chart (or `chart:bar`, `chart:line`, `chart:area`, `chart:donut`) fenced block containing valid JSON (`version: 1`).
- Canonical shape: `{"version":1,"type":"bar","title":"...","subtitle":"...","xAxis":"...","yAxis":"...","labels":["A","B"],"series":[{"name":"S1","values":[10,20]}]}` (or `"data":[{"label":"A","S1":10}]`).
- Keep `series[i].values.length == labels.length`, numeric values only, <= 500 points per series.
- Never emit `donut`/`pie` when values are negative or multiple series exist.
- Follow with a concise takeaway and a GFM data table so users can toggle Table/Chart views."#,
        validate: super::schema::validate_chart,
    },
    RenderKind {
        id: "mermaid",
        fences: &["mermaid"],
        hold_during_stream: true,
        modes: ALL_MODES,
        slash: Some(RenderSlashDef {
            id: "/diagram",
            name: "/diagram",
            syntax: "/diagram <architecture or flow>",
            icon: "📐",
            description: "Generate interactive Mermaid flowchart, sequence, or architecture diagram",
            detailed_help: Some("/diagram <architecture, system flow, or process> (alias /mermaid, /flowchart)"),
            aliases: &["/mermaid", "/flowchart"],
        }),
        intent_keywords: &[
            "mermaid",
            "diagram",
            "flowchart",
            "sequence diagram",
            "class diagram",
            "state diagram",
            "er diagram",
            "architecture flow",
        ],
        prompt_short: "`mermaid` DSL (`flowchart TD`, `sequenceDiagram`, `classDiagram`, `stateDiagram-v2`) for diagrams.",
        prompt_full: r#"### Mermaid Diagram Contract (`mermaid`)
- Emit a ```mermaid fenced block starting with a valid Mermaid header (`flowchart TD`, `sequenceDiagram`, `classDiagram`, `stateDiagram-v2`, `erDiagram`, `gitGraph`, `mindmap`, or `timeline`).
- Quote node labels containing parentheses, brackets, or punctuation: `id["Label (Detail)"]`.
- Keep syntax clean and self-contained; follow with a brief component/flow summary."#,
        validate: validate_mermaid_basic,
    },
    RenderKind {
        id: "kpi",
        fences: &["kpi", "metric", "metrics"],
        hold_during_stream: true,
        modes: ALL_MODES,
        slash: None,
        intent_keywords: &["kpi", "scorecard", "sparkline", "key metrics"],
        prompt_short: "`kpi` JSON array (`[{label,value,change,sparkline}]`) for executive metric cards.",
        prompt_full: r#"### KPI Metric Cards Contract (`kpi`)
- Emit a ```kpi fenced block containing a JSON array (or `{"metrics":[...]}`): `[{"label":"Uptime","value":"99.95%","change":"+0.2%","positive":true,"subtitle":"30d SLA","sparkline":[99.6,99.8,99.95]}]`.
- Keep `sparkline` as a numeric array with >= 2 points when included."#,
        validate: super::schema::validate_kpi,
    },
    RenderKind {
        id: "finance",
        fences: &["finance", "financial", "dcf", "scenario", "calculator"],
        hold_during_stream: true,
        modes: ANALYTICAL_MODES,
        slash: None,
        intent_keywords: &[
            "dcf",
            "discounted cash flow",
            "financial model",
            "valuation model",
            "wacc",
            "sensitivity",
        ],
        prompt_short: "`finance` / `dcf` JSON (`{revenue,growth,margin,discount,terminal}`) for 5-year DCF sliders.",
        prompt_full: r#"### Financial DCF Simulator Contract (`finance` / `dcf`)
- Emit a ```finance fenced block containing valid JSON with numeric parameters: `{"revenue":10,"growth":25,"margin":20,"discount":10,"terminal":3}` (`revenue` in $M, rates in %, keep `discount > terminal + 1`).
- Note that outputs are illustrative scenario projections, not financial advice."#,
        validate: super::schema::validate_finance,
    },
    RenderKind {
        id: "codex",
        fences: &["html", "htm", "canvas", "codex"],
        hold_during_stream: false,
        modes: ALL_MODES,
        slash: None,
        intent_keywords: &[
            "<!doctype",
            "html page",
            "build a website",
            "interactive dashboard",
            "make a canvas",
            "web app",
        ],
        prompt_short: "`html` (`<!DOCTYPE html>…</html>`) for complete interactive web apps in Codex Canvas.",
        prompt_full: r#"### Codex Canvas HTML Contract (`html`)
- Write HTML, CSS, and JavaScript ALL within the SAME single ```html code block (`<!DOCTYPE html>` … `</html>`).
- Default offline (zero external CSS/JS dependencies: vanilla HTML5/CSS3/JS, inline SVG, or HTML5 Canvas). If the user explicitly asks for Chart.js or D3, use the pinned CDN URLs provided by Codex Canvas.
- Visual-first styling: dark slate default (`#0b0f19` bg, `#1e293b` cards, `#334155` borders, CSS-var light mode), system sans stack, responsive CSS Grid/Flex, KPI cards, search/filter controls, tabs, comparison cards, steppers, and quizzes.
- Emit 100% complete, runnable code with every tag closed—never truncate with `// ...` or `TODO` stubs."#,
        validate: validate_codex_basic,
    },
    RenderKind {
        id: "math",
        fences: &["math", "latex", "tex", "katex"],
        hold_during_stream: true,
        modes: ALL_MODES,
        slash: None,
        intent_keywords: &[],
        prompt_short: "`math` / `latex` fences or `$…$` / `$$…$$` (escape `\\$`) for KaTeX formulas.",
        prompt_full: r#"### Math / KaTeX Contract (`math`)
- Use `$...$` for inline math, `$$...$$` for display equations, or a ```math / ```latex fence for copyable formula blocks."#,
        validate: validate_non_empty,
    },
];

pub fn find_kind(id: &str) -> Option<&'static RenderKind> {
    let target = id.trim().to_ascii_lowercase();
    REGISTRY.iter().find(|k| k.id == target)
}

pub fn find_by_fence(lang: &str) -> Option<&'static RenderKind> {
    let target = lang.trim().to_ascii_lowercase();
    REGISTRY.iter().find(|k| k.fences.contains(&target.as_str()))
}

pub fn visual_holdback_fences() -> Vec<&'static str> {
    REGISTRY
        .iter()
        .filter(|k| k.hold_during_stream)
        .flat_map(|k| k.fences.iter().copied())
        .collect()
}

pub fn all_fences() -> Vec<&'static str> {
    REGISTRY
        .iter()
        .flat_map(|k| k.fences.iter().copied())
        .collect()
}

/// Compact per-mode visual output index for the system prompt.
pub fn render_section(mode: TaskMode) -> String {
    let mut s = String::from(
        "# Visual Output\n\nUse a fenced block when a visual beats prose:\n",
    );
    for k in REGISTRY.iter().filter(|k| k.modes.contains(&mode)) {
        s.push_str("- ");
        s.push_str(k.prompt_short);
        s.push('\n');
    }
    s
}

/// On-demand full contracts appended to the active turn when triggered by
/// slash command, router directive, or user prompt intent keywords.
pub fn turn_contracts(mode: TaskMode, user_prompt: &str, forced: &[&str]) -> String {
    let p = user_prompt.to_ascii_lowercase();
    REGISTRY
        .iter()
        .filter(|k| k.modes.contains(&mode))
        .filter(|k| {
            forced.contains(&k.id) || k.intent_keywords.iter().any(|w| p.contains(w))
        })
        .map(|k| k.prompt_full)
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn validate_non_empty(body: &str) -> Result<(), &'static str> {
    if body.trim().is_empty() {
        return Err("empty");
    }
    Ok(())
}

fn validate_mermaid_basic(body: &str) -> Result<(), &'static str> {
    let first = body
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("%%"))
        .ok_or("empty")?
        .to_ascii_lowercase();
    let known = [
        "graph",
        "flowchart",
        "sequencediagram",
        "classdiagram",
        "statediagram",
        "erdiagram",
        "gitgraph",
        "pie",
        "mindmap",
        "timeline",
        "gantt",
        "journey",
    ];
    if known.iter().any(|prefix| first.starts_with(prefix)) {
        Ok(())
    } else {
        Err("shape")
    }
}

fn validate_codex_basic(body: &str) -> Result<(), &'static str> {
    if body.trim().len() < 20 {
        return Err("empty");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_ids_and_fences_are_unique() {
        let mut ids = std::collections::HashSet::new();
        let mut fences = std::collections::HashSet::new();
        for kind in REGISTRY {
            assert!(ids.insert(kind.id), "duplicate kind id {}", kind.id);
            for fence in kind.fences {
                assert!(fences.insert(*fence), "duplicate fence {fence}");
            }
        }
    }

    #[test]
    fn render_section_adapts_by_mode() {
        let code = render_section(TaskMode::Code);
        assert!(code.contains("`chart`"));
        assert!(code.contains("`mermaid`"));
        assert!(code.contains("`finance`"));

        let med = render_section(TaskMode::Medical);
        assert!(med.contains("`chart`"));
        assert!(!med.contains("`finance`"));
    }

    #[test]
    fn turn_contracts_only_load_when_triggered() {
        assert!(turn_contracts(TaskMode::Code, "explain ownership in rust", &[]).is_empty());
        let chart = turn_contracts(TaskMode::Code, "plot a bar chart of latency", &[]);
        assert!(chart.contains("Interactive Chart Contract"));
        assert!(!chart.contains("Mermaid Diagram Contract"));
        let forced = turn_contracts(TaskMode::Code, "hello", &["mermaid"]);
        assert!(forced.contains("Mermaid Diagram Contract"));
    }

    #[test]
    fn basic_validators_work() {
        assert!(crate::render::validate_chart(r#"{"labels":["A"],"series":[{"name":"S","values":[1]}]}"#).is_ok());
        assert_eq!(crate::render::validate_chart("not json"), Err("parse"));
        assert_eq!(crate::render::validate_chart(r#"{"hello":"world"}"#), Err("shape"));
        assert!(validate_mermaid_basic("flowchart TD\nA-->B").is_ok());
        assert_eq!(validate_mermaid_basic("unknown header"), Err("shape"));
    }

    #[test]
    fn render_section_snapshot_per_mode() {
        for mode in TaskMode::ALL {
            let section = render_section(mode);
            assert!(section.starts_with("# Visual Output\n\nUse a fenced block when a visual beats prose:\n"));
            assert!(section.contains("`chart`"));
            assert!(section.contains("`mermaid`"));
            assert!(section.contains("`kpi`"));
            assert!(section.contains("`html`"));
            if matches!(mode, TaskMode::Code | TaskMode::Architect | TaskMode::General | TaskMode::Tutor) {
                assert!(section.contains("`finance`"), "{mode} should include finance");
            } else {
                assert!(!section.contains("`finance`"), "{mode} should omit finance");
            }
        }
    }
}
