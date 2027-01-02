use std::fmt::Write as _;

use arc_compiler::provenance::parse_norm_ref;
use arc_compiler::syntax::{
    Item, ItemKind, Origin, OriginTarget, PartMember, Stmt, parse,
};
use arc_sys::fs::Fs;

use crate::args::GlobalOpts;
use crate::error::DriveError;
use crate::files::{collect_arcl_files, read_source_with_embedded};
use crate::lsp::fmt_param;
use crate::render::{CliOutput, OutputFormat, envelope_json, json_escape, revision_of, toon_kv};

#[derive(Clone, Copy, Debug)]
pub struct ShowOpts<'a> {
    pub sig: bool,
    pub ports: bool,
    pub provenance: bool,
    pub callers: bool,
    pub docs: bool,
    pub with: &'a [String],
    pub fields: Option<&'a str>,
}

#[derive(Default)]
struct SymbolInfo {
    kind: &'static str,
    name: String,
    params: Vec<String>,
    sig_line: String,
    ports: Vec<String>,
    provenance: Vec<String>,
    docs: Vec<String>,
    norm_refs: usize,
    has_solid: Option<bool>,
}

pub(crate) fn collect_part_info(part: &str, members: &[PartMember], ports: &mut Vec<String>) {
    for m in members {
        match m {
            PartMember::Attributed { member, .. } => {
                collect_part_info(part, std::slice::from_ref(member.as_ref()), ports);
            }
            PartMember::Port { name, path, .. } => {
                ports.push(format!("{part}.{name}:{}", path.segments.join(".")));
            }
            PartMember::If { then_members, else_members, .. } => {
                collect_part_info(part, then_members, ports);
                collect_part_info(part, else_members, ports);
            }
            _ => {}
        }
    }
}

fn push_origin(label: &str, origin: &Origin, prov: &mut Vec<String>, norm_refs: &mut usize) {
    prov.push(format!("{label}: per"));
    {
        match &origin.target {
            OriginTarget::Text(text) => {
                if parse_norm_ref(text).is_ok() {
                    *norm_refs = norm_refs.saturating_add(1);
                }
            }
            OriginTarget::MultiText(items) => {
                for text in items {
                    if parse_norm_ref(text).is_ok() {
                        *norm_refs = norm_refs.saturating_add(1);
                    }
                }
            }
            OriginTarget::Expr(_) => {
                *norm_refs = norm_refs.saturating_add(1);
            }
        }
    }
}

fn collect_part_show(part: &str, members: &[PartMember], info: &mut SymbolInfo) {
    for m in members {
        match m {
            PartMember::Attributed { member, .. } => {
                collect_part_show(part, std::slice::from_ref(member.as_ref()), info);
            }
            PartMember::Port { name, path, .. } => {
                info.ports.push(format!("{part}.{name}:{}", path.segments.join(".")));
            }
            PartMember::Let { name, origin: Some(o), .. } => {
                push_origin(name, o, &mut info.provenance, &mut info.norm_refs);
            }
            PartMember::Assign { name, origin, .. } => {
                if name == "body" {
                    info.has_solid = Some(true);
                }
                if let Some(o) = origin {
                    push_origin(name, o, &mut info.provenance, &mut info.norm_refs);
                }
            }
            PartMember::Join { .. } => {
                info.has_solid = Some(true);
            }
            PartMember::Require { origin: Some(o), .. } => {
                push_origin("require", o, &mut info.provenance, &mut info.norm_refs);
            }
            PartMember::If { then_members, else_members, .. } => {
                collect_part_show(part, then_members, info);
                collect_part_show(part, else_members, info);
            }
            _ => {}
        }
    }
}

fn inputs_told(inputs: &[String]) -> String {
    if inputs.is_empty() {
        return "no inputs".to_owned();
    }
    let lines: Vec<String> = inputs.iter().map(|one| format!("\n    {one}")).collect();
    format!("inputs:{}", lines.concat())
}

