use arc_kernel::mesh::{validate_watertight, TriMesh};
use arc_machine::Machine;
use arc_sys::format::{Carries, File, Format, Found, Made, Work, unmarked};

use crate::mcad::error::StepError;
use crate::mcad::glb::container::encode_glb_to_gltf_embedded;
use crate::mcad::glb::read::read_gltf;
use crate::mcad::iges::look::look_iges;
use crate::mcad::mesh_io::obj::encode_obj;
use crate::mcad::mesh_io::scan::{emit_ply_ascii, lift_ply_ascii, parse_xyz};
use crate::mcad::mesh_io::solids::{
    emit_step_solids, encode_glb_solids, encode_stl_solids, joined, NamedSkin,
};
use crate::mcad::mesh_io::threemf::parse_3mf_model;
use crate::mcad::num::parse_finite_f64;
use crate::mcad::step::lift::{lift_step, look_step};
use crate::mcad::step::read::read_step as read_step_brep;
use crate::mcad::usd::{encode_usda_solids, looks_usda, looks_usdc, read_usd};

pub const FORMATS: [Format; 11] = [STEP, STL, OBJ, PLY, GLB, GLTF, USDA, USDC, IGES, THREEMF, XYZ];

const STEP: Format = Format {
    name: "step",
    endings: &["step", "stp", "p21"],
    settings: &[],
    carries: Carries::Solid,
    without: "materials and tolerances",
    known: |bytes| text(bytes).is_ok_and(|text| text.trim_start().starts_with("ISO-10303-21;")),
    write: Some(|work| made(work, "step", |name, parts| Ok(emit_step_solids(name, parts)?))),
    read: Some(read_step),
};

const STL: Format = Format {
    name: "stl",
    endings: &["stl"],
    settings: &[],
    carries: Carries::Mesh,
    without: "part names, materials and units",
    known: unmarked,
    write: Some(|work| made(work, "stl", |name, parts| Ok(encode_stl_solids(name, parts)?))),
    read: None,
};

const OBJ: Format = Format {
    name: "obj",
    endings: &["obj"],
    settings: &[],
    carries: Carries::Mesh,
    without: "part names, materials and units",
    known: unmarked,
    write: Some(|work| made(work, "obj", |name, parts| Ok(encode_obj(name, &joined(parts)?)?.into_bytes()))),
    read: None,
};

const PLY: Format = Format {
    name: "ply",
    endings: &["ply"],
    settings: &[],
    carries: Carries::Mesh,
    without: "part names, materials and units",
    known: |bytes| bytes.starts_with(b"ply\n") || bytes.starts_with(b"ply\r\n"),
    write: Some(|work| made(work, "ply", |_, parts| Ok(emit_ply_ascii(&joined(parts)?)?.into_bytes()))),
    read: Some(read_ply),
};

const GLB: Format = Format {
    name: "glb",
    endings: &["glb"],
    settings: &[],
    carries: Carries::Mesh,
    without: "exact curves and tolerances",
    known: |bytes| bytes.starts_with(b"glTF"),
    write: Some(write_glb),
    read: Some(read_gltf_format),
};

const GLTF: Format = Format {
    name: "gltf",
    endings: &["gltf"],
    settings: &[],
    carries: Carries::Mesh,
    without: "exact curves and tolerances",
    known: looks_gltf,
    write: Some(write_gltf),
    read: Some(read_gltf_format),
};

const USDA: Format = Format {
    name: "usda",
    endings: &["usda", "usd"],
    settings: &[],
    carries: Carries::Mesh,
    without: "exact curves and tolerances",
    known: looks_usda,
    write: Some(write_usda),
    read: Some(read_usd_format),
};

const USDC: Format = Format {
    name: "usdc",
    endings: &["usdc"],
    settings: &[],
    carries: Carries::Mesh,
    without: "exact curves and tolerances",
    known: looks_usdc,
    write: None,
    read: Some(read_usd_format),
};

const IGES: Format = Format {
    name: "iges",
    endings: &["iges", "igs"],
    settings: &[],
    carries: Carries::Solid,
    without: "",
    known: looks_iges,
    write: None,
    read: Some(read_iges),
};

