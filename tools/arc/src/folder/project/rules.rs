use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arc_rules::CompiledRules;
use arc_syntax::{Report, Source, Span};

use super::ProjectError;
use super::store::{SourceStore, bundled_rule, is_std, normalize_path, rel_key};
use crate::folder::manifest::{MANIFEST_FILE, Manifest};

#[derive(Clone, Debug)]
pub struct RuleFile {
    pub path: String,
    pub text: String,
    pub has_rules: bool,
    pub has_needs: bool,
    source: Arc<Source>,
    compiled: CompiledRules,
}

impl PartialEq for RuleFile {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
            && self.text == other.text
            && self.has_rules == other.has_rules
            && self.has_needs == other.has_needs
    }
}

impl Eq for RuleFile {}

impl RuleFile {
    fn new(path: String, text: String) -> Self {
        let source = Source::new(path.as_str(), text.as_str());
        let compiled = CompiledRules::parse(&source);
        let has_rules = !compiled.file().rules.is_empty();
        let has_needs = !compiled.file().needs.is_empty();
        Self {
            path,
            text,
            has_rules,
            has_needs,
            source,
            compiled,
        }
    }

    #[must_use]
    pub fn source(&self) -> Arc<Source> {
        Arc::clone(&self.source)
    }

    #[must_use]
    pub(crate) fn compiled(&self) -> CompiledRules {
        self.compiled.clone()
    }
}

fn rule_identity(root: &Path, raw: &str) -> String {
    if is_std(raw) {
        return raw.to_owned();
    }
    let path = Path::new(raw);
    let full = if path.is_absolute() {
        normalize_path(path)
    } else {
        normalize_path(&root.join(path))
    };
    full.to_string_lossy().replace('\\', "/")
}

fn unreadable_rule(path: &str) -> ProjectError {
    let source = Source::new(path, "");
    let name = Path::new(path).file_name().and_then(|name| name.to_str());
    let shipped = name.and_then(|name| bundled_rule(&format!("std/{name}")));
    let fix = shipped.map_or_else(
        || "check the path".to_owned(),
        |own| format!("did you mean `{own}`?"),
    );
    ProjectError::Reports(vec![Report::new(
        &source,
        Span::default(),
        "this rule file cannot be read",
        fix,
    )])
}

fn push_rule(
    seen: &mut BTreeSet<String>,
    out: &mut Vec<RuleFile>,
    display: String,
    identity: String,
    text: String,
) {
    if seen.insert(identity) {
        out.push(RuleFile::new(display, text));
    }
}

pub(crate) fn collect_rules(
    root: &Path,
    manifest: Option<&Manifest>,
    extra_rules: &[String],
    folder_rules: &[(String, PathBuf)],
    store: &dyn SourceStore,
) -> Result<Vec<RuleFile>, ProjectError> {
    collect_rules_with_packs(root, manifest, extra_rules, folder_rules, &[], store)
}

pub(crate) fn collect_rules_with_packs(
    root: &Path,
    manifest: Option<&Manifest>,
    extra_rules: &[String],
    folder_rules: &[(String, PathBuf)],
    pack_rules: &[(String, String)],
    store: &dyn SourceStore,
) -> Result<Vec<RuleFile>, ProjectError> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for raw in extra_rules {
        let text = store.read_source(raw).ok_or_else(|| unreadable_rule(raw))?;
        let identity = if is_std(raw) {
            raw.clone()
        } else {
            normalize_path(Path::new(raw))
                .to_string_lossy()
                .replace('\\', "/")
        };
        push_rule(&mut seen, &mut out, raw.clone(), identity, text);
    }
    if let Some(manifest) = manifest {
        for pack in &manifest.packs {
            if let Some(std_path) = bundled_rule(&pack.source) {
                if let Some(text) = store.read_source(&std_path) {
                    push_rule(&mut seen, &mut out, std_path.clone(), std_path, text);
                }
            } else if pack.source.ends_with(".arql") {
                let full = root.join(&pack.source);
                if store.is_file(&full)
                    && let Some(text) = store.read_file(&full)
                {
                    let display = rel_key(&normalize_path(root), &full);
                    let identity = rule_identity(root, &display);
                    push_rule(&mut seen, &mut out, display, identity, text);
                }
            }
        }
        for (display, text) in pack_rules {
            push_rule(
                &mut seen,
                &mut out,
                display.clone(),
                display.clone(),
                text.clone(),
            );
        }
        if let Some(spec_rel) = manifest.project.spec.as_deref() {
            let spec_path = root.join(spec_rel);
            let Some(text) = store.read_file(&spec_path) else {
                return Err(ProjectError::MissingSpec {
                    path: root.join(MANIFEST_FILE).display().to_string(),
                    spec: spec_rel.to_owned(),
                });
            };
            let display = rel_key(&normalize_path(root), &spec_path);
            let identity = rule_identity(root, &display);
            push_rule(&mut seen, &mut out, display, identity, text);
        }
    }
    for (rel, full) in folder_rules {
        let identity = rule_identity(root, rel);
        if seen.contains(&identity) {
            continue;
        }
        if let Some(text) = store.read_file(full) {
            push_rule(&mut seen, &mut out, rel.clone(), identity, text);
        }
    }
    Ok(out)
}
