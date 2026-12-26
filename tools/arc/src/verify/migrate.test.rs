use std::fs;
use std::path::Path;

use arc_design::deprecated_cad_hint;
use arc_syntax::{ExprKind, Member, Source, parse};

fn rewrite_source(path: &str, text: &str) -> Result<(String, usize), String> {
    Ok(super::rewrite_source(path, text, None)?.unwrap_or_else(|| (text.to_owned(), 0)))
}

#[test]
fn rewrites_deprecated_oil_record_and_flag_idempotently() {
    let record_src = "arc 0.1.0\npart tank {\n  cad = { views = [\"front\"], oil = { of = \"room\", high = -10 mm, low = -30 mm } }\n}\n";
    let (once, n1) = rewrite_source("tank.arcl", record_src).unwrap();
    assert_eq!(n1, 1);
    assert!(
        once.contains("medium = [{ kind = \"oil\", of = \"room\""),
        "{once}"
    );
    assert!(!once.contains("oil ="), "{once}");
    let (twice, n2) = rewrite_source("tank.arcl", &once).unwrap();
    assert_eq!(n2, 0);
    assert_eq!(once, twice);

    let flag_src = "arc 0.1.0\npart dry {\n  cad = { oil = false, views = [\"front\"] }\n}\n";
    let (once_f, nf1) = rewrite_source("dry.arcl", flag_src).unwrap();
    assert_eq!(nf1, 1);
    assert!(once_f.contains("medium = false"), "{once_f}");
    let (twice_f, nf2) = rewrite_source("dry.arcl", &once_f).unwrap();
    assert_eq!(nf2, 0);
    assert_eq!(once_f, twice_f);
}

#[test]
fn preserves_notes_around_list_items_and_explicit_kinds() {
    let text = r#"arc 0.1.0
part tank {
  cad = { oil = [
    @ upper 🔩
    { of = "room" },
    @ lower
    { kind = "oil", of = "sump" }
    @ keep the drain clear
  ] }
}
"#
    .replace('@', "//");
    let (out, count) = rewrite_source("tank.arcl", &text).unwrap();
    assert_eq!(count, 1);
    for note in ["// upper 🔩", "// lower", "// keep the drain clear"] {
        assert_eq!(out.matches(note).count(), 1, "{out}");
    }
    assert_eq!(out.matches("kind =").count(), 2);
    assert_eq!(rewrite_source("tank.arcl", &out).unwrap(), (out, 0));
}

#[test]
fn duplicate_deprecated_keys_cannot_be_renamed_together() {
    let text = "arc 0.1.0\npart tank {\n  cad = { oil = true, oil = false }\n}\n";
    assert!(rewrite_source("tank.arcl", text).is_err());
}

#[test]
fn std_and_examples_use_no_deprecated_cad_hints() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut offenders = Vec::new();
    for dir in ["../../std/parts", "../../std/robots", "tests/parts"].map(|dir| manifest.join(dir))
    {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("arcl") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let (file, _) = parse(&Source::new(path.to_string_lossy().as_ref(), text));
            for part in &file.parts {
                for member in &part.members {
                    let Member::Set(cad) = member else { continue };
                    if cad.name.text != "cad" {
                        continue;
                    }
                    let ExprKind::Record { of: None, fields } = &cad.value.kind else {
                        continue;
                    };
                    for field in fields {
                        if deprecated_cad_hint(&field.name.text).is_some() {
                            offenders.push(format!("{}: cad.{}", path.display(), field.name.text));
                        }
                    }
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "deprecated cad hints found: {offenders:?}"
    );
}