const THREEMF: Format = Format {
    name: "3mf",
    endings: &["3mf"],
    settings: &[],
    carries: Carries::Mesh,
    without: "",
    known: |bytes| {
        text(bytes).is_ok_and(|text| text.contains("<model") && text.contains("3dmanufacturing"))
    },
    write: None,
    read: Some(read_3mf),
};

const XYZ: Format = Format {
    name: "xyz",
    endings: &["xyz"],
    settings: &[],
    carries: Carries::Mesh,
    without: "",
    known: looks_xyz,
    write: None,
    read: Some(read_xyz),
};

type Fault = Box<dyn std::error::Error>;

fn text(bytes: &[u8]) -> Result<&str, String> {
    std::str::from_utf8(bytes).map_err(|err| format!("the file is not plain text: {err}"))
}

fn made(
    work: &Work<'_>,
    ending: &str,
    write: impl FnOnce(&str, &[NamedSkin]) -> Result<Vec<u8>, Fault>,
) -> Result<Made, String> {
    let machine = work.shelf.need::<Machine>()?;
    let parts = work
        .shelf
        .make(|| machine.skins().map_err(|err| err.to_string()))?;
    let bytes = write(work.name, &parts).map_err(|err| err.to_string())?;
    Ok(File::new(format!("{}.{ending}", work.name), bytes).into())
}

fn write_glb(work: &Work<'_>) -> Result<Made, String> {
    let machine = work.shelf.need::<Machine>()?;
    let material = |path: &str| machine.design.root.stated(path, "material");
    made(work, GLB.name, |_, parts| Ok(encode_glb_solids(parts, &material)?))
}

fn write_gltf(work: &Work<'_>) -> Result<Made, String> {
    let machine = work.shelf.need::<Machine>()?;
    let material = |path: &str| machine.design.root.stated(path, "material");
    made(work, GLTF.name, |_, parts| {
        let glb = encode_glb_solids(parts, &material)?;
        Ok(encode_glb_to_gltf_embedded(&glb)?.into_bytes())
    })
}

fn write_usda(work: &Work<'_>) -> Result<Made, String> {
    let machine = work.shelf.need::<Machine>()?;
    let material = |path: &str| machine.design.root.stated(path, "material");
    made(work, USDA.name, |name, parts| {
        Ok(encode_usda_solids(name, parts, &material)?.into_bytes())
    })
}

fn read_usd_format(bytes: &[u8]) -> Result<Found, String> {
    let doc = read_usd(bytes).map_err(|err| err.to_string())?;
    let lines: Vec<String> = doc.meshes.iter().map(|m| m.path.clone()).collect();
    Ok(Found {
        count: doc.total_triangles,
        skipped: 0,
        summary: format!(
            "format={}, upAxis={}, metersPerUnit={}, nodes={}, meshes={}, tris={}, verts={}",
            doc.format,
            doc.meta.up_axis.as_str(),
            doc.meta.meters_per_unit,
            doc.nodes.len(),
            doc.meshes.len(),
            doc.total_triangles,
            doc.total_vertices
        ),
        lines,
    })
}

fn looks_gltf(bytes: &[u8]) -> bool {
    text(bytes).is_ok_and(|t| {
        let trimmed = t.trim_start();
        trimmed.starts_with('{') && trimmed.contains("\"asset\"") && trimmed.contains("\"version\"")
    })
}

fn read_gltf_format(bytes: &[u8]) -> Result<Found, String> {
    let doc = read_gltf(bytes).map_err(|err| err.to_string())?;
    let lines: Vec<String> = doc.primitives.iter().map(|p| p.name.clone()).collect();
    Ok(Found {
        count: doc.total_triangles,
        skipped: 0,
        summary: format!(
            "nodes={}, meshes={}, tris={}, verts={}, materials={}",
            doc.nodes.len(),
            doc.mesh_count,
            doc.total_triangles,
            doc.total_vertices,
            doc.materials.len()
        ),
        lines,
    })
}

fn looks_iges(bytes: &[u8]) -> bool {
    let line = bytes.split(|byte| *byte == b'\n').next().unwrap_or_default();
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    line.len() == 80 && line.is_ascii() && matches!(line.get(72), Some(b'S' | b'G' | b'D' | b'P' | b'T'))
}

