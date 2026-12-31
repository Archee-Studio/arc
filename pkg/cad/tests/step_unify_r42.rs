use std::f64::consts::TAU;

use arc_cad::mcad::{emit_step_solids, parse_step, read_step};
use arc_kernel::mesh::{Skin, Surface};
use arc_kernel::solid::V3;

fn check(cond: bool, msg: String) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg) }
}

fn append_cyl(skin: &mut Skin, z0: f64, z1: f64, r: f64, segs: usize) {
    let base = skin.points.len();
    let n = f64::from(u32::try_from(segs).unwrap_or(1));
    for z in [z0, z1] {
        for j in 0..segs {
            let (sa, ca) = (TAU * f64::from(u32::try_from(j).unwrap_or(0)) / n).sin_cos();
            skin.points.push(V3::new(r * ca, r * sa, z));
        }
    }
    let s_bot = skin.surfaces.len();
    skin.surfaces.push(Surface::Plane {
        at: V3::new(0.0, 0.0, z0),
        normal: V3::new(0.0, 0.0, -1.0),
    });
    let s_top = skin.surfaces.len();
    skin.surfaces.push(Surface::Plane {
        at: V3::new(0.0, 0.0, z1),
        normal: V3::Z,
    });
    let s_cyl = skin.surfaces.len();
    skin.surfaces.push(Surface::Cylinder {
        at: V3::new(0.0, 0.0, z0),
        axis: V3::Z,
        radius: r,
    });
    for j in 1..segs.saturating_sub(1) {
        skin.faces.push([base, base + j + 1, base + j]);
        skin.on.push(s_bot);
        skin.faces.push([base + segs, base + segs + j, base + segs + j + 1]);
        skin.on.push(s_top);
    }
    for j in 0..segs {
        let j2 = (j + 1) % segs;
        skin.faces.push([base + j, base + j2, base + segs + j2]);
        skin.on.push(s_cyl);
        skin.faces.push([base + j, base + segs + j2, base + segs + j]);
        skin.on.push(s_cyl);
    }
}

fn append_tube(skin: &mut Skin, z0: f64, z1: f64, r_in: f64, r_out: f64, segs: usize) {
    let base = skin.points.len();
    let n = f64::from(u32::try_from(segs).unwrap_or(1));
    for &(z, r) in &[(z0, r_out), (z1, r_out), (z0, r_in), (z1, r_in)] {
        for j in 0..segs {
            let (sa, ca) = (TAU * f64::from(u32::try_from(j).unwrap_or(0)) / n).sin_cos();
            skin.points.push(V3::new(r * ca, r * sa, z));
        }
    }
    let s_bot = skin.surfaces.len();
    skin.surfaces.push(Surface::Plane { at: V3::new(0.0, 0.0, z0), normal: V3::new(0.0, 0.0, -1.0) });
    let s_top = skin.surfaces.len();
    skin.surfaces.push(Surface::Plane { at: V3::new(0.0, 0.0, z1), normal: V3::Z });
    let s_out = skin.surfaces.len();
    skin.surfaces.push(Surface::Cylinder { at: V3::new(0.0, 0.0, z0), axis: V3::Z, radius: r_out });
    let s_in = skin.surfaces.len();
    skin.surfaces.push(Surface::Cylinder { at: V3::new(0.0, 0.0, z0), axis: V3::Z, radius: r_in });
    let (b_out0, b_out1, b_in0, b_in1) = (base, base + segs, base + 2 * segs, base + 3 * segs);
    for j in 0..segs {
        let j2 = (j + 1) % segs;
        skin.faces.push([b_out0 + j, b_out0 + j2, b_out1 + j2]); skin.on.push(s_out);
        skin.faces.push([b_out0 + j, b_out1 + j2, b_out1 + j]); skin.on.push(s_out);
        skin.faces.push([b_in0 + j, b_in1 + j2, b_in0 + j2]); skin.on.push(s_in);
        skin.faces.push([b_in0 + j, b_in1 + j, b_in1 + j2]); skin.on.push(s_in);
        skin.faces.push([b_out0 + j, b_in0 + j2, b_out0 + j2]); skin.on.push(s_bot);
        skin.faces.push([b_out0 + j, b_in0 + j, b_in0 + j2]); skin.on.push(s_bot);
        skin.faces.push([b_out1 + j, b_out1 + j2, b_in1 + j2]); skin.on.push(s_top);
        skin.faces.push([b_out1 + j, b_in1 + j2, b_in1 + j]); skin.on.push(s_top);
    }
}