fn inspect_item(item: &Item, symbol: &str) -> Option<SymbolInfo> {
    let mut info = match &item.kind {
        ItemKind::Part(p) if p.name == symbol => {
            let mut info = SymbolInfo {
                kind: "part",
                name: p.name.clone(),
                params: p.params.iter().map(fmt_param).collect(),
                has_solid: Some(false),
                ..SymbolInfo::default()
            };
            info.sig_line = inputs_told(&info.params);
            if let Some(o) = &p.origin {
                push_origin(&p.name, o, &mut info.provenance, &mut info.norm_refs);
            }
            for prm in &p.params {
                if let Some(o) = &prm.origin {
                    push_origin(&prm.name, o, &mut info.provenance, &mut info.norm_refs);
                }
            }
            collect_part_show(&p.name, &p.members, &mut info);
            Some(info)
        }
        ItemKind::Port(pd) if pd.name == symbol => {
            let fields: Vec<String> = pd.fields.iter().map(|f| f.name.clone()).collect();
            Some(SymbolInfo {
                kind: "port",
                name: pd.name.clone(),
                sig_line: format!("fields: {{{}}}", fields.join(", ")),
                ports: fields,
                ..SymbolInfo::default()
            })
        }
        ItemKind::Fn(f) if f.name == symbol => {
            let mut info = SymbolInfo {
                kind: "fn",
                name: f.name.clone(),
                params: f.params.iter().map(fmt_param).collect(),
                ..SymbolInfo::default()
            };
            info.sig_line = inputs_told(&info.params);
            if let Some(o) = &f.origin {
                push_origin(&f.name, o, &mut info.provenance, &mut info.norm_refs);
            }
            for prm in &f.params {
                if let Some(o) = &prm.origin {
                    push_origin(&prm.name, o, &mut info.provenance, &mut info.norm_refs);
                }
            }
            Some(info)
        }
        ItemKind::Type(t) if t.name == symbol => Some(SymbolInfo {
            kind: "type",
            name: t.name.clone(),
            sig_line: if t.refinement.is_some() {
                "refined type".to_owned()
            } else {
                "type alias".to_owned()
            },
            ..SymbolInfo::default()
        }),
        ItemKind::Enum(e) if e.name == symbol => Some(SymbolInfo {
            kind: "enum",
            name: e.name.clone(),
            sig_line: format!("variants: {{{}}}", e.variants.join(", ")),
            ..SymbolInfo::default()
        }),
        ItemKind::Trait(t) if t.name == symbol => Some(SymbolInfo {
            kind: "trait",
            name: t.name.clone(),
            sig_line: format!("{} member(s)", t.fields.len()),
            ..SymbolInfo::default()
        }),
        ItemKind::Layer(l) if l.name == symbol => Some(SymbolInfo {
            kind: "layer",
            name: l.name.clone(),
            sig_line: format!(
                "trait: {}, {} binding(s)",
                l.trait_path.segments.join("."),
                l.bindings.len()
            ),
            ..SymbolInfo::default()
        }),
        ItemKind::Test(t) if t.name == symbol => {
            let mut info = SymbolInfo {
                kind: "test",
                name: t.name.clone(),
                params: t.params.iter().map(|x| x.name.clone()).collect(),
                ..SymbolInfo::default()
            };
            info.sig_line = format!("params: ({}), {} stmt(s)", info.params.join(", "), t.body.len());
            if let Some(o) = &t.origin {
                push_origin(&t.name, o, &mut info.provenance, &mut info.norm_refs);
            }
            for stmt in &t.body {
                match stmt {
                    Stmt::Let { name, origin: Some(o), .. } => {
                        push_origin(name, o, &mut info.provenance, &mut info.norm_refs);
                    }
                    Stmt::Require { origin: Some(o), .. } => {
                        push_origin("require", o, &mut info.provenance, &mut info.norm_refs);
                    }
                    _ => {}
                }
            }
            Some(info)
        }
        _ => None,
    }?;
    info.docs.clone_from(&item.docs);
    Some(info)
}