fn looks_xyz(bytes: &[u8]) -> bool {
    let line = text(bytes).ok().and_then(|text| text.lines().next());
    let columns: Vec<&str> = line.unwrap_or("").split_whitespace().collect();
    columns.len() == 3 && columns.iter().all(|column| parse_finite_f64(column, "xyz").is_ok())
}

fn sized(mesh: &TriMesh) -> String {
    format!("tris={}, verts={}", mesh.triangle_count(), mesh.vertex_count())
}

fn read_step(bytes: &[u8]) -> Result<Found, String> {
    let text = text(bytes)?;
    match read_step_brep(text) {
        Ok(read) => {
            let mut tris = 0_usize;
            let mut verts = 0_usize;
            let mut all_watertight = true;
            for part in &read.parts {
                tris = tris.saturating_add(part.mesh.triangle_count());
                verts = verts.saturating_add(part.mesh.vertex_count());
                let wt = validate_watertight(&part.mesh).map_err(|err| err.to_string())?;
                if !wt.is_watertight {
                    all_watertight = false;
                }
            }
            let lines: Vec<String> = read
                .parts
                .iter()
                .enumerate()
                .map(|(idx, part)| {
                    if part.name.is_empty() {
                        format!("solid_{idx}")
                    } else {
                        part.name.clone()
                    }
                })
                .collect();
            let skipped = read.surfaces.other;
            let imported = read.entity_count.saturating_sub(skipped);
            Ok(Found {
                count: imported,
                skipped,
                summary: format!(
                    "schema={}, solids={}, tris={tris}, verts={verts}, vol={:.3} mm^3, watertight={all_watertight}",
                    read.schema,
                    read.parts.len(),
                    read.total_volume
                ),
                lines,
            })
        }
        Err(StepError::EmptyGeometry) => {
            let seen = look_step(text).map_err(|err| err.to_string())?;
            let lifted = match lift_step(text) {
                Err(StepError::EmptyGeometry) => {
                    let curved = seen.entity_counts.get("ADVANCED_FACE").copied().unwrap_or(0);
                    return Ok(Found {
                        skipped: seen.entity_count,
                        summary: format!(
                            "schema={}, no mesh: its {curved} faces have unsupported surfaces",
                            seen.schema
                        ),
                        lines: seen.solid_names,
                        ..Found::default()
                    });
                }
                lifted => lifted.map_err(|err| err.to_string())?,
            };
            Ok(Found {
                count: lifted.report.lifted_entities,
                skipped: lifted.report.skipped_entities.len(),
                summary: format!("schema={}, {}", seen.schema, sized(&lifted.mesh)),
                lines: seen.solid_names,
            })
        }
        Err(err) => Err(err.to_string()),
    }
}

fn read_iges(bytes: &[u8]) -> Result<Found, String> {
    let seen = look_iges(text(bytes)?).map_err(|err| err.to_string())?;
    Ok(Found {
        count: seen.directory_entries,
        summary: format!("directory_entries={}, points={}", seen.directory_entries, seen.point_count),
        ..Found::default()
    })
}

fn read_ply(bytes: &[u8]) -> Result<Found, String> {
    let seen = lift_ply_ascii(text(bytes)?).map_err(|err| err.to_string())?;
    Ok(Found {
        count: seen.vertex_count.saturating_add(seen.face_count),
        summary: format!("verts={}, faces={}", seen.vertex_count, seen.face_count),
        ..Found::default()
    })
}

fn read_3mf(bytes: &[u8]) -> Result<Found, String> {
    if bytes.starts_with(b"PK") {
        return Err("this 3mf is packed; unpack it and give the `3D/3dmodel.model` inside".to_owned());
    }
    let seen = parse_3mf_model(text(bytes)?).map_err(|err| err.to_string())?;
    Ok(Found {
        count: seen.mesh.triangle_count(),
        summary: format!("unit={}, {}", seen.unit, sized(&seen.mesh)),
        ..Found::default()
    })
}

fn read_xyz(bytes: &[u8]) -> Result<Found, String> {
    let (_, seen) = parse_xyz(text(bytes)?, 3.0).map_err(|err| err.to_string())?;
    Ok(Found {
        count: seen.point_count,
        summary: format!("points={}", seen.point_count),
        ..Found::default()
    })
}
