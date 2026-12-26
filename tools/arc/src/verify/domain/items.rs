use arc_syntax::{Act, Change, Field, File, Hole, Need, Part, Rule};
use blake3::Hasher;

use super::{
    FieldRole, Streams, hash_expr_full, hash_expr_split, hash_field_split, hash_len, hash_opt_name,
    hash_opt_str, hash_str,
};

pub(super) fn hash_rules(rules: &[Rule], out: &mut Streams) {
    let mut sorted: Vec<&Rule> = rules.iter().collect();
    sorted.sort_by(|a, b| a.name.text.cmp(&b.name.text));
    out.dossier.update(b"RL");
    hash_len(&mut out.dossier, sorted.len());
    for rule in sorted {
        hash_str(&mut out.dossier, &rule.name.text);
        hash_len(&mut out.dossier, rule.binds.len());
        for (var, kind) in &rule.binds {
            hash_str(&mut out.dossier, &var.text);
            hash_str(&mut out.dossier, &kind.text);
        }
        hash_len(&mut out.dossier, rule.filters.len());
        for expr in &rule.filters {
            hash_expr_full(&mut out.dossier, expr);
        }
        hash_len(&mut out.dossier, rule.checks.len());
        for expr in &rule.checks {
            hash_expr_full(&mut out.dossier, expr);
        }
        hash_opt_str(&mut out.dossier, rule.say.as_deref());
    }
}

pub(super) fn hash_needs(needs: &[Need], out: &mut Streams) {
    let mut sorted: Vec<&Need> = needs.iter().collect();
    sorted.sort_by(|a, b| a.name.text.cmp(&b.name.text));
    out.dossier.update(b"ND");
    hash_len(&mut out.dossier, sorted.len());
    for need in sorted {
        hash_str(&mut out.dossier, &need.name.text);
        hash_opt_str(
            &mut out.dossier,
            need.must.as_ref().map(|(s, _)| s.as_str()),
        );
        hash_opt_str(
            &mut out.dossier,
            need.given_by.as_ref().map(|(s, _)| s.as_str()),
        );
        hash_opt_str(
            &mut out.dossier,
            need.verified_by.as_ref().map(|(s, _)| s.as_str()),
        );
        hash_opt_str(
            &mut out.dossier,
            need.rule.as_ref().map(|(s, _)| s.as_str()),
        );
        hash_opt_str(
            &mut out.dossier,
            need.check.as_ref().map(|(s, _)| s.as_str()),
        );
    }
}

pub(super) fn hash_file_tests(file: &File, h: &mut Hasher) {
    let mut sorted: Vec<_> = file.tests.iter().collect();
    sorted.sort_by(|a, b| a.name.text.cmp(&b.name.text));
    h.update(b"TS");
    hash_len(h, sorted.len());
    for test in sorted {
        hash_str(h, &test.name.text);
        hash_opt_name(h, test.part.as_ref());
        hash_len(h, test.checks.len());
        for (expr, say) in &test.checks {
            hash_expr_full(h, expr);
            hash_opt_str(h, say.as_deref());
        }
    }
}

pub(super) fn hash_part_tests(part: &Part, h: &mut Hasher) {
    let mut sorted: Vec<_> = part.tests.iter().collect();
    sorted.sort_by(|a, b| a.name.text.cmp(&b.name.text));
    h.update(b"PT");
    hash_len(h, sorted.len());
    for test in sorted {
        hash_str(h, &test.name.text);
        hash_opt_name(h, test.part.as_ref());
        hash_len(h, test.checks.len());
        for (expr, say) in &test.checks {
            hash_expr_full(h, expr);
            hash_opt_str(h, say.as_deref());
        }
    }
}

pub(super) fn hash_change(change: &Change, out: &mut Streams) {
    hash_str(&mut out.geo, &change.name.text);
    match &change.bind {
        Some((var, kind)) => {
            out.geo.update(&[1u8]);
            hash_str(&mut out.geo, &var.text);
            hash_str(&mut out.geo, &kind.text);
        }
        None => {
            out.geo.update(&[0u8]);
        }
    }
    hash_len(&mut out.geo, change.filters.len());
    for expr in &change.filters {
        hash_expr_split(expr, out);
    }
    hash_len(&mut out.geo, change.picks.len());
    for (touch, expr) in &change.picks {
        hash_str(&mut out.geo, touch.text());
        hash_expr_split(expr, out);
    }
    hash_len(&mut out.geo, change.checks.len());
    for expr in &change.checks {
        hash_expr_split(expr, out);
    }
    hash_len(&mut out.geo, change.acts.len());
    for act in &change.acts {
        hash_act(act, out);
    }
}

fn hash_act(act: &Act, out: &mut Streams) {
    hash_str(&mut out.geo, act.deed.text());
    hash_str(&mut out.geo, &act.on.text);
    let mut fields: Vec<(&str, &Field)> = act
        .fields
        .iter()
        .map(|f| (f.name.text.as_str(), f))
        .collect();
    fields.sort_by(|a, b| a.0.cmp(b.0));
    hash_len(&mut out.geo, fields.len());
    for (_, field) in fields {
        hash_field_split(field, FieldRole::Set, out);
    }
}

pub(super) fn hash_holes(h: &mut Hasher, holes: &[Hole]) {
    let mut names: Vec<&str> = Vec::new();
    for hole in holes {
        for name in &hole.names {
            names.push(name.as_str());
        }
    }
    names.sort_unstable();
    h.update(b"HL");
    hash_len(h, names.len());
    for name in names {
        hash_str(h, name);
    }
}
