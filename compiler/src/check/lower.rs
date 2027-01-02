use crate::air::{
    BodyInstance, Digest, EffectNeed, EffectProvide, ExportedSymbol, GrantSet, PackageInterface,
    PortSignature, SectionCodec, SectionKind, SectionPayload, SemVer, encode_unit,
};
use crate::eval::{EvalConfig, extract_solid_scene};
use crate::provenance::{PROVENANCE_SCHEMA_VERSION, encode_provenance};
use crate::syntax::{File, ItemKind, PartDecl, format_file, parse};

use crate::check::error::CheckError;
use crate::check::layers::check_layers;
use crate::check::hir::{CheckedUnit, CompiledUnit, SpanRecord, units_to_air_dims};
use crate::check::resolve::resolve_files;
use crate::check::typeck::check_resolved;

const SPANS_SCHEMA_VERSION: u16 = 1;
const IDENTITY_XFORM: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0,
    0.0, 1.0, 0.0, 0.0,
    0.0, 0.0, 1.0, 0.0,
    0.0, 0.0, 0.0, 1.0,
];

fn layer_digest(package: &str, service: &str, layer: &str) -> Digest {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"arc.layer.0.1.0");
    hasher.update(package.as_bytes());
    hasher.update(b"::");
    hasher.update(service.as_bytes());
    hasher.update(b"::");
    hasher.update(layer.as_bytes());
    Digest::from_hash(hasher.finalize())
}

fn encode_spans_section(spans: &[SpanRecord]) -> Result<Vec<u8>, CheckError> {
    let count = u32::try_from(spans.len()).map_err(|err| CheckError::Air {
        detail: format!("span count overflow: {err}"),
    })?;
    let mut buf = Vec::new();
    buf.extend_from_slice(&count.to_le_bytes());
    for rec in spans {
        let fb = rec.file.as_bytes();
        let sb = rec.symbol.as_bytes();
        let flen = u32::try_from(fb.len()).map_err(|err| CheckError::Air {
            detail: format!("span file length overflow: {err}"),
        })?;
        let slen = u32::try_from(sb.len()).map_err(|err| CheckError::Air {
            detail: format!("span symbol length overflow: {err}"),
        })?;
        buf.extend_from_slice(&flen.to_le_bytes());
        buf.extend_from_slice(fb);
        buf.extend_from_slice(&slen.to_le_bytes());
        buf.extend_from_slice(sb);
        buf.extend_from_slice(&rec.span.start.to_le_bytes());
        buf.extend_from_slice(&rec.span.end.to_le_bytes());
    }
    Ok(buf)
}

fn parse_sources(sources: &[(&str, &str)]) -> Result<Vec<(String, File)>, CheckError> {
    let mut parsed_files = Vec::with_capacity(sources.len());
    for &(file_name, src) in sources {
        let output = parse(src);
        if let Some(first_err) = output.errors.first() {
            return Err(CheckError::Parse {
                file: file_name.to_owned(),
                message: first_err.message.clone(),
                span: first_err.span,
            });
        }
        parsed_files.push((file_name.to_owned(), output.file));
    }
    check_layers(sources)?;
    Ok(parsed_files)
}

fn canonical_part_digest(file: &File, decl: &PartDecl) -> Digest {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"arc.air.part.body.0.1.0");
    let stripped: Vec<_> = file
        .items
        .iter()
        .filter(|item| matches!(&item.kind, ItemKind::Part(p) if p.name == decl.name))
        .map(|item| {
            let mut clean = item.clone();
            clean.docs.clear();
            clean
        })
        .collect();
    let single = File {
        module_docs: Vec::new(),
        items: stripped,
        span: file.span,
    };
    let text = format_file(&single);
    hasher.update(&(u64::try_from(text.len()).unwrap_or(u64::MAX)).to_le_bytes());
    hasher.update(text.as_bytes());
    Digest::from_hash(hasher.finalize())
}