fn count_ident_refs(source: &str, symbol: &str) -> usize {
    if symbol.is_empty() {
        return 0;
    }
    let is_ident_char = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let sym_is_ident = symbol.chars().all(is_ident_char);
    if !sym_is_ident {
        return source.matches(symbol).count().saturating_sub(1);
    }
    let mut hits = 0_usize;
    let mut offset = 0_usize;
    while let Some(pos) = source.get(offset..).and_then(|s| s.find(symbol)) {
        let abs = offset.saturating_add(pos);
        let end = abs.saturating_add(symbol.len());
        let before_ok = source
            .get(..abs)
            .and_then(|s| s.chars().next_back())
            .is_none_or(|c| !is_ident_char(c));
        let after_ok = source
            .get(end..)
            .and_then(|s| s.chars().next())
            .is_none_or(|c| !is_ident_char(c));
        if before_ok && after_ok {
            hits = hits.saturating_add(1);
        }
        offset = end;
    }
    hits.saturating_sub(1)
}

fn show_cad_sheet(
    fs: &dyn Fs,
    symbol: &str,
    file: &str,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let bytes = crate::files::read_bytes(fs, file)?;
    let prov = arc_paper::codec::read_provenance_bytes(&bytes)?;
    let want_all = symbol == "*" || symbol.eq_ignore_ascii_case("parts");
    let matched: Vec<_> = prov
        .parts
        .iter()
        .filter(|p| want_all || p.part == symbol || p.part.ends_with(&format!(".{symbol}")))
        .collect();
    if global.format == OutputFormat::Json {
        let items: Vec<String> = matched
            .iter()
            .map(|p| {
                let kinds_j: Vec<String> = p
                    .kinds
                    .iter()
                    .map(|(k, c)| format!("{}:{c}", json_escape(k)))
                    .collect();
                format!(
                    "{{\"part\":{},\"view_index\":{},\"entities\":{},\"kinds\":{{{}}}}}",
                    json_escape(&p.part),
                    p.view_index,
                    p.entity_count,
                    kinds_j.join(","),
                )
            })
            .collect();
        return Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"file\":{},\"symbol\":{},\"units\":{},\"parts\":[{}]}}\n",
            json_escape(file),
            json_escape(symbol),
            json_escape(&prov.units),
            items.join(","),
        )));
    }
    let mut out = format!(
        "{file}: {} part picture(s) matching `{symbol}` (units={})\n",
        matched.len(),
        prov.units
    );
    for p in matched {
        let kinds = p
            .kinds
            .iter()
            .map(|(k, c)| format!("{k} {c}"))
            .collect::<Vec<_>>()
            .join(", ");
        let _w = writeln!(
            &mut out,
            "  {} #{}: {} line(s) ({kinds})",
            p.part, p.view_index, p.entity_count
        );
    }
    Ok(CliOutput::ok(out))
}

fn std_import_hint(file: &str, symbol: &str) -> Option<String> {
    let mod_path = file.strip_suffix(".arcl")?;
    if !mod_path.starts_with("std/") {
        return None;
    }
    Some(format!("use {}.{{{symbol}}}", mod_path.replace('/', ".")))
}

fn is_shape_primitive(file: &str) -> bool {
    file == "std/mcad/shape.arcl"
}

