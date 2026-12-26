use std::f64::consts::TAU;
use std::fmt::Write as _;
use std::io::Write as _;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn arc(args: &[&str]) -> (i32, String, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let stdout = String::from_utf8(done.stdout).unwrap();
    let stderr = String::from_utf8(done.stderr).unwrap();
    (done.status.code().unwrap(), stdout, stderr)
}

fn write_cylinder_obj(path: &std::path::Path, d: f64, len: f64, tilt_deg: f64) {
    let segs = 40_usize;
    let n_f = f64::from(u32::try_from(segs).unwrap());
    let r = 0.5 * d;
    let (sz, cz) = tilt_deg.to_radians().sin_cos();
    let rot = |p: [f64; 3]| [cz * p[0] - sz * p[1], sz * p[0] + cz * p[1], p[2]];
    let mut tris: Vec<[[f64; 3]; 3]> = Vec::new();
    for i in 0..segs {
        let a0 = TAU * f64::from(u32::try_from(i).unwrap()) / n_f;
        let a1 = TAU * f64::from(u32::try_from((i + 1) % segs).unwrap()) / n_f;
        let p00 = rot([0.0, r * a0.cos(), r * a0.sin()]);
        let p01 = rot([0.0, r * a1.cos(), r * a1.sin()]);
        let p10 = rot([len, r * a0.cos(), r * a0.sin()]);
        let p11 = rot([len, r * a1.cos(), r * a1.sin()]);
        let c0 = rot([0.0, 0.0, 0.0]);
        let c1 = rot([len, 0.0, 0.0]);
        tris.push([p00, p01, p11]);
        tris.push([p00, p11, p10]);
        tris.push([c0, p01, p00]);
        tris.push([c1, p10, p11]);
    }
    let mut out = String::new();
    let mut idx = 1_usize;
    for t in &tris {
        for p in t {
            let _w = writeln!(out, "v {:.6} {:.6} {:.6}", p[0], p[1], p[2]);
        }
        let _w = writeln!(out, "f {} {} {}", idx, idx + 1, idx + 2);
        idx += 3;
    }
    std::fs::write(path, out).unwrap();
}

fn write_pcd_plate_ply(path: &std::path::Path) {
    let hw = 60.0_f64;
    let hh = 50.0_f64;
    let depth = 15.0_f64;
    let mut tris: Vec<[[f64; 3]; 3]> = Vec::new();
    let quads = [
        [
            [-hw, -hh, 0.0],
            [-hw, hh, 0.0],
            [hw, hh, 0.0],
            [hw, -hh, 0.0],
        ],
        [
            [-hw, -hh, depth],
            [hw, -hh, depth],
            [hw, hh, depth],
            [-hw, hh, depth],
        ],
        [
            [-hw, -hh, 0.0],
            [hw, -hh, 0.0],
            [hw, -hh, depth],
            [-hw, -hh, depth],
        ],
        [
            [hw, -hh, 0.0],
            [hw, hh, 0.0],
            [hw, hh, depth],
            [hw, -hh, depth],
        ],
        [
            [hw, hh, 0.0],
            [-hw, hh, 0.0],
            [-hw, hh, depth],
            [hw, hh, depth],
        ],
        [
            [-hw, hh, 0.0],
            [-hw, -hh, 0.0],
            [-hw, -hh, depth],
            [-hw, hh, depth],
        ],
    ];
    for q in quads {
        tris.push([q[0], q[1], q[2]]);
        tris.push([q[0], q[2], q[3]]);
    }
    let segs = 32_usize;
    let n_f = f64::from(u32::try_from(segs).unwrap());
    let r = 0.5 * 6.58_f64;
    for k in 0..6_usize {
        let ang = TAU * f64::from(u32::try_from(k).unwrap()) / 6.0;
        let hx = 30.0 * ang.cos();
        let hy = 30.0 * ang.sin();
        for i in 0..segs {
            let a0 = TAU * f64::from(u32::try_from(i).unwrap()) / n_f;
            let a1 = TAU * f64::from(u32::try_from((i + 1) % segs).unwrap()) / n_f;
            let p00 = [hx + r * a0.cos(), hy + r * a0.sin(), 0.0];
            let p01 = [hx + r * a1.cos(), hy + r * a1.sin(), 0.0];
            let p10 = [hx + r * a0.cos(), hy + r * a0.sin(), depth];
            let p11 = [hx + r * a1.cos(), hy + r * a1.sin(), depth];
            tris.push([p00, p01, p11]);
            tris.push([p00, p11, p10]);
        }
    }
    let mut out = String::new();
    let _w = writeln!(out, "ply");
    let _w = writeln!(out, "format ascii 1.0");
    let _w = writeln!(out, "element vertex {}", tris.len() * 3);
    let _w = writeln!(out, "property float x");
    let _w = writeln!(out, "property float y");
    let _w = writeln!(out, "property float z");
    let _w = writeln!(out, "element face {}", tris.len());
    let _w = writeln!(out, "property list uchar int vertex_indices");
    let _w = writeln!(out, "end_header");
    for t in &tris {
        for p in t {
            let _w = writeln!(out, "{:.5} {:.5} {:.5}", p[0], p[1], p[2]);
        }
    }
    for i in 0..tris.len() {
        let b = i * 3;
        let _w = writeln!(out, "3 {} {} {}", b, b + 1, b + 2);
    }
    std::fs::write(path, out).unwrap();
}

