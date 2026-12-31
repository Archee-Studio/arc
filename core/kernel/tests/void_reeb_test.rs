use std::f64::consts::PI;

use arc_kernel::physics::void_reeb::{
    ImmersionProbe, PortKind, VoidBoundaryPort, VoidConfig, analyze_void_topology,
};

fn box_tris(min: [f64; 3], max: [f64; 3], outward: bool) -> Vec<[[f64; 3]; 3]> {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let p000 = [x0, y0, z0];
    let p100 = [x1, y0, z0];
    let p110 = [x1, y1, z0];
    let p010 = [x0, y1, z0];
    let p001 = [x0, y0, z1];
    let p101 = [x1, y0, z1];
    let p111 = [x1, y1, z1];
    let p011 = [x0, y1, z1];
    let mut tris = vec![
        [p000, p110, p100], [p000, p010, p110],
        [p001, p101, p111], [p001, p111, p011],
        [p000, p100, p101], [p000, p101, p001],
        [p010, p111, p110], [p010, p011, p111],
        [p000, p001, p011], [p000, p011, p010],
        [p100, p110, p111], [p100, p111, p101],
    ];
    if !outward {
        for tri in &mut tris { tri.swap(1, 2); }
    }
    tris
}

fn hollow_box(omin: [f64; 3], omax: [f64; 3], imin: [f64; 3], imax: [f64; 3]) -> Vec<[[f64; 3]; 3]> {
    let mut tris = box_tris(omin, omax, true);
    tris.extend(box_tris(imin, imax, false));
    tris
}

fn cylinder_y_tris(center: [f64; 3], radius: f64, half_len: f64, segs: usize) -> Vec<[[f64; 3]; 3]> {
    let [cx, cy, cz] = center;
    let (y0, y1) = (cy - half_len, cy + half_len);
    let mut tris = Vec::with_capacity(segs * 4);
    let Ok(fsegs) = u32::try_from(segs) else { return tris };
    let denom = f64::from(fsegs);
    for i in 0..segs {
        let Ok(fi) = u32::try_from(i) else { break };
        let Ok(fj) = u32::try_from((i + 1) % segs) else { break };
        let (a0, a1) = (2.0 * PI * f64::from(fi) / denom, 2.0 * PI * f64::from(fj) / denom);
        let (x0, z0) = (cx + radius * a0.cos(), cz + radius * a0.sin());
        let (x1, z1) = (cx + radius * a1.cos(), cz + radius * a1.sin());
        let (p00, p10, p01, p11) = ([x0, y0, z0], [x1, y0, z1], [x0, y1, z0], [x1, y1, z1]);
        tris.push([[cx, y0, cz], p00, p10]);
        tris.push([[cx, y1, cz], p11, p01]);
        tris.push([p00, p01, p11]);
        tris.push([p00, p11, p10]);
    }
    tris
}

fn rel_err(actual: f64, expected: f64) -> f64 { ((actual - expected) / expected).abs() }

fn check(cond: bool, msg: &str) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg.to_owned()) }
}

fn run_void(
    shell: &[[[f64; 3]; 3]],
    ports: &[VoidBoundaryPort],
    probes: &[ImmersionProbe],
    cfg: &VoidConfig,
) -> Result<arc_kernel::physics::void_reeb::VoidReport, String> {
    analyze_void_topology(shell, ports, probes, cfg).map_err(|e| e.to_string())
}

#[test]
fn clean_hollow_box_drains_and_vents() -> Result<(), String> {
    let shell = hollow_box([0.0, 0.0, 0.0], [100.0, 100.0, 100.0], [10.0, 10.0, 10.0], [90.0, 90.0, 90.0]);
    let ports = vec![
        VoidBoundaryPort { name: "bottom_drain".into(), position: [50.0, 50.0, 10.0], kind: PortKind::Drain },
        VoidBoundaryPort { name: "top_vent".into(), position: [50.0, 50.0, 90.0], kind: PortKind::Vent },
    ];
    let cfg = VoidConfig { gravity_dir: [0.0, 0.0, -1.0], cell_size: 4.0, persistence_mm: 2.0, fill_height: None };
    let r = run_void(&shell, &ports, &[], &cfg)?;
    let expected_vol = 80.0 * 80.0 * 80.0;
    check(r.schema == "arc.void_reeb.0.1.0", "schema mismatch")?;
    check(r.drainable && r.ventable, "expected drainable and ventable")?;
    check(r.trapped_drain_pockets.is_empty() && r.trapped_air_pockets.is_empty(), "expected zero pockets")?;
    check(rel_err(r.total_void_volume_mm3, expected_vol) < 0.01, "void volume error >= 1%")?;
    check(rel_err(r.total_void_volume_ml, expected_vol * 1e-3) < 0.01, "void ml error >= 1%")?;
    let (j1, j2) = (r.to_json(), r.to_json());
    check(j1 == j2, "json must be deterministic")?;
    check(j1.contains("\"schema\":\"arc.void_reeb.0.1.0\""), "json missing schema")?;
    check(j1.contains("\"drainable\":true") && j1.contains("\"ventable\":true"), "json flags mismatch")
}

