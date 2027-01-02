use std::path::Path;

use arc_cad::mcad::{emit_iges, read_step};
use arc_kernel::geom::{BrepArena, Transform3};
use arc_kernel::mesh::validate_watertight;

fn report_step(name: &str, path: &Path) -> Result<(usize, bool, usize, f64), String> {
    let text = std::fs::read_to_string(path).map_err(|err| format!("{name}: READ_ERR {err}"))?;
    let res = read_step(&text).map_err(|err| format!("{name}: PARSE_ERR {err}"))?;
    let mut tris = 0_usize;
    let mut verts = 0_usize;
    let mut open_edges = 0_usize;
    let mut all_wt = true;
    for p in &res.parts {
        tris = tris.saturating_add(p.mesh.triangle_count());
        verts = verts.saturating_add(p.mesh.vertex_count());
        if let Ok(wt) = validate_watertight(&p.mesh) {
            if !wt.is_watertight {
                all_wt = false;
            }
            open_edges = open_edges.saturating_add(wt.boundary_edges);
        } else {
            all_wt = false;
        }
    }
    let bounds = res.bounds.map_or_else(
        || "none".to_owned(),
        |b| {
            format!(
                "[({:.2},{:.2},{:.2})..({:.2},{:.2},{:.2})]",
                b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z
            )
        },
    );
    println!(
        "{name}: parts={} tris={tris} verts={verts} wt={all_wt}(open={open_edges}) vol={:.3} bounds={bounds} surfs={:?}",
        res.parts.len(),
        res.total_volume,
        res.surfaces
    );
    Ok((res.parts.len(), all_wt, open_edges, res.total_volume))
}

#[test]
fn report_ocp_step_corpus() -> Result<(), String> {
    let Some(raw) = std::env::var_os("ARC_TEST_CORPUS_DIR") else {
        return Ok(());
    };
    let dir = Path::new(&raw);
    let expected: [(&str, usize, f64); 10] = [
        ("assembly_two_parts", 2, 8_026.548),
        ("bearing_housing_plate", 1, 90_770.976),
        ("block_filleted", 1, 23_340.849),
        ("cone_frustum_bore", 1, 19_634.954),
        ("cyl_axial_hole", 1, 60_444.243),
        ("cyl_radial_hole", 1, 58_359.373),
        ("flange_arc", 1, 614_910.213),
        ("flange_ocp", 1, 614_910.213),
        ("sphere_solid", 1, 14_137.167),
        ("torus_oring", 1, 7_895.684),
    ];
    for (name, exp_parts, exp_vol) in expected {
        let path = dir.join(format!("{name}.step"));
        if !path.exists() {
            continue;
        }
        let (parts, wt, open_edges, vol) = report_step(name, &path)?;
        if parts != exp_parts {
            return Err(format!("{name}: expected {exp_parts} parts, got {parts}"));
        }
        if !wt || open_edges != 0 {
            return Err(format!("{name}: expected watertight, got wt={wt} open={open_edges}"));
        }
        let rel_err = (vol - exp_vol).abs() / exp_vol;
        if rel_err > 0.015 {
            return Err(format!("{name}: vol={vol:.3} vs expected {exp_vol:.3} (rel_err={rel_err:.4})"));
        }
    }
    Ok(())
}

#[test]
fn emit_iges_samples_for_ocp() -> Result<(), String> {
    let Some(raw) = std::env::var_os("ARC_TEST_IGES_OUT") else {
        return Ok(());
    };
    let out = Path::new(&raw);
    let mut arena = BrepArena::new();
    let tube = arena
        .make_tube("turbopump.housing.0.1.0", 0.042, 0.068, 0.095, Transform3::IDENTITY)
        .map_err(|e| e.to_string())?;
    let tube_igs = emit_iges("rotor_housing", &arena, tube).map_err(|e| e.to_string())?;
    std::fs::write(out.join("rotor_housing.igs"), tube_igs).map_err(|e| e.to_string())?;

    let mut arena2 = BrepArena::new();
    let cone = arena2
        .make_frustum("injector.pintle.0.1.0", 0.018, 0.006, 0.045, Transform3::IDENTITY)
        .map_err(|e| e.to_string())?;
    let cone_igs = emit_iges("injector_pintle", &arena2, cone).map_err(|e| e.to_string())?;
    std::fs::write(out.join("injector_pintle.igs"), cone_igs).map_err(|e| e.to_string())?;

    let mut arena3 = BrepArena::new();
    let bx = arena3
        .make_box("manifold.block.0.1.0", arc_kernel::geom::Vec3::new(0.05, 0.03, 0.02), Transform3::IDENTITY)
        .map_err(|e| e.to_string())?;
    let bx_igs = emit_iges("manifold_block", &arena3, bx).map_err(|e| e.to_string())?;
    std::fs::write(out.join("manifold_block.igs"), bx_igs).map_err(|e| e.to_string())?;
    Ok(())
}
