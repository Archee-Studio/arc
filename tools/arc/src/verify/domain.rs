mod expr;
mod items;

use arc_design::Library;
use arc_syntax::{
    Change, Const, EnumDecl, Field, File, Input, Join, Member, Part, Path, Refinement, Source,
    SpecDecl, Use, parse,
};
use blake3::Hasher;

#[cfg(test)]
pub(crate) use expr::PURE_CAD_KEYS;
pub(crate) use expr::hex_encode;
pub(crate) use expr::is_pure_cad_key;
pub(crate) use expr::{
    FieldRole, collect_cad_report_extras, collect_expr_extras, field_is_pure_domain,
    hash_expr_full, hash_expr_geo, hash_expr_opt_geo, hash_field_geo_only, hash_len, hash_opt_name,
    hash_opt_str, hash_origin, hash_path, hash_str,
};
use items::{hash_change, hash_file_tests, hash_holes, hash_needs, hash_part_tests, hash_rules};

const GEO_DOMAIN: &[u8] = b"arc.domain.geo.v1\0";
const CAD2D_DOMAIN: &[u8] = b"arc.domain.cad2d.v1\0";
const DOSSIER_DOMAIN: &[u8] = b"arc.domain.dossier.v1\0";
const MEMBER_DOMAIN: &[u8] = b"arc.domain.member.v1\0";
const FALLBACK_DOMAIN: &[u8] = b"arc.domain.raw.v1\0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DomainDigests {
    pub(crate) geo: [u8; 32],
    pub(crate) cad2d: [u8; 32],
    pub(crate) dossier: [u8; 32],
}

impl DomainDigests {
    pub(crate) fn geo_hex(self) -> String {
        hex_encode(&self.geo)
    }

    #[cfg(test)]
    pub(crate) fn cad2d_hex(self) -> String {
        hex_encode(&self.cad2d)
    }

    #[cfg(test)]
    pub(crate) fn dossier_hex(self) -> String {
        hex_encode(&self.dossier)
    }
}

struct Streams {
    geo: Hasher,
    cad: Hasher,
    dossier: Hasher,
}

impl Streams {
    fn new() -> Self {
        let mut geo = Hasher::new();
        geo.update(GEO_DOMAIN);
        let mut cad = Hasher::new();
        cad.update(CAD2D_DOMAIN);
        let mut dossier = Hasher::new();
        dossier.update(DOSSIER_DOMAIN);
        Self { geo, cad, dossier }
    }

    fn finish(self) -> DomainDigests {
        let geo = *self.geo.finalize().as_bytes();
        let cad_extra = *self.cad.finalize().as_bytes();
        let dossier_extra = *self.dossier.finalize().as_bytes();

        let mut cad_final = Hasher::new();
        cad_final.update(CAD2D_DOMAIN);
        cad_final.update(&geo);
        cad_final.update(&cad_extra);

        let mut dossier_final = Hasher::new();
        dossier_final.update(DOSSIER_DOMAIN);
        dossier_final.update(&geo);
        dossier_final.update(&dossier_extra);

        DomainDigests {
            geo,
            cad2d: *cad_final.finalize().as_bytes(),
            dossier: *dossier_final.finalize().as_bytes(),
        }
    }
}

#[derive(Clone, Copy)]
enum SourceState {
    Present,
    Lost,
}

impl SourceState {
    const fn tag(self) -> u8 {
        match self {
            Self::Present => 0,
            Self::Lost => 1,
        }
    }
}

pub(crate) fn digests(library: &Library) -> DomainDigests {
    let mut files: Vec<_> = library.files.iter().collect();
    files.sort_by(|a, b| a.source.name.cmp(&b.source.name));

    let mut out = Streams::new();
    hash_len(&mut out.geo, files.len());
    for loaded in files {
        let state = if loaded.lost {
            SourceState::Lost
        } else {
            SourceState::Present
        };
        hash_source_entry(&loaded.source, state, &mut out);
    }
    out.finish()
}

#[cfg(test)]
pub(crate) fn digests_for_source(name: &str, text: &str) -> DomainDigests {
    let source = Source::new(name, text);
    let mut out = Streams::new();
    hash_len(&mut out.geo, 1);
    hash_source_entry(&source, SourceState::Present, &mut out);
    out.finish()
}

