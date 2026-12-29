use std::fmt::Write as _;

use arc_compiler::provenance::parse_norm_ref;
use arc_compiler::syntax::{
    Item, ItemKind, Origin, OriginKind, OriginTarget, PartMember, Stmt, parse,
};
use arc_sys::fs::Fs;

use crate::args::GlobalOpts;
use crate::error::DriveError;
use crate::files::{collect_arcl_files, read_utf8};
use crate::render::{CliOutput, OutputFormat, json_escape};

#[derive(Clone, Copy, Debug)]
pub struct ShowOpts {
    pub sig: bool,
    pub ports: bool,
    pub provenance: bool,
    pub callers: bool,
    pub docs: bool,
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
}

pub(crate) fn collect_part_info(
    part: &str,
    members: &[PartMember],
    ports: &mut Vec<String>,
    assumptions: &mut Vec<String>,
) {
    for m in members {
        match m {
            PartMember::Attributed { member, .. } => {
                collect_part_info(part, std::slice::from_ref(member.as_ref()), ports, assumptions);
            }
            PartMember::Port { name, path, .. } => {
                ports.push(format!("{part}.{name}:{}", path.segments.join(".")));
            }
            PartMember::Let { name, origin: Some(o), .. }
            | PartMember::Assign { name, origin: Some(o), .. }
                if o.kind == OriginKind::Assumed =>
            {
                assumptions.push(format!("{part}.{name}"));
            }
            PartMember::Invariant { origin: Some(o), .. } if o.kind == OriginKind::Assumed => {
                assumptions.push(format!("{part}.invariant"));
            }
            PartMember::Case { members: sub, .. } | PartMember::Sweep { members: sub, .. } => {
                collect_part_info(part, sub, ports, assumptions);
            }
            PartMember::If { then_members, else_members, .. } => {
                collect_part_info(part, then_members, ports, assumptions);
                collect_part_info(part, else_members, ports, assumptions);
            }
            _ => {}
        }
    }
}

fn push_origin(label: &str, origin: &Origin, prov: &mut Vec<String>, norm_refs: &mut usize) {
    let tag = match origin.kind {
        OriginKind::Given => "given",
        OriginKind::Measured => "measured",
        OriginKind::Assumed => "assumed",
        OriginKind::Per => "per",
    };
    prov.push(format!("{label}: {tag}"));
    if origin.kind == OriginKind::Per {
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
            PartMember::Let { name, origin: Some(o), .. }
            | PartMember::Assign { name, origin: Some(o), .. } => {
                push_origin(name, o, &mut info.provenance, &mut info.norm_refs);
            }
            PartMember::Invariant { origin: Some(o), .. } => {
                push_origin("invariant", o, &mut info.provenance, &mut info.norm_refs);
            }
            PartMember::Case { members: sub, .. } | PartMember::Sweep { members: sub, .. } => {
                collect_part_show(part, sub, info);
            }
            PartMember::If { then_members, else_members, .. } => {
                collect_part_show(part, then_members, info);
                collect_part_show(part, else_members, info);
            }
            _ => {}
        }
    }
}