fn write_cylinder_xyz(path: &std::path::Path) {
    let mut out = String::from("x y z\n");
    for k in 0..24_usize {
        let z = 2.0 * f64::from(u32::try_from(k).unwrap());
        for i in 0..36_usize {
            let a = TAU * f64::from(u32::try_from(i).unwrap()) / 36.0;
            let _w = writeln!(out, "{:.4} {:.4} {:.4}", z, 15.0 * a.cos(), 15.0 * a.sin());
        }
    }
    std::fs::write(path, out).unwrap();
}

#[test]
fn cli_read_supports_obj_ply_and_xyz_formats() {
    let dir = tempfile::tempdir().unwrap();
    let obj_path = dir.path().join("pin.obj");
    let ply_path = dir.path().join("plate.ply");
    let xyz_path = dir.path().join("cloud.xyz");
    write_cylinder_obj(&obj_path, 36.0, 70.0, 0.0);
    write_pcd_plate_ply(&ply_path);
    write_cylinder_xyz(&xyz_path);

    let (c1, out1, err1) = arc(&["read", obj_path.to_str().unwrap(), "--json"]);
    assert_eq!(c1, 0, "out={out1}\nerr={err1}");
    let v1: Value = serde_json::from_str(&out1).unwrap();
    assert_eq!(v1["format"], "obj");
    assert_eq!(v1["kind"], "turned");

    let (c2, out2, err2) = arc(&["read", ply_path.to_str().unwrap(), "--json"]);
    assert_eq!(c2, 0, "out={out2}\nerr={err2}");
    let v2: Value = serde_json::from_str(&out2).unwrap();
    assert_eq!(v2["format"], "ply");
    assert_eq!(v2["kind"], "prismatic");
    assert!(!v2["patterns"].as_array().unwrap().is_empty());

    let (c3, out3, err3) = arc(&["read", xyz_path.to_str().unwrap(), "--json"]);
    assert_eq!(c3, 0, "out={out3}\nerr={err3}");
    let v3: Value = serde_json::from_str(&out3).unwrap();
    assert_eq!(v3["format"], "xyz");
    assert_eq!(v3["kind"], "turned");
}

