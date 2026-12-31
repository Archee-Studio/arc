use std::collections::BTreeSet;

use arc_cad::mcad::{emit_step_solids, parse_step, NamedSkin, STEP_SCHEMA_AP242};
use arc_kernel::mesh::Skin;
use arc_kernel::mesh::Surface;
use arc_kernel::solid::V3;

fn check(cond: bool, msg: String) -> Result<(), String> {
    if cond {
        Ok(())
    } else {
        Err(msg)
    }
}

fn box_skin(offset: V3, sx: f64, sy: f64, sz: f64) -> Skin {
    let corners = [
        V3::new(0.0, 0.0, 0.0),
        V3::new(sx, 0.0, 0.0),
        V3::new(sx, sy, 0.0),
        V3::new(0.0, sy, 0.0),
        V3::new(0.0, 0.0, sz),
        V3::new(sx, 0.0, sz),
        V3::new(sx, sy, sz),
        V3::new(0.0, sy, sz),
    ];
    let points = corners.iter().map(|&p| p + offset).collect();
    let faces = vec![
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [2, 3, 7],
        [2, 7, 6],
        [1, 2, 6],
        [1, 6, 5],
        [3, 0, 4],
        [3, 4, 7],
    ];
    let on = vec![0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5];
    let surfaces = vec![
        Surface::Plane {
            at: offset,
            normal: V3::new(0.0, 0.0, -1.0),
        },
        Surface::Plane {
            at: offset + V3::new(0.0, 0.0, sz),
            normal: V3::new(0.0, 0.0, 1.0),
        },
        Surface::Plane {
            at: offset,
            normal: V3::new(0.0, -1.0, 0.0),
        },
        Surface::Plane {
            at: offset + V3::new(0.0, sy, 0.0),
            normal: V3::new(0.0, 1.0, 0.0),
        },
        Surface::Plane {
            at: offset + V3::new(sx, 0.0, 0.0),
            normal: V3::new(1.0, 0.0, 0.0),
        },
        Surface::Plane {
            at: offset,
            normal: V3::new(-1.0, 0.0, 0.0),
        },
    ];
    Skin {
        points,
        faces,
        on,
        surfaces,
    }
}

fn facet_sphere_skin(n_lat: usize, n_lon: usize, radius: f64) -> Skin {
    let mut points = Vec::new();
    let mut faces = Vec::new();
    let mut on = Vec::new();
    let mut surfaces = Vec::new();
    points.push(V3::new(0.0, 0.0, -radius));
    for i in 1..n_lat {
        let lat_u = u32::try_from(i).unwrap_or(1);
        let lat_n = u32::try_from(n_lat).unwrap_or(2);
        let phi = -std::f64::consts::FRAC_PI_2
            + std::f64::consts::PI * (f64::from(lat_u) / f64::from(lat_n));
        let (sp, cp) = phi.sin_cos();
        for j in 0..n_lon {
            let lon_u = u32::try_from(j).unwrap_or(0);
            let lon_n = u32::try_from(n_lon).unwrap_or(1);
            let theta = std::f64::consts::TAU * (f64::from(lon_u) / f64::from(lon_n));
            let (st, ct) = theta.sin_cos();
            points.push(V3::new(radius * cp * ct, radius * cp * st, radius * sp));
        }
    }
    points.push(V3::new(0.0, 0.0, radius));
    let north = points.len() - 1;
    let mut push_tri = |a: usize, b: usize, c: usize| {
        let pa = points.get(a).copied().unwrap_or_default();
        let pb = points.get(b).copied().unwrap_or_default();
        let pc = points.get(c).copied().unwrap_or_default();
        let normal = (pb - pa).cross(pc - pa).unit();
        let idx = surfaces.len();
        surfaces.push(Surface::Plane { at: pa, normal });
        faces.push([a, b, c]);
        on.push(idx);
    };
    for j in 0..n_lon {
        let j2 = (j + 1) % n_lon;
        push_tri(0, 1 + j2, 1 + j);
    }
    for i in 0..n_lat.saturating_sub(2) {
        let r0 = 1 + i * n_lon;
        let r1 = 1 + (i + 1) * n_lon;
        for j in 0..n_lon {
            let j2 = (j + 1) % n_lon;
            push_tri(r0 + j, r0 + j2, r1 + j2);
            push_tri(r0 + j, r1 + j2, r1 + j);
        }
    }
    let last_ring = 1 + (n_lat.saturating_sub(2)) * n_lon;
    for j in 0..n_lon {
        let j2 = (j + 1) % n_lon;
        push_tri(last_ring + j, last_ring + j2, north);
    }
    Skin {
        points,
        faces,
        on,
        surfaces,
    }
}