#[test]
fn floor_baffle_rib_creates_one_trapped_drain_pocket() -> Result<(), String> {
    let mut shell = hollow_box([0.0, 0.0, 0.0], [100.0, 100.0, 100.0], [10.0, 10.0, 10.0], [90.0, 90.0, 90.0]);
    shell.extend(box_tris([48.0, 10.0, 10.0], [52.0, 90.0, 40.0], true));
    let ports = vec![
        VoidBoundaryPort { name: "left_drain".into(), position: [25.0, 50.0, 10.0], kind: PortKind::Drain },
        VoidBoundaryPort { name: "top_vent".into(), position: [50.0, 50.0, 90.0], kind: PortKind::Vent },
    ];
    let cfg = VoidConfig { gravity_dir: [0.0, 0.0, -1.0], cell_size: 4.0, persistence_mm: 2.0, fill_height: None };
    let r = run_void(&shell, &ports, &[], &cfg)?;
    check(!r.drainable && r.ventable, "expected undrainable and ventable")?;
    check(r.trapped_drain_pockets.len() == 1 && r.trapped_air_pockets.is_empty(), "expected 1 drain pocket")?;
    let p = r.trapped_drain_pockets.first().ok_or_else(|| "missing pocket".to_owned())?;
    let expected_trap = 38.0 * 80.0 * 30.0;
    check(p.centroid[0] > 52.0 && p.centroid[2] < 40.0, "wrong pocket centroid")?;
    check(p.persistence_mm >= 25.0, "persistence too low")?;
    check(rel_err(p.volume_mm3, expected_trap) < 0.16, &format!("trap vol err: {}", rel_err(p.volume_mm3, expected_trap)))?;
    check(rel_err(p.volume_ml, p.volume_mm3 * 1e-3) < 1e-9, "ml conversion mismatch")?;
    let pruned = run_void(&shell, &ports, &[], &VoidConfig { persistence_mm: 50.0, ..cfg })?;
    check(pruned.drainable && pruned.trapped_drain_pockets.is_empty(), "persistence pruning failed")
}

#[test]
fn ceiling_baffle_creates_one_trapped_air_pocket() -> Result<(), String> {
    let mut shell = hollow_box([0.0, 0.0, 0.0], [100.0, 100.0, 100.0], [10.0, 10.0, 10.0], [90.0, 90.0, 90.0]);
    shell.extend(box_tris([48.0, 10.0, 60.0], [52.0, 90.0, 90.0], true));
    let ports = vec![
        VoidBoundaryPort { name: "bottom_drain".into(), position: [50.0, 50.0, 10.0], kind: PortKind::Drain },
        VoidBoundaryPort { name: "left_vent".into(), position: [25.0, 50.0, 90.0], kind: PortKind::Vent },
    ];
    let cfg = VoidConfig { gravity_dir: [0.0, 0.0, -1.0], cell_size: 4.0, persistence_mm: 2.0, fill_height: None };
    let r = run_void(&shell, &ports, &[], &cfg)?;
    check(r.drainable && !r.ventable, "expected drainable and unventable")?;
    check(r.trapped_drain_pockets.is_empty() && r.trapped_air_pockets.len() == 1, "expected 1 air pocket")?;
    let p = r.trapped_air_pockets.first().ok_or_else(|| "missing air pocket".to_owned())?;
    let expected_trap = 38.0 * 80.0 * 30.0;
    check(p.centroid[0] > 52.0 && p.centroid[2] > 60.0, "wrong air pocket centroid")?;
    check(p.extremum_height > p.saddle_height && p.persistence_mm >= 25.0, "wrong air heights")?;
    check(rel_err(p.volume_mm3, expected_trap) < 0.16, &format!("air vol err: {}", rel_err(p.volume_mm3, expected_trap)))
}