fn inspect_item(item: &Item, symbol: &str) -> Option<SymbolInfo> {
    let mut info = match &item.kind {
        ItemKind::Unit(u) if u.name == symbol => Some(SymbolInfo {
            kind: "unit",
            name: u.name.clone(),
            sig_line: "unit definition".to_owned(),
            ..SymbolInfo::default()
        }),
        ItemKind::Part(p) if p.name == symbol => {
            let mut info = SymbolInfo {
                kind: "part",
                name: p.name.clone(),
                params: p.params.iter().map(|x| x.name.clone()).collect(),
                ..SymbolInfo::default()
            };
            info.sig_line = format!("params: ({})", info.params.join(", "));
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
                params: f.params.iter().map(|x| x.name.clone()).collect(),
                ..SymbolInfo::default()
            };
            info.sig_line = format!("params: ({})", info.params.join(", "));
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
        ItemKind::Invariant(inv) if inv.name == symbol => {
            let mut info = SymbolInfo {
                kind: "invariant",
                name: inv.name.clone(),
                params: inv.params.iter().map(|x| x.name.clone()).collect(),
                ..SymbolInfo::default()
            };
            info.sig_line = format!("params: ({})", info.params.join(", "));
            for prm in &inv.params {
                if let Some(o) = &prm.origin {
                    push_origin(&prm.name, o, &mut info.provenance, &mut info.norm_refs);
                }
            }
            if let Some(o) = &inv.origin {
                push_origin(&inv.name, o, &mut info.provenance, &mut info.norm_refs);
            }
            Some(info)
        }
        ItemKind::Prop(p) if p.name == symbol => {
            let mut info = SymbolInfo {
                kind: "prop",
                name: p.name.clone(),
                params: p.params.iter().map(|x| x.name.clone()).collect(),
                ..SymbolInfo::default()
            };
            info.sig_line = format!("params: ({})", info.params.join(", "));
            if let Some(o) = &p.origin {
                push_origin(&p.name, o, &mut info.provenance, &mut info.norm_refs);
            }
            Some(info)
        }
        ItemKind::Spec(s) if s.name == symbol => {
            let mut info = SymbolInfo {
                kind: "spec",
                name: s.name.clone(),
                sig_line: format!("{} invariant(s)", s.invariants.len()),
                ..SymbolInfo::default()
            };
            if let Some(o) = &s.header_origin {
                push_origin(&s.name, o, &mut info.provenance, &mut info.norm_refs);
            }
            if let Some(o) = &s.origin {
                push_origin(&s.name, o, &mut info.provenance, &mut info.norm_refs);
            }
            for inv in &s.invariants {
                if let Some(o) = &inv.origin {
                    push_origin("invariant", o, &mut info.provenance, &mut info.norm_refs);
                }
            }
            Some(info)
        }
        ItemKind::Test(t) if t.name == symbol => {
            let mut info = SymbolInfo {
                kind: "test",
                name: t.name.clone(),
                params: t.params.iter().map(|x| x.name.clone()).collect(),
                ..SymbolInfo::default()
            };
            info.sig_line = format!("params: ({}), {} stmt(s)", info.params.join(", "), t.body.len());
            for prm in &t.params {
                if let Some(o) = &prm.origin {
                    push_origin(&prm.name, o, &mut info.provenance, &mut info.norm_refs);
                }
            }
            for stmt in &t.body {
                match stmt {
                    Stmt::Let { name, origin: Some(o), .. } => {
                        push_origin(name, o, &mut info.provenance, &mut info.norm_refs);
                    }
                    Stmt::Invariant { origin: Some(o), .. } => {
                        push_origin("invariant", o, &mut info.provenance, &mut info.norm_refs);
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

pub fn cmd_show(
    fs: &dyn Fs,
    symbol: &str,
    path: Option<&str>,
    opts: ShowOpts,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    if let Some(file) = path {
        let lower = file.to_ascii_lowercase();
        if lower.ends_with(".dxf") || lower.ends_with(".dwg") {
            return show_cad_sheet(fs, symbol, file, global);
        }
    }
    let ShowOpts { sig, ports, provenance, callers, docs } = opts;
    let inputs = path.map_or_else(Vec::new, |p| vec![p.to_owned()]);
    let files = collect_arcl_files(fs, &inputs)?;
    let show_all = !sig && !ports && !provenance && !callers && !docs;

    for file in &files {
        let source = read_utf8(fs, file)?;
        let parsed = parse(&source);
        for item in &parsed.file.items {
            if let Some(info) = inspect_item(item, symbol) {
                if global.format == OutputFormat::Json {
                    let ports_j: Vec<String> = info.ports.iter().map(|s| json_escape(s)).collect();
                    let prov_j: Vec<String> =
                        info.provenance.iter().map(|s| json_escape(s)).collect();
                    let docs_j: Vec<String> = info.docs.iter().map(|s| json_escape(s)).collect();
                    return Ok(CliOutput::ok(format!(
                        "{{\"ok\":true,\"symbol\":{},\"kind\":{},\"file\":{},\"params\":{},\"ports\":[{}],\"provenance\":[{}],\"docs\":[{}],\"norm_refs\":{}}}\n",
                        json_escape(&info.name),
                        json_escape(info.kind),
                        json_escape(file),
                        info.params.len(),
                        ports_j.join(","),
                        prov_j.join(","),
                        docs_j.join(","),
                        info.norm_refs,
                    )));
                }
                let mut out = format!("{} {} ({file})\n", info.kind, info.name);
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
