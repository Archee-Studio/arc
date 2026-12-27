use std::collections::BTreeMap;

use arc_design::{FUNCTIONS, JOINS, KINDS, WORDS, share};
use arc_syntax::{COMPILER_VERSION, CURRENT_EDITION, Edition, Lines as _, Source, parse, units};

fn grouped_units() -> String {
    let mut by_kind: BTreeMap<String, Vec<&'static str>> = BTreeMap::new();
    for (name, kind) in units() {
        by_kind.entry(kind).or_default().push(name);
    }
    let mut lines = Vec::new();
    for (kind, names) in by_kind {
        let label = if kind == "number" {
            "ratio".to_owned()
        } else {
            kind
        };
        lines.push(format!("  {label}: {}", names.join(" ")));
    }
    lines.join("\n")
}

fn live_keywords() -> String {
    let mut words: Vec<&str> = WORDS
        .iter()
        .filter_map(|(form, _)| form.split_whitespace().next())
        .collect();
    words.sort_unstable();
    words.dedup();
    let joins: Vec<&str> = JOINS.iter().map(|w| w.name).collect();
    let solids: Vec<&str> = KINDS.iter().map(|k| k.name).collect();
    let fns: Vec<&str> = FUNCTIONS.iter().map(|f| f.name).collect();
    format!(
        "solids: {}\nkeywords: {}\njoins: {}\nfunctions: {}\n",
        solids.join(" "),
        words.join(" "),
        joins.join(" "),
        fns.join(" ")
    )
}

fn edition_rules() -> String {
    let ed = Edition::V02;
    let implicit = if ed.allows_implicit_export() {
        "allowed"
    } else {
        "explicit `export`"
    };
    let explicit_units = if ed.requires_explicit_units() {
        "required"
    } else {
        "optional"
    };
    let dup_imports = if ed.forbids_duplicate_imports() {
        "forbidden"
    } else {
        "allowed"
    };
    format!(
        "edition {CURRENT_EDITION} (strict={}): exports={implicit}, units={explicit_units}, duplicate_imports={dup_imports}\n",
        ed.is_strict()
    )
}

fn std_signatures(cap: usize) -> String {
    let mut items = Vec::new();
    for &(file, text) in &share().parts {
        let module = file.strip_suffix(".arcl").unwrap_or(file);
        let source = Source::new(format!("std/{file}"), text);
        let (parsed, _) = parse(&source);
        if parsed.parts.is_empty() {
            continue;
        }
        let pub_names: Vec<&str> = parsed
            .parts
            .iter()
            .map(|part| part.name.text.as_str())
            .filter(|name| !name.ends_with("_size"))
            .collect();
        let pool: Vec<&str> = if pub_names.is_empty() {
            parsed.parts.iter().map(|p| p.name.text.as_str()).collect()
        } else {
            pub_names
        };
        if cap == 0 || pool.as_slice() == [module] {
            items.push(module.to_owned());
        } else {
            let head: Vec<&str> = pool.iter().copied().take(cap).collect();
            let rest = pool.len().saturating_sub(head.len());
            if rest > 0 {
                items.push(format!("{module}({}+{rest})", head.join(",")));
            } else {
                items.push(format!("{module}({})", head.join(",")));
            }
        }
    }
    let mut out = String::new();
    let mut col = 0_usize;
    for item in items {
        let next = if col == 0 {
            item.len()
        } else {
            col + 1 + item.len()
        };
        if col > 0 && next > 100 {
            out.push('\n');
            col = 0;
        } else if col > 0 {
            out.push(' ');
            col += 1;
        }
        out.push_str(&item);
        col += item.len();
    }
    if col > 0 {
        out.push('\n');
    }
    out
}

pub(crate) fn render() -> String {
    let mut out = String::new();
    out.line(format_args!(
        "# Arc v{COMPILER_VERSION} live cheat sheet (edition {CURRENT_EDITION})"
    ));
    out.push_str(&edition_rules());
    out.push('\n');
    out.line(format_args!("## Canonical syntax"));
    out.line(format_args!(
        "arc 0.2.0\nexport seal wall = 10 mm\npart bracket(span = 120 mm, d = 11 mm) {{\n  body = block {{ length = span, width = 60 mm, height = wall }}\n  cut bore = cylinder {{ d = d @ H7, length = wall }}\n  pts = [[0, 0], [40, 0], [40, 60]] mm\n  mode = if span > 100 mm {{ 1 }} else {{ 2 }}\n  join bore in body.top {{ left = 20 mm, centred = true, lift = 0 }}\n  check span ~= 120 mm within 5%\n}}"
    ));
    out.push('\n');
    out.line(format_args!("## Live vocabulary"));
    out.push_str(&live_keywords());
    out.push('\n');
    out.line(format_args!("## Units"));
    out.line(format_args!("{}", grouped_units()));
    out.push('\n');
    out.line(format_args!("## Agent workflow"));
    out.line(format_args!(
        "- Start: `arc init --kind <k>` | `arc read std --card --examples` | `arc search --idiom [topic]`"
    ));
    out.line(format_args!(
        "- Lookup: `arc read std --card PART` | `arc read std --sig --full` | `arc search WORD`"
    ));
    out.line(format_args!("- Verify: `arc check --agent FILE` | `arc verify FILE --fast --only fail` | `arc fix FILE` | `arc fmt --fix FILE`"));
    out.line(format_args!("- Inspect: `arc inspect FILE --ascii|--bounds|--mating` | `arc query faces FILE` | `arc eval EXPR` | `arc read FILE PATH --why` | `arc diff OLD NEW` | `arc explain CODE`"));
    out.line(format_args!("- Docs: `arc doc --test [DIR]` | Render: `arc render FILE --to dxf,pdf,png --parts --dossier pdf -o out`"));
    out.push('\n');
    out.line(format_args!(
        "## std/ modules (no `use` needed for std parts)"
    ));
    let budget = 7600_usize.saturating_sub(out.len());
    for cap in [2, 1, 0] {
        let sigs = std_signatures(cap);
        if sigs.len() <= budget {
            out.push_str(&sigs);
            return out;
        }
    }
    let sigs = std_signatures(0);
    let cut = sigs
        .get(..budget)
        .and_then(|s| s.rfind([' ', '\n']))
        .unwrap_or(budget.min(sigs.len()));
    out.line(format_args!("{}", sigs.get(..cut).unwrap_or("")));
    out
}

#[cfg(test)]
#[path = "llm.test.rs"]
mod tests;