#[test]
fn immersed_probes_and_fill_curve_inversion() -> Result<(), String> {
    let shell = hollow_box([0.0, 0.0, 0.0], [100.0, 100.0, 100.0], [10.0, 10.0, 10.0], [90.0, 90.0, 90.0]);
    let block = ImmersionProbe { name: "sensor_block".into(), triangles: box_tris([20.0, 20.0, 20.0], [40.0, 40.0, 60.0], true) };
    let wheel = ImmersionProbe { name: "rotor_wheel".into(), triangles: cylinder_y_tris([65.0, 50.0, 40.0], 20.0, 10.0, 96) };
    let ports = vec![
        VoidBoundaryPort { name: "drain".into(), position: [50.0, 50.0, 10.0], kind: PortKind::Drain },
        VoidBoundaryPort { name: "vent".into(), position: [50.0, 50.0, 90.0], kind: PortKind::Vent },
    ];
    let cfg = VoidConfig { gravity_dir: [0.0, 0.0, -1.0], cell_size: 4.0, persistence_mm: 2.0, fill_height: Some(30.0) };
    let r = run_void(&shell, &ports, &[block, wheel], &cfg)?;
    check(r.probe_immersions.len() == 2, "expected 2 probes")?;
    let b = r.probe_immersions.first().ok_or_else(|| "missing block".to_owned())?;
    check(rel_err(b.total_volume_mm3, 16_000.0) < 1e-9, "block total vol")?;
    check(rel_err(b.immersed_volume_mm3, 4_000.0) < 1e-9, "block sub vol")?;
    check(rel_err(b.immersed_fraction, 0.25) < 1e-9, "block sub frac")?;
    check(rel_err(b.immersed_depth_mm, 10.0) < 1e-9, "block depth")?;
    check(rel_err(b.wetted_area_fraction, 0.30) < 1e-9, "block wetted frac")?;
    let w = r.probe_immersions.get(1).ok_or_else(|| "missing wheel".to_owned())?;
    let (rad, d) = (20.0_f64, 10.0_f64);
    let seg_area = rad * rad * ((rad - d) / rad).acos() - (rad - d) * (2.0 * rad * d - d * d).sqrt();
    let expected_cyl_frac = seg_area / (PI * rad * rad);
    check(rel_err(w.immersed_depth_mm, 10.0) < 1e-9, "wheel depth")?;
    check((w.immersed_fraction - expected_cyl_frac).abs() < 5e-3, "wheel sub frac")?;
    for pair in r.fill_curve.windows(2) {
        if let [p0, p1] = pair { check(p1.0 >= p0.0 && p1.1 >= p0.1, "fill curve not monotone")?; }
    }
    for h in [18.0_f64, 30.0, 50.0, 74.0] {
        let v = r.volume_at_height(h);
        let hb = r.height_for_volume(v).ok_or_else(|| "height_for_volume failed".to_owned())?;
        check((hb - h).abs() < 1e-6, "curve inversion mismatch")?;
    }
    check(r.height_for_volume(-1.0).is_none(), "negative vol must return None")?;
    check(r.height_for_volume(r.total_void_volume_mm3 + 10.0).is_none(), "overfill vol must return None")
}

#[test]
fn tilted_gravity_and_missing_port_and_validation() -> Result<(), String> {
    let shell = hollow_box([0.0, 0.0, 0.0], [100.0, 100.0, 100.0], [10.0, 10.0, 10.0], [90.0, 90.0, 90.0]);
    let cfg = VoidConfig { gravity_dir: [0.0, 0.0, -1.0], cell_size: 8.0, persistence_mm: 2.0, fill_height: None };
    let r = run_void(&shell, &[], &[], &cfg)?;
    check(!r.drainable && !r.ventable, "missing ports should trap")?;
    check(r.trapped_drain_pockets.len() == 1 && r.trapped_air_pockets.len() == 1, "expected 1 drain + 1 air")?;
    let tilted_ports = vec![
        VoidBoundaryPort { name: "high_drain".into(), position: [10.0, 50.0, 90.0], kind: PortKind::Drain },
        VoidBoundaryPort { name: "high_vent".into(), position: [90.0, 50.0, 90.0], kind: PortKind::Vent },
    ];
    let tilted_cfg = VoidConfig { gravity_dir: [0.5, 0.0, -0.866_025_4], cell_size: 8.0, persistence_mm: 2.0, fill_height: None };
    let tilted = run_void(&shell, &tilted_ports, &[], &tilted_cfg)?;
    check(!tilted.drainable && !tilted.trapped_drain_pockets.is_empty(), "tilted high drain should trap")?;
    check(analyze_void_topology(&[], &[], &[], &cfg).is_err(), "empty shell must err")?;
    check(analyze_void_topology(&shell, &[], &[], &VoidConfig { gravity_dir: [0.0, 0.0, 0.0], ..cfg }).is_err(), "zero g must err")?;
    check(analyze_void_topology(&shell, &[], &[], &VoidConfig { cell_size: 0.0, ..cfg }).is_err(), "zero cell must err")
}
