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

fn make_cylinder_stl(r: f32, len: f32, segs: u16) -> Vec<u8> {
    let segs_f = f32::from(segs);
    let mut tris = Vec::with_capacity(usize::from(segs) * 4);
    for i in 0..segs {
        let a0 = TAU * f32::from(i) / segs_f;
        let a1 = TAU * f32::from((i + 1) % segs) / segs_f;
        let p00 = [r * a0.cos(), r * a0.sin(), 0.0_f32];
        let p01 = [r * a1.cos(), r * a1.sin(), 0.0_f32];
        let p10 = [r * a0.cos(), r * a0.sin(), len];
        let p11 = [r * a1.cos(), r * a1.sin(), len];
        tris.push([p00, p01, p11]);
        tris.push([p00, p11, p10]);
        tris.push([[0.0_f32, 0.0, 0.0], p01, p00]);
        tris.push([[0.0_f32, 0.0, len], p10, p11]);
    }
    encode_stl(&tris)
}

fn make_box_stl(dx: f32, dy: f32, dz: f32) -> Vec<u8> {
    let [hx, hy, hz] = [dx * 0.5, dy * 0.5, dz * 0.5];
    let p000 = [-hx, -hy, -hz];
    let p100 = [hx, -hy, -hz];
    let p110 = [hx, hy, -hz];
    let p010 = [-hx, hy, -hz];
    let p001 = [-hx, -hy, hz];
    let p101 = [hx, -hy, hz];
    let p111 = [hx, hy, hz];
    let p011 = [-hx, hy, hz];
    let tris = [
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
    ];
    encode_stl(&tris)
}

#[test]
fn scan_wave1_cli_subcommands_run_on_synthetic_meshes() -> Result<(), String> {
    let dir = tempdir().map_err(|err| err.to_string())?;
    let cyl_path = dir.path().join("pin.stl");
    let box_path = dir.path().join("block.stl");
    fs::write(&cyl_path, make_cylinder_stl(12.0, 40.0, 28)).map_err(|err| err.to_string())?;
    fs::write(&box_path, make_box_stl(60.0, 40.0, 20.0)).map_err(|err| err.to_string())?;

    let intent_raw = run_arc(&[
        "scan",
        "intent",
        cyl_path.to_string_lossy().as_ref(),
        "--json",
    ])?;
    let intent_val: Value = serde_json::from_str(&intent_raw).map_err(|err| err.to_string())?;
    if intent_val.get("kind").and_then(Value::as_str) != Some("turned") {
        return Err(format!("expected turned kind: {intent_raw}"));
    }

    let dxf_path = dir.path().join("slice.dxf");
    let svg_path = dir.path().join("slice.svg");
    let slice_raw = run_arc(&[
        "scan",
        "slice-dxf",
        cyl_path.to_string_lossy().as_ref(),
        "--axis",
        "z",
        "--at",
        "20",
        "--dxf",
        dxf_path.to_string_lossy().as_ref(),
        "--svg",
        svg_path.to_string_lossy().as_ref(),
        "--json",
    ])?;
    let slice_val: Value = serde_json::from_str(&slice_raw).map_err(|err| err.to_string())?;
    let contours = slice_val
        .get("contours")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    if contours == 0 {
        return Err(format!("expected contours in slice-dxf: {slice_raw}"));
    }
    let dxf_txt = fs::read_to_string(&dxf_path).map_err(|err| err.to_string())?;
    let svg_txt = fs::read_to_string(&svg_path).map_err(|err| err.to_string())?;
    if !dxf_txt.contains("SECTION") || !svg_txt.contains("<svg") {
        return Err("expected valid DXF and SVG slice outputs".to_owned());
    }

    let fai_md = dir.path().join("fai.md");
    let fai_raw = run_arc(&[
        "scan",
        "fai",
        cyl_path.to_string_lossy().as_ref(),
        cyl_path.to_string_lossy().as_ref(),
        "--tol",
        "0.25",
        "--out",
        fai_md.to_string_lossy().as_ref(),
        "--json",
    ])?;
    let fai_val: Value = serde_json::from_str(&fai_raw).map_err(|err| err.to_string())?;
    if fai_val.get("overall_pass").and_then(Value::as_bool) != Some(true) {
        return Err(format!("expected FAI pass: {fai_raw}"));
    }
    let fai_text = fs::read_to_string(&fai_md).map_err(|err| err.to_string())?;
    if fai_text.trim().is_empty() {
        return Err("expected non-empty FAI markdown report".to_owned());
    }

    let repaired_arcl = dir.path().join("repaired.arcl");
    let sym_raw = run_arc(&[
        "scan",
        "repair-sym",
        box_path.to_string_lossy().as_ref(),
        "--tol",
        "0.5",
        "--out",
        repaired_arcl.to_string_lossy().as_ref(),
        "--json",
    ])?;
    let sym_val: Value = serde_json::from_str(&sym_raw).map_err(|err| err.to_string())?;
    if sym_val
        .get("repaired_triangles")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        == 0
    {
        return Err(format!("expected repaired triangles: {sym_raw}"));
    }
    let arcl_text = fs::read_to_string(&repaired_arcl).map_err(|err| err.to_string())?;
    if !arcl_text.contains("part ") {
        return Err(format!("expected lifted .arcl:\n{arcl_text}"));
    }
    Ok(())
}
