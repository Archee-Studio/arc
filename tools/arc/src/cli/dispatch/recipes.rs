pub(super) const QUICK_RECIPES: &str = "\
## Top recipes
- Relative import: `use ./frame` (loads `./frame.arcl`; std parts need no `use`)
- Sheet size: `cad = { sheet = \"A0\", general = \"ISO 2768-mK\", views = [\"front\", \"top\", \"left\"] }`
- Multi-sheet: `cad = { sheets = [{ of = \"sub.part\", name = \"Part\", title = { number = \"01\" } }] }`
- Sheet dims: `cad = { dims = [\"d\", \"length\"] }` or `dims = [{ length = [\"a\", \"b\"], side = \"left\" }]`
- Param sweep: `arc verify FILE --params k=v` (inline `a=25mm,b=40mm`, JSON file, or `-`; no copy)
- Hit-test sheet: `arc pick FILE --at X,Y --json` (`--norm` for top-left image coords, `--nearest`)
";
const MAX_SUMMARY_LINES: usize = 30;
const LLM_CARD_LIMIT: usize = 7950;

pub(super) fn trim_vec(items: Vec<String>) -> Vec<String> {
    items
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

pub(super) fn cap_summary_lines(text: String) -> String {
    let total = text.lines().count();
    if total <= MAX_SUMMARY_LINES {
        return text;
    }
    let keep = MAX_SUMMARY_LINES.saturating_sub(1);
    let mut lines: Vec<&str> = text.lines().take(keep).collect();
    let more = total.saturating_sub(keep);
    let tail = format!("... ({more} more lines; use --match/--fields or --full)");
    lines.push(&tail);
    format!("{}\n", lines.join("\n"))
}

fn compact_std_lines(section: &str) -> String {
    let mut names = Vec::new();
    for token in section.split_whitespace() {
        let name = token.split('(').next().unwrap_or(token);
        if !name.is_empty() {
            names.push(name);
        }
    }
    let mut out = String::new();
    let mut col = 0_usize;
    for name in names {
        let next = if col == 0 {
            name.len()
        } else {
            col + 1 + name.len()
        };
        if col > 0 && next > 100 {
            out.push('\n');
            col = 0;
        } else if col > 0 {
            out.push(' ');
            col += 1;
        }
        out.push_str(name);
        col += name.len();
    }
    if col > 0 {
        out.push('\n');
    }
    out
}

pub(super) fn with_top_recipes(raw: String) -> String {
    let marker = "## std/";
    let inserted = if let Some(at) = raw.find(marker) {
        let head = raw.get(..at).unwrap_or("");
        let tail = raw.get(at..).unwrap_or("");
        format!("{head}{QUICK_RECIPES}\n{tail}")
    } else {
        format!("{raw}\n{QUICK_RECIPES}")
    };
    if inserted.len() <= LLM_CARD_LIMIT {
        return inserted;
    }
    let Some(at) = inserted.find(marker) else {
        return inserted;
    };
    let head = inserted.get(..at).unwrap_or("");
    let tail = inserted.get(at..).unwrap_or("");
    let Some(nl) = tail.find('\n') else {
        return inserted;
    };
    let heading = tail.get(..=nl).unwrap_or("");
    let body = tail.get(nl + 1..).unwrap_or("");
    let compact = compact_std_lines(body);
    format!("{head}{heading}{compact}")
}

pub(super) fn summarize_skill(words: &[String], full: &str) -> String {
    const MAX_LINES: usize = 40;
    let page = words.first().map_or("guide", String::as_str);
    let mut lines = vec![format!("# arc --skill {page} --summary")];
    for recipe in QUICK_RECIPES.lines() {
        if lines.len() < MAX_LINES - 1 {
            lines.push(recipe.to_owned());
        }
    }
    let mut in_code = false;
    let mut kept_code = 0_usize;
    for raw in full.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if trimmed.starts_with("Sections:")
            || trimmed.starts_with("## ")
            || trimmed.starts_with("### ")
            || trimmed.starts_with("- ")
            || trimmed.starts_with("* ")
            || trimmed.starts_with('|')
        {
            if lines.len() >= MAX_LINES - 1 {
                break;
            }
            let compact: String = trimmed.chars().take(120).collect();
            lines.push(compact);
            continue;
        }
        if in_code && kept_code < 4 && lines.len() < MAX_LINES - 1 {
            let compact: String = trimmed.chars().take(100).collect();
            lines.push(format!("  {compact}"));
            kept_code += 1;
        }
    }
    if full.lines().count() > MAX_LINES {
        lines.push(format!(
            "... (full: `arc --skill {page}` or `arc --skill {page} KEY`)"
        ));
    }
    lines.truncate(MAX_LINES);
    format!("{}\n", lines.join("\n"))
}