fn hash_source_entry(source: &Source, state: SourceState, out: &mut Streams) {
    hash_str(&mut out.geo, &source.name);
    out.geo.update(&[state.tag()]);
    hash_str(&mut out.cad, &source.name);
    hash_str(&mut out.dossier, &source.name);

    let (file, reports) = parse(source);
    if !reports.is_empty() {
        out.geo.update(FALLBACK_DOMAIN);
        hash_str(&mut out.geo, &source.text);
        out.cad.update(FALLBACK_DOMAIN);
        hash_str(&mut out.cad, &source.text);
        out.dossier.update(FALLBACK_DOMAIN);
        hash_str(&mut out.dossier, &source.text);
        return;
    }

    hash_file(&file, out);
}

fn hash_file(file: &File, out: &mut Streams) {
    match file.version {
        Some(ver) => {
            out.geo.update(&[1u8]);
            out.geo.update(&ver.major.to_le_bytes());
            out.geo.update(&ver.minor.to_le_bytes());
        }
        None => {
            out.geo.update(&[0u8]);
        }
    }

    let mut uses: Vec<&Use> = file.uses.iter().collect();
    uses.sort_by(|a, b| {
        a.text.cmp(&b.text).then_with(|| {
            a.alias
                .as_ref()
                .map(|n| n.text.as_str())
                .cmp(&b.alias.as_ref().map(|n| n.text.as_str()))
        })
    });
    hash_len(&mut out.geo, uses.len());
    for item in uses {
        hash_use(&mut out.geo, item);
    }

    let mut types: Vec<&Refinement> = file.types.iter().collect();
    types.sort_by(|a, b| a.name.text.cmp(&b.name.text));
    hash_len(&mut out.geo, types.len());
    for item in types {
        hash_str(&mut out.geo, &item.name.text);
        hash_str(&mut out.geo, &item.base.text);
        match &item.pred {
            Some(expr) => {
                out.geo.update(&[1u8]);
                hash_expr_split(expr, out);
            }
            None => {
                out.geo.update(&[0u8]);
            }
        }
    }

    let mut enums: Vec<&EnumDecl> = file.enums.iter().collect();
    enums.sort_by(|a, b| a.name.text.cmp(&b.name.text));
    hash_len(&mut out.geo, enums.len());
    for item in enums {
        hash_str(&mut out.geo, &item.name.text);
        hash_len(&mut out.geo, item.variants.len());
        for variant in &item.variants {
            hash_str(&mut out.geo, &variant.text);
        }
    }

    let mut specs: Vec<&SpecDecl> = file.specs.iter().collect();
    specs.sort_by(|a, b| a.name.text.cmp(&b.name.text));
    hash_len(&mut out.geo, specs.len());
    for item in specs {
        hash_str(&mut out.geo, &item.name.text);
        let mut fields: Vec<_> = item.fields.iter().collect();
        fields.sort_by(|a, b| a.name.text.cmp(&b.name.text));
        hash_len(&mut out.geo, fields.len());
        for field in fields {
            hash_str(&mut out.geo, &field.name.text);
            hash_str(&mut out.geo, &field.kind.text);
        }
    }

    let mut consts: Vec<&Const> = file.consts.iter().collect();
    consts.sort_by(|a, b| a.field.name.text.cmp(&b.field.name.text));
    hash_len(&mut out.geo, consts.len());
    for item in consts {
        out.geo
            .update(&[u8::from(item.exported), u8::from(item.sealed)]);
        hash_field_split(&item.field, FieldRole::Set, out);
    }

    let mut parts: Vec<&Part> = file.parts.iter().collect();
    parts.sort_by(|a, b| a.name.text.cmp(&b.name.text));
    hash_len(&mut out.geo, parts.len());
    for part in parts {
        hash_part(part, out);
    }

    hash_rules(&file.rules, out);

    let mut changes: Vec<&Change> = file.changes.iter().collect();
    changes.sort_by(|a, b| a.name.text.cmp(&b.name.text));
    hash_len(&mut out.geo, changes.len());
    for change in changes {
        hash_change(change, out);
    }

    hash_needs(&file.needs, out);
    hash_file_tests(file, &mut out.dossier);

    hash_holes(&mut out.geo, &file.holes);
}