fn empty_skin() -> Skin {
    Skin { points: Vec::new(), faces: Vec::new(), on: Vec::new(), surfaces: Vec::new() }
}

fn count_entity(bytes: &[u8], name: &str) -> Result<usize, String> {
    let text = String::from_utf8(bytes.to_vec()).map_err(|e| e.to_string())?;
    let doc = parse_step(&text).map_err(|e| e.to_string())?;
    Ok(doc.entities.values().filter(|e| e.name == name).count())
}

#[test]
fn stacked_same_radius_cylinders_unify_to_single_solid() -> Result<(), String> {
    let mut skin = empty_skin();
    append_cyl(&mut skin, 0.0, 20.0, 10.0, 32);
    append_cyl(&mut skin, 20.0, 45.0, 10.0, 32);
    let bytes = emit_step_solids("cyl_stack", &[("stack".to_owned(), skin)])
        .map_err(|e| e.to_string())?;
    let solids = count_entity(&bytes, "MANIFOLD_SOLID_BREP")?;
    let cyls = count_entity(&bytes, "CYLINDRICAL_SURFACE")?;
    check(solids == 1, format!("expected 1 solid, got {solids}"))?;
    check(cyls == 1, format!("expected 1 cylinder face, got {cyls}"))?;
    let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    let read = read_step(&text).map_err(|e| e.to_string())?;
    check(read.parts.len() == 1, format!("expected 1 read part, got {}", read.parts.len()))?;
    let b = read.parts.first().and_then(|p| p.bounds).ok_or("missing bounds")?;
    check((b.min.z - 0.0).abs() < 1e-3, format!("min.z={}", b.min.z))?;
    check((b.max.z - 45.0).abs() < 1e-3, format!("max.z={}", b.max.z))?;
    Ok(())
}

#[test]
fn stepped_flange_and_barrel_unify_to_single_solid() -> Result<(), String> {
    let mut skin = empty_skin();
    append_cyl(&mut skin, 0.0, 8.0, 20.0, 32);
    append_cyl(&mut skin, 8.0, 38.0, 10.0, 32);
    let bytes = emit_step_solids("flange_barrel", &[("fb".to_owned(), skin)])
        .map_err(|e| e.to_string())?;
    let solids = count_entity(&bytes, "MANIFOLD_SOLID_BREP")?;
    check(solids == 1, format!("expected 1 solid, got {solids}"))?;
    let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    let read = read_step(&text).map_err(|e| e.to_string())?;
    let b = read.parts.first().and_then(|p| p.bounds).ok_or("missing bounds")?;
    check((b.min.z - 0.0).abs() < 1e-3, format!("min.z={}", b.min.z))?;
    check((b.max.z - 38.0).abs() < 1e-3, format!("max.z={}", b.max.z))?;
    check((b.max.x - 20.0).abs() < 0.1, format!("max.x={}", b.max.x))?;
    Ok(())
}

#[test]
fn concentric_tube_stack_unifies_to_single_solid() -> Result<(), String> {
    let mut skin = empty_skin();
    append_tube(&mut skin, 0.0, 15.0, 8.0, 16.0, 32);
    append_tube(&mut skin, 15.0, 40.0, 8.0, 12.0, 32);
    let bytes = emit_step_solids("tube_stack", &[("ts".to_owned(), skin)])
        .map_err(|e| e.to_string())?;
    let solids = count_entity(&bytes, "MANIFOLD_SOLID_BREP")?;
    check(solids == 1, format!("expected 1 solid, got {solids}"))?;
    Ok(())
}