fn collect_body_instances(parsed_files: &[(String, File)]) -> Vec<BodyInstance> {
    let cfg = EvalConfig {
        fail_on_invariant: false,
        ..EvalConfig::default()
    };
    let mut out = Vec::new();
    for (file_name, file) in parsed_files {
        for item in &file.items {
            let ItemKind::Part(decl) = &item.kind else {
                continue;
            };
            let part_digest = canonical_part_digest(file, decl);
            out.push(BodyInstance {
                name: format!("{file_name}::{}::part", decl.name),
                body_digest: part_digest,
                transform: IDENTITY_XFORM,
            });
            if let Ok(scene) = extract_solid_scene(file, &decl.name, &[], &cfg) {
                for body in scene.bodies {
                    let mut hasher = blake3::Hasher::new();
                    hasher.update(b"arc.air.solid.body.0.1.0");
                    hasher.update(body.op_kind.as_str().as_bytes());
                    if let Some(ref mat) = body.material {
                        hasher.update(b"\x01");
                        hasher.update(mat.as_bytes());
                    }
                    if let Some(ref fin) = body.finish {
                        hasher.update(b"\x02");
                        hasher.update(fin.as_bytes());
                    }
                    for (k, v) in &body.params {
                        let dbg = format!("{v:?}");
                        hasher.update(b"\x03");
                        hasher.update(k.as_bytes());
                        hasher.update(b"=");
                        hasher.update(dbg.as_bytes());
                    }
                    out.push(BodyInstance {
                        name: format!("{file_name}::{}::{}", decl.name, body.name),
                        body_digest: Digest::from_hash(hasher.finalize()),
                        transform: IDENTITY_XFORM,
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.body_digest.cmp(&b.body_digest)));
    out
}

pub fn check_unit(
    package_name: &str,
    version: SemVer,
    sources: &[(&str, &str)],
) -> Result<CheckedUnit, CheckError> {
    let parsed_files = parse_sources(sources)?;
    let table = resolve_files(&parsed_files)?;
    check_resolved(package_name, version, &table)
}

pub fn compile_unit(
    package_name: &str,
    version: SemVer,
    sources: &[(&str, &str)],
) -> Result<CompiledUnit, CheckError> {
    let parsed_files = parse_sources(sources)?;
    let table = resolve_files(&parsed_files)?;
    let checked = check_resolved(package_name, version, &table)?;
    let body_instances = collect_body_instances(&parsed_files);

    let exports: Vec<ExportedSymbol> = checked
        .symbols
        .iter()
        .filter(|s| s.is_pub)
        .map(|s| ExportedSymbol {
            name: s.name.clone(),
            kind: s.kind,
            dims: units_to_air_dims(s.dims),
            tolerance: None,
            envelope_mm: None,
        })
        .collect();

    let ports: Vec<PortSignature> = checked
        .ports
        .values()
        .map(|p| PortSignature {
            name: p.name.clone(),
            domain: p.domain,
            direction: p.direction,
            effort_dims: units_to_air_dims(p.effort_dims),
            flow_dims: units_to_air_dims(p.flow_dims),
            tolerance: None,
            required: p.required,
            topo_id: p.topo_id,
        })
        .collect();

    let needs: Vec<EffectNeed> = checked
        .needs
        .iter()
        .map(|s| EffectNeed {
            service: s.clone(),
            constraint: None,
        })
        .collect();

    let provides: Vec<EffectProvide> = checked
        .provides
        .iter()
        .map(|(service, layer)| EffectProvide {
            service: service.clone(),
            layer: layer.clone(),
            digest: layer_digest(package_name, service, layer),
        })
        .collect();

    let interface = PackageInterface {
        package: package_name.to_owned(),
        version,
        is_standard_truth: false,
        exports,
        ports,
        dep_seals: Vec::new(),
        needs,
        provides,
        grants: GrantSet::NONE,
        body_instances,
    };

    let prov_bytes = encode_provenance(&checked.provenance).map_err(|err| CheckError::Air {
        detail: err.to_string(),
    })?;
    let spans_bytes = encode_spans_section(&checked.spans)?;

    let extra_sections = vec![
        SectionPayload {
            kind: SectionKind::Provenance,
            schema_ver: PROVENANCE_SCHEMA_VERSION,
            codec: SectionCodec::Raw,
            data: prov_bytes,
        },
        SectionPayload {
            kind: SectionKind::Spans,
            schema_ver: SPANS_SCHEMA_VERSION,
            codec: SectionCodec::Raw,
            data: spans_bytes,
        },
    ];

    let packet = encode_unit(&interface, extra_sections).map_err(|err| CheckError::Air {
        detail: err.to_string(),
    })?;
    let seal_id = packet.header.seal_id;
    let body_id = packet.header.body_id;
    let file_digest = packet.header.file_digest;

    Ok(CompiledUnit {
        checked,
        packet,
        seal_id,
        body_id,
        file_digest,
    })
}