pub fn cmd_show(
    fs: &dyn Fs,
    symbol: &str,
    path: Option<&str>,
    opts: ShowOpts<'_>,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    if let Some(file) = path {
        let lower = file.to_ascii_lowercase();
        if lower.ends_with(".dxf") || lower.ends_with(".dwg") {
            return show_cad_sheet(fs, symbol, file, global);
        }
        if crate::cmd::asset::is_asset_path(file) {
            return crate::cmd::asset::cmd_show_asset(fs, file, global);
        }
    }
    let ShowOpts { sig, ports, provenance, callers, docs, with: _, fields: _ } = opts;
    let inputs = path.map_or_else(Vec::new, |p| vec![p.to_owned()]);
    let mut files = collect_arcl_files(fs, &inputs)?;
    if path.is_none() {
        files.extend(arc_std::home(symbol).map(|home| format!("{}.arcl", home.replace('.', "/"))));
    }
    let show_all = !sig && !ports && !provenance && !callers && !docs;

    for file in &files {
        let Some(source) = read_source_with_embedded(fs, file) else {
            continue;
        };
        let parsed = parse(&source);
        for item in &parsed.file.items {
            if let Some(info) = inspect_item(item, symbol) {
                let import_hint = std_import_hint(file, &info.name);
                let solid_state = info
                    .has_solid
                    .map(|has| has || is_shape_primitive(file));
                let revision = revision_of(source.as_bytes());
                if global.format == OutputFormat::Json {
                    let inputs_j: Vec<String> = info.params.iter().map(|s| json_escape(s)).collect();
                    let ports_j: Vec<String> = info.ports.iter().map(|s| json_escape(s)).collect();
                    let prov_j: Vec<String> =
                        info.provenance.iter().map(|s| json_escape(s)).collect();
                    let docs_j: Vec<String> = info.docs.iter().map(|s| json_escape(s)).collect();
                    let geometry_j = match solid_state {
                        Some(true) => "\"solid\"",
                        Some(false) => "\"calc-only\"",
                        None => "null",
                    };
                    let import_j = import_hint
                        .as_deref()
                        .map_or_else(|| "null".to_owned(), json_escape);
                    let body = format!(
                        "{{\"symbol\":{},\"kind\":{},\"file\":{},\"import\":{},\"geometry\":{geometry_j},\"inputs\":[{}],\"ports\":[{}],\"provenance\":[{}],\"docs\":[{}],\"norm_refs\":{}}}",
                        json_escape(&info.name),
                        json_escape(info.kind),
                        json_escape(file),
                        import_j,
                        inputs_j.join(","),
                        ports_j.join(","),
                        prov_j.join(","),
                        docs_j.join(","),
                        info.norm_refs,
                    );
                    let extra = format!(
                        "\"symbol\":{},\"kind\":{},\"file\":{},\"import\":{},\"geometry\":{geometry_j},\"inputs\":[{}],\"ports\":[{}],\"provenance\":[{}],\"docs\":[{}],\"norm_refs\":{}",
                        json_escape(&info.name),
                        json_escape(info.kind),
                        json_escape(file),
                        import_j,
                        inputs_j.join(","),
                        ports_j.join(","),
                        prov_j.join(","),
                        docs_j.join(","),
                        info.norm_refs,
                    );
                    return Ok(CliOutput::ok(envelope_json(
                        true,
                        "show",
                        Some(&revision),
                        &body,
                        &[],
                        &[],
                        &extra,
                    )));
                }
                if global.format == OutputFormat::Toon {
                    return Ok(CliOutput::ok(toon_kv(&[
                        ("verb", "show".to_owned()),
                        ("symbol", info.name.clone()),
                        ("kind", info.kind.to_owned()),
                        ("file", file.clone()),
                        ("revision", revision),
                        ("norm_refs", info.norm_refs.to_string()),
                    ])));
                }
                let mut out = format!("{} {} ({file})\n", info.kind, info.name);
                if show_all
                    && let Some(hint) = import_hint
                {
                    let _w = writeln!(&mut out, "  import: {hint}");
                }
                if show_all
                    && let Some(is_solid) = solid_state
                {
                    let label = if is_solid { "solid" } else { "calc-only" };
                    let _w = writeln!(&mut out, "  geometry: {label}");
                }
                if show_all || sig {
                    let _w = writeln!(&mut out, "  {}", info.sig_line);
                }
                if (show_all || docs) && !info.docs.is_empty() {
                    let _w = writeln!(&mut out, "  docs: {}", info.docs.join(" "));
                }
                if (show_all || ports) && !info.ports.is_empty() {
                    let _w = writeln!(&mut out, "  ports: {}", info.ports.join(", "));
                }
                if (show_all || provenance) && !info.provenance.is_empty() {
                    let _w = writeln!(&mut out, "  provenance: {}", info.provenance.join(", "));
                }
                if show_all || callers {
                    let hits = count_ident_refs(&source, symbol);
                    let _w = writeln!(&mut out, "  references in file: {hits}");
                }
                return Ok(CliOutput::ok(out));
            }
        }
    }

    let where_desc = path.unwrap_or(".");
    Err(DriveError::MissingFile(format!(
        "symbol `{symbol}` not found in `{where_desc}`"
    )))
}