#[test]
fn cli_scan_lift_probe_diff_health_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let tilted_obj = dir.path().join("tilted_cyl.obj");
    let straight_obj = dir.path().join("straight_cyl.obj");
    let pcd_ply = dir.path().join("pcd_plate.ply");
    let out_arcl = dir.path().join("reconstructed.arcl");
    let svg_path = dir.path().join("heatmap.svg");
    write_cylinder_obj(&tilted_obj, 40.0, 100.0, 22.0);
    write_cylinder_obj(&straight_obj, 40.0, 80.0, 0.0);
    write_pcd_plate_ply(&pcd_ply);

    let (code, lift_json, err) = arc(&[
        "scan",
        "lift",
        tilted_obj.to_str().unwrap(),
        "--align",
        "--caliper",
        "120",
        "--snap-tol",
        "0.25",
        "--out",
        out_arcl.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(code, 0, "out={lift_json}\nerr={err}");
    let lift_val: Value = serde_json::from_str(&lift_json).unwrap();
    assert_eq!(lift_val["kind"], "turned");
    assert!(lift_val["alignment"]["applied"].as_bool().unwrap());
    assert!(lift_val["alignment"]["tilt_deg"].as_f64().unwrap() > 15.0);
    assert!((lift_val["scale_factor"].as_f64().unwrap() - 1.2).abs() < 0.05);
    assert!(out_arcl.is_file());

    let (v_code, v_out, v_err) = arc(&["verify", out_arcl.to_str().unwrap(), "--fast"]);
    assert_eq!(v_code, 0, "out={v_out}\nerr={v_err}");

    let (p_code, p_json, p_err) = arc(&[
        "scan",
        "probe",
        pcd_ply.to_str().unwrap(),
        "--slice",
        "z=7.5",
        "--ray",
        "0,0,-5:0,0,1",
        "--planes",
        "--holes",
        "--json",
    ]);
    assert_eq!(p_code, 0, "out={p_json}\nerr={p_err}");
    let p_val: Value = serde_json::from_str(&p_json).unwrap();
    assert!(p_val["slice"]["loop_count"].as_u64().unwrap() >= 1);
    assert_eq!(p_val["ray"].as_array().unwrap().len(), 2);
    assert_eq!(p_val["planes"].as_array().unwrap().len(), 6);
    assert_eq!(p_val["holes"]["holes"].as_array().unwrap().len(), 6);
    assert_eq!(p_val["holes"]["patterns"].as_array().unwrap().len(), 1);

    let straight_arcl = dir.path().join("straight.arcl");
    let (lc, _, le) = arc(&[
        "scan",
        "lift",
        straight_obj.to_str().unwrap(),
        "--out",
        straight_arcl.to_str().unwrap(),
    ]);
    assert_eq!(lc, 0, "{le}");

    let (d_code, d_json, d_err) = arc(&[
        "scan",
        "diff",
        straight_obj.to_str().unwrap(),
        straight_arcl.to_str().unwrap(),
        "--tol",
        "0.35",
        "--svg",
        svg_path.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(d_code, 0, "out={d_json}\nerr={d_err}");
    let d_val: Value = serde_json::from_str(&d_json).unwrap();
    assert_eq!(d_val["passed"], Value::Bool(true));
    assert!(svg_path.is_file());
    assert!(
        std::fs::read_to_string(&svg_path)
            .unwrap()
            .starts_with("<svg")
    );

    let (h_code, h_json, h_err) =
        arc(&["scan", "health", straight_obj.to_str().unwrap(), "--json"]);
    assert_eq!(h_code, 0, "out={h_json}\nerr={h_err}");
    let h_val: Value = serde_json::from_str(&h_json).unwrap();
    assert_eq!(h_val["watertight"], Value::Bool(true));
    assert_eq!(h_val["connected_shells"], 1);
}

#[test]
fn cli_mcp_scan_tools_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let straight_obj = dir.path().join("straight_cyl.obj");
    let pcd_ply = dir.path().join("pcd_plate.ply");
    write_cylinder_obj(&straight_obj, 40.0, 80.0, 0.0);
    write_pcd_plate_ply(&pcd_ply);

    let mut child = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        let req1 = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "arc_scan_probe",
                "arguments": {
                    "file": pcd_ply.to_str().unwrap(),
                    "holes": true,
                    "json": true
                }
            }
        });
        let req2 = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "arc_scan_lift",
                "arguments": {
                    "file": straight_obj.to_str().unwrap(),
                    "json": true
                }
            }
        });
        writeln!(stdin, "{req1}").unwrap();
        writeln!(stdin, "{req2}").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let lines: Vec<String> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    let r1: Value = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(r1["result"]["isError"], Value::Bool(false));
    let r2: Value = serde_json::from_str(&lines[1]).unwrap();
    assert_eq!(r2["result"]["isError"], Value::Bool(false));
}