fn hash_use(hasher: &mut Hasher, item: &Use) {
    hash_str(hasher, &item.text);
    hash_opt_name(hasher, item.alias.as_ref());
    match &item.items {
        Some(names) => {
            hasher.update(&[1u8]);
            let mut sorted: Vec<&str> = names.iter().map(|n| n.text.as_str()).collect();
            sorted.sort_unstable();
            hash_len(hasher, sorted.len());
            for name in sorted {
                hash_str(hasher, name);
            }
        }
        None => {
            hasher.update(&[0u8]);
        }
    }
}

fn hash_part(part: &Part, out: &mut Streams) {
    hash_str(&mut out.geo, &part.name.text);
    hash_str(&mut out.cad, &part.name.text);
    hash_str(&mut out.dossier, &part.name.text);
    out.geo.update(&[u8::from(part.exported)]);

    let mut impls: Vec<&str> = part.implements.iter().map(|n| n.text.as_str()).collect();
    impls.sort_unstable();
    hash_len(&mut out.geo, impls.len());
    for name in impls {
        hash_str(&mut out.geo, name);
    }

    hash_members(&part.members, out);
    hash_defaults(&part.defaults, out);

    let mut exports: Vec<(&str, &Path)> = part
        .exports
        .iter()
        .map(|(n, p)| (n.text.as_str(), p))
        .collect();
    exports.sort_by(|a, b| a.0.cmp(b.0));
    hash_len(&mut out.geo, exports.len());
    for (name, path) in exports {
        hash_str(&mut out.geo, name);
        hash_path(&mut out.geo, path);
    }

    hash_part_tests(part, &mut out.dossier);

    hash_holes(&mut out.geo, &part.holes);
}

fn member_geo_digest(member: &Member) -> Option<[u8; 32]> {
    let mut geo = Hasher::new();
    geo.update(GEO_DOMAIN);
    hash_member_geo_only(member, &mut geo).then(|| *geo.finalize().as_bytes())
}

fn hash_members(members: &[Member], out: &mut Streams) {
    let mut geo_named: Vec<(&str, [u8; 32])> = Vec::new();
    let mut geo_unnamed: Vec<[u8; 32]> = Vec::new();
    let mut cad_entries: Vec<[u8; 32]> = Vec::new();
    let mut dossier_entries: Vec<[u8; 32]> = Vec::new();

    for member in members {
        if let Some(digest) = member_geo_digest(member) {
            match member.name() {
                Some(name) => geo_named.push((name.text.as_str(), digest)),
                None => geo_unnamed.push(digest),
            }
        }
        let mut cad_h = Hasher::new();
        cad_h.update(MEMBER_DOMAIN);
        let mut dos_h = Hasher::new();
        dos_h.update(MEMBER_DOMAIN);
        let mut has_cad = false;
        let mut has_dos = false;
        collect_member_extras(member, &mut cad_h, &mut has_cad, &mut dos_h, &mut has_dos);
        if has_cad {
            cad_entries.push(*cad_h.finalize().as_bytes());
        }
        if has_dos {
            dossier_entries.push(*dos_h.finalize().as_bytes());
        }
    }

    geo_named.sort_by(|a, b| a.0.cmp(b.0).then_with(|| a.1.cmp(&b.1)));
    geo_unnamed.sort_unstable();
    cad_entries.sort_unstable();
    dossier_entries.sort_unstable();

    out.geo.update(b"GN");
    hash_len(&mut out.geo, geo_named.len());
    for (_, digest) in geo_named {
        out.geo.update(&digest);
    }
    out.geo.update(b"GU");
    hash_len(&mut out.geo, geo_unnamed.len());
    for digest in geo_unnamed {
        out.geo.update(&digest);
    }
    out.cad.update(b"CE");
    hash_len(&mut out.cad, cad_entries.len());
    for digest in cad_entries {
        out.cad.update(&digest);
    }
    out.dossier.update(b"DE");
    hash_len(&mut out.dossier, dossier_entries.len());
    for digest in dossier_entries {
        out.dossier.update(&digest);
    }
}

