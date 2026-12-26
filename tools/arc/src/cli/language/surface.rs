use super::Entry;
use super::Registry;
use super::Stage;
use arc_design::{
    CAD_HINTS, FUNCTIONS, Holds, JOINS, KINDS, WORDS, Word, deprecated_cad_hint, form, share,
};
use arc_syntax::{ArcVersion, BINARY, Source, parse, unit, units};

fn add(items: &mut Registry, key: String, signature: String) {
    items.insert(
        key,
        Entry {
            signature,
            stage: Stage::Stable,
        },
    );
}

fn fields(items: &mut Registry, prefix: &str, words: &[Word]) {
    for word in words {
        let key = format!("{prefix}.{}", word.name);
        let signature = match word.holds {
            Holds::Plain(kind) => kind.into(),
            Holds::One(options) => options.join("|"),
            Holds::Place => "place".into(),
            Holds::Record(children) => {
                fields(items, &key, children);
                "record".into()
            }
        };
        add(items, key, signature);
    }
}

pub(super) fn collect(edition: ArcVersion) -> Result<Registry, String> {
    let mut items = Registry::new();
    for (name, _, power) in BINARY {
        add(&mut items, format!("operator.{name}"), power.to_string());
    }
    for (form, _) in WORDS {
        add(&mut items, format!("syntax.{form}"), String::new());
    }
    for f in FUNCTIONS {
        add(
            &mut items,
            format!("builtin.{}", f.name),
            format!("{} {}..{}", f.form, f.arity.0, f.arity.1),
        );
    }
    for (name, _) in units() {
        let u = unit(name).ok_or_else(|| format!("Missing unit {name}\n"))?;
        add(
            &mut items,
            format!("unit.{name}"),
            format!("{:?} {}", u.dims, u.factor),
        );
    }
    for kind in &KINDS {
        add(
            &mut items,
            format!("solid.{}", kind.name),
            kind.faces.join("|"),
        );
        for slot in kind.slots {
            add(
                &mut items,
                format!("solid.{}.{}", kind.name, slot.name),
                format!("{} required={}", slot.kind, slot.need),
            );
        }
    }
    fields(&mut items, "join", &JOINS);
    for hint in crate::help::words::HINTS {
        fields(&mut items, hint.name, hint.words);
    }
    for spec in CAD_HINTS {
        let key = format!("cad.{}", spec.name);
        let entry = items.entry(key).or_insert_with(|| Entry {
            signature: "hint".into(),
            stage: Stage::Stable,
        });
        if let Some((since, into, _, _)) = deprecated_cad_hint(spec.name) {
            let since = ArcVersion::parse(&format!("{since}.0"))
                .ok_or_else(|| format!("Invalid lifecycle version {since}\n"))?;
            if edition >= since {
                entry.stage = Stage::Deprecated {
                    since,
                    replacement: format!("cad.{into}"),
                    code: "ARC1002".into(),
                    fix: "arc migrate PATH".into(),
                };
            }
        }
    }
    let library = share();
    if library.parts.is_empty() || library.rules.is_empty() {
        return Err("Missing standard library\n".into());
    }
    for &(path, text) in library.parts.iter().chain(&library.rules) {
        let source = Source::new(path, text);
        let (file, reports) = parse(&source);
        if !reports.is_empty() {
            return Err(crate::folder::find::shown(&reports));
        }
        for part in &file.parts {
            add(
                &mut items,
                format!("part.{path}.{}", part.name.text),
                form(&source, part),
            );
        }
        for rule in file.rules {
            let binds = rule
                .binds
                .into_iter()
                .map(|(_, kind)| kind.text)
                .collect::<Vec<_>>();
            add(
                &mut items,
                format!("rule.{path}.{}", rule.name.text),
                binds.join(","),
            );
        }
    }
    for (name, item) in &items {
        if let Stage::Deprecated { replacement, .. } = &item.stage
            && !items
                .get(replacement)
                .is_some_and(|e| e.stage == Stage::Stable)
        {
            return Err(format!("Invalid replacement for {name}\n"));
        }
    }
    Ok(items)
}
