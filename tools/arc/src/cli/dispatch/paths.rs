use super::super::Verb;

pub(crate) fn resolve_design_path(raw: &str) -> String {
    let raw = raw.strip_prefix("arc:").unwrap_or(raw);
    if let Some(name) = raw.strip_prefix("std/parts/")
        && crate::help::card::library(&format!("std/{name}"))
    {
        return format!("std/{name}");
    }
    let path = std::path::Path::new(raw);
    if !path.is_relative()
        || raw.starts_with("design/")
        || raw.starts_with("std/")
        || raw.starts_with("rules/")
        || raw.starts_with("./")
        || raw.starts_with("../")
        || raw.is_empty()
    {
        return raw.to_owned();
    }
    if !(raw.ends_with(".arcl") || raw.ends_with(".arql")) || path.exists() {
        return raw.to_owned();
    }
    let candidate = std::path::Path::new("design").join(raw);
    if candidate.is_file() {
        let resolved = format!("design/{raw}");
        let _sent = std::io::Write::write_all(
            &mut std::io::stderr(),
            format!("note: resolved `{raw}` -> `{resolved}`\n").as_bytes(),
        );
        return resolved;
    }
    raw.to_owned()
}

pub(super) fn normalize_design_paths(verb: &mut Option<Verb>) {
    let Some(v) = verb else { return };
    match v {
        Verb::Read { file, .. } => *file = resolve_design_path(file),
        Verb::Verify { file, rules, .. } => {
            *file = resolve_design_path(file);
            for rule in rules {
                *rule = resolve_design_path(rule);
            }
        }
        Verb::Render { file, batch, .. } => {
            if let Some(f) = file {
                *f = resolve_design_path(f);
            }
            for item in &mut batch.batch {
                *item = resolve_design_path(item);
            }
        }
        Verb::Sig(args) => args.path = resolve_design_path(&args.path),
        Verb::Check(args) => {
            args.file = resolve_design_path(&args.file);
            for rule in &mut args.rules {
                *rule = resolve_design_path(rule);
            }
        }
        Verb::Patch(args) => args.file = resolve_design_path(&args.file),
        Verb::Pick(args) => args.file = resolve_design_path(&args.file),
        Verb::Eval(args) => {
            if let Some(f) = &mut args.file {
                *f = resolve_design_path(f);
            }
        }
        _ => {}
    }
}