fn hash_defaults(fields: &[Field], out: &mut Streams) {
    let mut geo_fields: Vec<(&str, &Field)> = Vec::new();
    let mut cad_h = Hasher::new();
    let mut dos_h = Hasher::new();
    let mut has_cad = false;
    let mut has_dos = false;

    for field in fields {
        if !field_is_pure_domain(field, FieldRole::Set) {
            geo_fields.push((field.name.text.as_str(), field));
        }
        collect_field_extras(field, &mut cad_h, &mut has_cad, &mut dos_h, &mut has_dos);
    }

    geo_fields.sort_by(|a, b| a.0.cmp(b.0));
    out.geo.update(b"DF");
    hash_len(&mut out.geo, geo_fields.len());
    for (_, field) in geo_fields {
        hash_field_geo_only(field, FieldRole::Set, &mut out.geo);
    }
    if has_cad {
        out.cad.update(b"DF");
        out.cad.update(cad_h.finalize().as_bytes());
    }
    if has_dos {
        out.dossier.update(b"DF");
        out.dossier.update(dos_h.finalize().as_bytes());
    }
}

fn hash_member_geo_only(member: &Member, h: &mut Hasher) -> bool {
    match member {
        Member::In(input) => {
            h.update(b"I");
            hash_input_geo(h, input);
            true
        }
        Member::Let(field) => {
            h.update(b"L");
            hash_field_geo_only(field, FieldRole::Binding, h);
            true
        }
        Member::Seal(field) => {
            h.update(b"K");
            hash_field_geo_only(field, FieldRole::Binding, h);
            true
        }
        Member::Set(field) => {
            if field_is_pure_domain(field, FieldRole::Set) {
                return false;
            }
            h.update(b"S");
            hash_field_geo_only(field, FieldRole::Set, h);
            true
        }
        Member::Join(join) => {
            h.update(b"J");
            hash_join_geo(h, join);
            true
        }
        Member::Check { label, test, say } => {
            h.update(b"C");
            hash_opt_str(h, label.as_ref().map(|n| n.text.as_str()));
            hash_expr_geo(h, test);
            hash_opt_str(h, say.as_deref());
            true
        }
        Member::When { cond, members, .. } => {
            let mut inner: Vec<[u8; 32]> = members.iter().filter_map(member_geo_digest).collect();
            if inner.is_empty() {
                return false;
            }
            inner.sort_unstable();
            h.update(b"W");
            hash_expr_geo(h, cond);
            hash_len(h, inner.len());
            for d in inner {
                h.update(&d);
            }
            true
        }
    }
}

fn collect_member_extras(
    member: &Member,
    cad_h: &mut Hasher,
    has_cad: &mut bool,
    dos_h: &mut Hasher,
    has_dos: &mut bool,
) {
    match member {
        Member::Set(field) => {
            collect_field_extras(field, cad_h, has_cad, dos_h, has_dos);
        }
        Member::Let(field) | Member::Seal(field) => {
            collect_expr_extras(&field.value, cad_h, has_cad, dos_h, has_dos);
        }
        Member::In(input) => {
            if let Some(expr) = &input.value {
                collect_expr_extras(expr, cad_h, has_cad, dos_h, has_dos);
            }
        }
        Member::Join(join) => {
            for field in &join.fields {
                collect_field_extras(field, cad_h, has_cad, dos_h, has_dos);
            }
            if let Some(expr) = &join.when {
                collect_expr_extras(expr, cad_h, has_cad, dos_h, has_dos);
            }
        }
        Member::Check { label, test, say } => {
            if label.is_some() || say.is_some() {
                *has_dos = true;
                dos_h.update(b"CK");
                hash_opt_str(dos_h, label.as_ref().map(|n| n.text.as_str()));
                hash_opt_str(dos_h, say.as_deref());
            }
            collect_expr_extras(test, cad_h, has_cad, dos_h, has_dos);
        }
        Member::When { cond, members, .. } => {
            let mut inner_cad = Hasher::new();
            let mut inner_has_cad = false;
            let mut inner_dos = Hasher::new();
            let mut inner_has_dos = false;
            for item in members {
                collect_member_extras(
                    item,
                    &mut inner_cad,
                    &mut inner_has_cad,
                    &mut inner_dos,
                    &mut inner_has_dos,
                );
            }
            if inner_has_cad {
                *has_cad = true;
                cad_h.update(b"WC");
                hash_expr_full(cad_h, cond);
                cad_h.update(inner_cad.finalize().as_bytes());
            }
            if inner_has_dos {
                *has_dos = true;
                dos_h.update(b"WD");
                hash_expr_full(dos_h, cond);
                dos_h.update(inner_dos.finalize().as_bytes());
            }
        }
    }
}

