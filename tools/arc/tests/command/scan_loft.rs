use std::f32::consts::TAU;
use std::fs;
use std::process::Command;

use serde_json::Value;
use tempfile::tempdir;

fn arc_bin() -> &'static str {
    env!("CARGO_BIN_EXE_arc")
}

fn run_arc(args: &[&str]) -> Result<String, String> {
    let output = Command::new(arc_bin())
        .args(args)
        .output()
        .map_err(|err| format!("spawn arc {args:?}: {err}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !output.status.success() {
        return Err(format!(
            "arc {args:?} failed ({}):\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        ));
    }
    Ok(stdout)
}

fn encode_stl(tris: &[[[f32; 3]; 3]]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(84 + tris.len() * 50);
    bytes.extend_from_slice(&[0_u8; 80]);
    let tri_count = u32::try_from(tris.len()).unwrap_or(0);
    bytes.extend_from_slice(&tri_count.to_le_bytes());
    for tri in tris {
        let e1 = [
            tri[1][0] - tri[0][0],
            tri[1][1] - tri[0][1],
            tri[1][2] - tri[0][2],
        ];
        let e2 = [
            tri[2][0] - tri[0][0],
            tri[2][1] - tri[0][1],
            tri[2][2] - tri[0][2],
        ];
        let nx = e1[1] * e2[2] - e1[2] * e2[1];
        let ny = e1[2] * e2[0] - e1[0] * e2[2];
        let nz = e1[0] * e2[1] - e1[1] * e2[0];
        let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-9);
        for n in [nx / len, ny / len, nz / len] {
            bytes.extend_from_slice(&n.to_le_bytes());
        }
        for pt in tri {
            for c in pt {
                bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&0_u16.to_le_bytes());
    }
    bytes
}

fn box_tris(cx: f32, cy: f32, cz: f32, dx: f32, dy: f32, dz: f32) -> Vec<[[f32; 3]; 3]> {
    let [hx, hy, hz] = [dx * 0.5, dy * 0.5, dz * 0.5];
    let p000 = [cx - hx, cy - hy, cz - hz];
    let p100 = [cx + hx, cy - hy, cz - hz];
    let p110 = [cx + hx, cy + hy, cz - hz];
    let p010 = [cx - hx, cy + hy, cz - hz];
    let p001 = [cx - hx, cy - hy, cz + hz];
    let p101 = [cx + hx, cy - hy, cz + hz];
    let p111 = [cx + hx, cy + hy, cz + hz];
    let p011 = [cx - hx, cy + hy, cz + hz];
    vec![
        [p000, p010, p110],
        [p000, p110, p100],
        [p001, p101, p111],
        [p001, p111, p011],
        [p000, p100, p101],
        [p000, p101, p001],
        [p100, p110, p111],
        [p100, p111, p101],
        [p110, p010, p011],
        [p110, p011, p111],
        [p010, p000, p001],
        [p010, p001, p011],
    ]
}

fn make_tapered_cylinder_stl(r0: f32, r1: f32, len: f32, segs: u16) -> Vec<u8> {
    let segs_f = f32::from(segs);
    let mut tris = Vec::with_capacity(usize::from(segs) * 4);
    for i in 0..segs {
        let a0 = TAU * f32::from(i) / segs_f;
        let a1 = TAU * f32::from((i + 1) % segs) / segs_f;
        let p00 = [r0 * a0.cos(), r0 * a0.sin(), 0.0_f32];
        let p01 = [r0 * a1.cos(), r0 * a1.sin(), 0.0_f32];
        let p10 = [r1 * a0.cos(), r1 * a0.sin(), len];
        let p11 = [r1 * a1.cos(), r1 * a1.sin(), len];
        tris.push([p00, p01, p11]);
        tris.push([p00, p11, p10]);
        tris.push([[0.0_f32, 0.0, 0.0], p01, p00]);
        tris.push([[0.0_f32, 0.0, len], p10, p11]);
    }
    encode_stl(&tris)
}

#[test]
fn scan_wave5_cli_subcommands_run_on_synthetic_meshes() -> Result<(), String> {
    let dir = tempdir().map_err(|err| err.to_string())?;
    let box_path = dir.path().join("block.stl");
    let assy_path = dir.path().join("pair.stl");
    let loft_path = dir.path().join("taper.stl");
    let clean_out = dir.path().join("clean.stl");
    let seg_out = dir.path().join("assembly.arcl");
    let loft_out = dir.path().join("loft.arcl");

    fs::write(
        &box_path,
        encode_stl(&box_tris(0.0, 0.0, 10.0, 60.0, 40.0, 20.0)),
    )
    .map_err(|err| err.to_string())?;
    let mut pair_tris = box_tris(0.0, 0.0, 5.0, 40.0, 40.0, 10.0);
    pair_tris.extend(box_tris(0.0, 0.0, 15.0, 20.0, 20.0, 10.0));
    fs::write(&assy_path, encode_stl(&pair_tris)).map_err(|err| err.to_string())?;
    fs::write(&loft_path, make_tapered_cylinder_stl(20.0, 10.0, 60.0, 24))
        .map_err(|err| err.to_string())?;

    let clean_raw = run_arc(&[
        "scan",
        "clean",
        box_path.to_string_lossy().as_ref(),
        "--voxel",
        "0.5",
        "--smooth",
        "2",
        "--fill-holes",
        "--out",
        clean_out.to_string_lossy().as_ref(),
        "--json",
    ])?;
    let clean_val: Value = serde_json::from_str(&clean_raw).map_err(|err| err.to_string())?;
    if clean_val["report"]["output_tris"].as_u64().unwrap_or(0) == 0 {
        return Err(format!("expected output_tris > 0: {clean_raw}"));
    }
    if !clean_out.is_file()
        || fs::metadata(&clean_out)
            .map_err(|err| err.to_string())?
            .len()
            < 84
    {
        return Err("expected cleaned binary STL written to disk".to_owned());
    }

    let seg_raw = run_arc(&[
        "scan",
        "segment",
        assy_path.to_string_lossy().as_ref(),
        "--tol",
        "0.5",
        "--out",
        seg_out.to_string_lossy().as_ref(),
        "--json",
    ])?;
    let seg_val: Value = serde_json::from_str(&seg_raw).map_err(|err| err.to_string())?;
    let parts_len = seg_val["parts"].as_array().map_or(0, Vec::len);
    if parts_len < 2 {
        return Err(format!("expected >= 2 segmented parts: {seg_raw}"));
    }
    let seg_arcl = fs::read_to_string(&seg_out).map_err(|err| err.to_string())?;
    if !seg_arcl.contains("part scanned_assembly") {
        return Err(format!("expected assembly .arcl output:\n{seg_arcl}"));
    }

    let loft_raw = run_arc(&[
        "scan",
        "loft",
        loft_path.to_string_lossy().as_ref(),
        "--stations",
        "6",
        "--tol",
        "0.25",
        "--out",
        loft_out.to_string_lossy().as_ref(),
        "--json",
    ])?;
    let loft_val: Value = serde_json::from_str(&loft_raw).map_err(|err| err.to_string())?;
    let stations_len = loft_val["stations"].as_array().map_or(0, Vec::len);
    if stations_len < 4 {
        return Err(format!("expected >= 4 loft stations: {loft_raw}"));
    }
    let loft_arcl = fs::read_to_string(&loft_out).map_err(|err| err.to_string())?;
    if !loft_arcl.contains("part freeform_loft") {
        return Err(format!("expected loft .arcl output:\n{loft_arcl}"));
    }

    let datum_raw = run_arc(&[
        "scan",
        "datum",
        box_path.to_string_lossy().as_ref(),
        "--json",
    ])?;
    let datum_val: Value = serde_json::from_str(&datum_raw).map_err(|err| err.to_string())?;
    if datum_val["primary_a"]["label"].as_str() != Some("A")
        || datum_val["secondary_b"]["label"].as_str() != Some("B")
        || datum_val["tertiary_c"]["label"].as_str() != Some("C")
    {
        return Err(format!("expected Datum A/B/C labels: {datum_raw}"));
    }
    let pmi = datum_val["pmi_arcl"].as_str().unwrap_or("");
    if !pmi.contains("datum_frame") {
        return Err(format!("expected datum_frame PMI output: {datum_raw}"));
    }
    let rows = datum_val["transform_4x4"].as_array().map_or(0, Vec::len);
    if rows != 4 {
        return Err(format!("expected 4x4 transform: {datum_raw}"));
    }
    Ok(())
}