fn check_no_dangling_refs(text: &str) -> Result<(), String> {
    let doc = parse_step(text).map_err(|err| err.to_string())?;
    for (id, entity) in &doc.entities {
        let bytes = entity.args.as_bytes();
        let mut i = 0_usize;
        let mut in_str = false;
        while i < bytes.len() {
            let b = bytes.get(i).copied().unwrap_or(0);
            if b == b'\'' {
                in_str = !in_str;
                i += 1;
                continue;
            }
            if !in_str && b == b'#' {
                let start = i + 1;
                let mut end = start;
                while end < bytes.len()
                    && bytes.get(end).copied().is_some_and(|c| c.is_ascii_digit())
                {
                    end += 1;
                }
                if end > start {
                    let num_s = entity.args.get(start..end).unwrap_or("");
                    let target = num_s.parse::<u64>().map_err(|err| err.to_string())?;
                    check(
                        doc.entities.contains_key(&target),
                        format!("entity #{id} ({}) references missing #{target}", entity.name),
                    )?;
                }
                i = end;
                continue;
            }
            i += 1;
        }
    }
    Ok(())
}

#[test]
fn emit_step_solids_dedups_and_instances_identical_parts() -> Result<(), String> {
    let mut parts: Vec<NamedSkin> = Vec::new();
    for i in 0..10_u32 {
        let x = f64::from(i) * 40.0;
        parts.push((format!("asm.bolt#{i}"), box_skin(V3::new(x, 0.0, 0.0), 12.0, 12.0, 30.0)));
    }
    let bytes_a = emit_step_solids("bolts", &parts).map_err(|err| err.to_string())?;
    let bytes_b = emit_step_solids("bolts", &parts).map_err(|err| err.to_string())?;
    check(bytes_a == bytes_b, "STEP output must be byte-deterministic".to_owned())?;

    let text = String::from_utf8(bytes_a).map_err(|err| err.to_string())?;
    check_no_dangling_refs(&text)?;
    let doc = parse_step(&text).map_err(|err| err.to_string())?;
    check(
        doc.header.schema == STEP_SCHEMA_AP242,
        format!("expected AP242 schema, got {}", doc.header.schema),
    )?;

    let mut solids = 0_usize;
    let mut occurrences = 0_usize;
    let mut transforms = 0_usize;
    let mut unique_dirs = BTreeSet::new();
    let mut dir_count = 0_usize;
    let mut unique_pts = BTreeSet::new();
    let mut pt_count = 0_usize;
    for entity in doc.entities.values() {
        match entity.name.as_str() {
            "MANIFOLD_SOLID_BREP" => solids += 1,
            "NEXT_ASSEMBLY_USAGE_OCCURRENCE" => occurrences += 1,
            "ITEM_DEFINED_TRANSFORMATION" => transforms += 1,
            "DIRECTION" => {
                dir_count += 1;
                let _ = unique_dirs.insert(entity.args.clone());
            }
            "CARTESIAN_POINT" => {
                pt_count += 1;
                let _ = unique_pts.insert(entity.args.clone());
            }
            _ => {}
        }
    }
    check(solids == 1, format!("expected 1 instanced solid prototype, got {solids}"))?;
    check(occurrences == 10, format!("expected 10 occurrences, got {occurrences}"))?;
    check(transforms == 10, format!("expected 10 transforms, got {transforms}"))?;
    check(
        dir_count == unique_dirs.len(),
        format!("duplicate DIRECTION entities: {dir_count} total vs {} unique", unique_dirs.len()),
    )?;
    check(
        pt_count == unique_pts.len(),
        format!("duplicate CARTESIAN_POINT entities: {pt_count} total vs {} unique", unique_pts.len()),
    )?;
    Ok(())
}

#[test]
fn emit_step_solids_tessellates_facet_heavy_solid_in_ap242() -> Result<(), String> {
    let gear_like = facet_sphere_skin(32, 36, 25.0);
    let parts = vec![("gear.faceted".to_owned(), gear_like)];
    let bytes = emit_step_solids("faceted_test", &parts).map_err(|err| err.to_string())?;
    let text = String::from_utf8(bytes).map_err(|err| err.to_string())?;
    check_no_dangling_refs(&text)?;
    let doc = parse_step(&text).map_err(|err| err.to_string())?;
    check(
        doc.header.schema == STEP_SCHEMA_AP242,
        format!("expected AP242 schema, got {}", doc.header.schema),
    )?;
    let has_coords = doc.entities.values().any(|e| e.name == "COORDINATES_LIST");
    let has_tf = doc.entities.values().any(|e| e.name == "TRIANGULATED_FACE");
    let has_ts = doc.entities.values().any(|e| e.name == "TESSELLATED_SOLID");
    let has_tsr = doc
        .entities
        .values()
        .any(|e| e.name == "TESSELLATED_SHAPE_REPRESENTATION");
    check(has_coords, "missing COORDINATES_LIST".to_owned())?;
    check(has_tf, "missing TRIANGULATED_FACE".to_owned())?;
    check(has_ts, "missing TESSELLATED_SOLID".to_owned())?;
    check(has_tsr, "missing TESSELLATED_SHAPE_REPRESENTATION".to_owned())?;
    Ok(())
}