pub(super) fn collect_field_extras(
    field: &Field,
    cad_h: &mut Hasher,
    has_cad: &mut bool,
    dos_h: &mut Hasher,
    has_dos: &mut bool,
) {
    match field.name.text.as_str() {
        "cad" => {
            *has_cad = true;
            cad_h.update(b"CAD");
            hash_expr_full(cad_h, &field.value);
            hash_origin(cad_h, field.origin.as_ref());
            collect_cad_report_extras(&field.value, dos_h, has_dos);
        }
        "dossier" => {
            *has_dos = true;
            dos_h.update(b"DOS");
            hash_expr_full(dos_h, &field.value);
            hash_origin(dos_h, field.origin.as_ref());
        }
        "about" => {
            *has_dos = true;
            dos_h.update(b"ABT");
            hash_expr_full(dos_h, &field.value);
            hash_origin(dos_h, field.origin.as_ref());
            collect_expr_extras(&field.value, cad_h, has_cad, dos_h, has_dos);
        }
        _ => {
            collect_expr_extras(&field.value, cad_h, has_cad, dos_h, has_dos);
        }
    }
}

fn hash_field_split(field: &Field, role: FieldRole, out: &mut Streams) {
    if !field_is_pure_domain(field, role) {
        hash_field_geo_only(field, role, &mut out.geo);
    }
    let mut has_cad = false;
    let mut has_dos = false;
    collect_field_extras(
        field,
        &mut out.cad,
        &mut has_cad,
        &mut out.dossier,
        &mut has_dos,
    );
}

fn hash_expr_split(expr: &arc_syntax::Expr, out: &mut Streams) {
    hash_expr_geo(&mut out.geo, expr);
    let mut has_cad = false;
    let mut has_dos = false;
    collect_expr_extras(
        expr,
        &mut out.cad,
        &mut has_cad,
        &mut out.dossier,
        &mut has_dos,
    );
}

fn hash_input_geo(h: &mut Hasher, input: &Input) {
    hash_str(h, &input.name.text);
    hash_opt_str(h, input.kind.as_ref().map(|k| k.text.as_str()));
    match &input.value {
        Some(expr) => {
            h.update(&[1u8]);
            hash_expr_geo(h, expr);
        }
        None => {
            h.update(&[0u8]);
        }
    }
    hash_origin(h, input.origin.as_ref());
}

fn hash_join_geo(h: &mut Hasher, join: &Join) {
    hash_len(h, join.chain.len());
    for path in &join.chain {
        hash_path(h, path);
    }
    match &join.host {
        Some((place, path)) => {
            let tag = match place {
                arc_syntax::Place::On => 1u8,
                arc_syntax::Place::In => 2u8,
                arc_syntax::Place::Through => 3u8,
            };
            h.update(&[tag]);
            hash_path(h, path);
        }
        None => {
            h.update(&[0u8]);
        }
    }
    hash_len(h, join.also.len());
    for path in &join.also {
        hash_path(h, path);
    }
    let mut fields: Vec<(&str, &Field)> = join
        .fields
        .iter()
        .filter(|f| !field_is_pure_domain(f, FieldRole::Set))
        .map(|f| (f.name.text.as_str(), f))
        .collect();
    fields.sort_by(|a, b| a.0.cmp(b.0));
    hash_len(h, fields.len());
    for (_, field) in fields {
        hash_field_geo_only(field, FieldRole::Set, h);
    }
    hash_expr_opt_geo(h, join.when.as_ref());
}

#[cfg(test)]
#[path = "domain.test.rs"]
mod tests;
