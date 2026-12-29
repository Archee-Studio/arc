use arc_sim::{
    ElasticMaterial, FixedConstraint, NodalLoad, StaticFeaCase, StaticFeaReport, TetMesh3D,
    solve_tet4_static,
};

use crate::error::DriveError;
use crate::scene::ExtractedScene;

pub(crate) struct FeaRunSummary {
    pub report: StaticFeaReport,
    pub note: String,
}

pub(crate) fn run_static_fea(
    pkg: &str,
    scene: &ExtractedScene,
) -> Result<FeaRunSummary, DriveError> {
    let (ext_x, ext_y, ext_z, mat_name, note) = if let Some(first) = scene.parts.first() {
        let aabb = first.mesh.aabb()?;
        let ext = aabb.extents();
        let lx = ext.x.max(1e-3);
        let ly = ext.y.max(1e-3);
        let lz = ext.z.max(1e-3);
        (
            lx,
            ly,
            lz,
            first.material_name.clone(),
            format!("tet4 bbox proxy of `{}` ({:.1}x{:.1}x{:.1} mm)", first.name, lx * 1000.0, ly * 1000.0, lz * 1000.0),
        )
    } else {
        (
            0.1,
            0.05,
            0.02,
            "steel".to_owned(),
            "tet4 fallback box proxy (100.0x50.0x20.0 mm; no solid body in source)".to_owned(),
        )
    };
    let material = elastic_material(&mat_name);
    let mesh = TetMesh3D::make_box_tet_mesh(ext_x, ext_y, ext_z, 4, 2, 2)?;
    let tol = ext_x.min(ext_y).min(ext_z) * 1e-6;
    let mut fixed = Vec::new();
    let mut tip_nodes = Vec::new();
    for (idx, &[x, _, _]) in mesh.nodes.iter().enumerate() {
        if x <= tol {
            fixed.push(FixedConstraint {
                node_index: idx,
                fix_x: true,
                fix_y: true,
                fix_z: true,
            });
        } else if (x - ext_x).abs() <= tol {
            tip_nodes.push(idx);
        }
    }
    let total_force_n = scene
        .kinematics
        .joints
        .iter()
        .find_map(|j| j.torque_limit_nm)
        .map_or(1000.0, |torque| (torque / ext_x).clamp(100.0, 50_000.0));
    let count_f = f64::from(u32::try_from(tip_nodes.len().max(1)).unwrap_or(1));
    let per_node_n = -total_force_n / count_f;
    let loads: Vec<NodalLoad> = tip_nodes
        .into_iter()
        .map(|node_index| NodalLoad {
            node_index,
            force_n: [0.0, 0.0, per_node_n],
        })
        .collect();
    let case = StaticFeaCase {
        name: pkg.to_owned(),
        mesh,
        material,
        fixed,
        loads,
    };
    let report = solve_tet4_static(&case)?;
    Ok(FeaRunSummary { report, note })
}

fn elastic_material(raw: &str) -> ElasticMaterial {
    let key: String = raw
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if key.contains("6061") || key.contains("7075") || key.contains("alum") {
        ElasticMaterial {
            name: raw.to_owned(),
            youngs_modulus_pa: 69.0e9,
            poisson_ratio: 0.33,
            yield_strength_pa: 276.0e6,
            density_kg_m3: 2700.0,
        }
    } else if key.contains("gx15") || key.contains("castiron") || key.contains("gg") {
        ElasticMaterial {
            name: raw.to_owned(),
            youngs_modulus_pa: 110.0e9,
            poisson_ratio: 0.26,
            yield_strength_pa: 200.0e6,
            density_kg_m3: 7200.0,
        }
    } else if key.contains("cusn") || key.contains("bronze") || key.contains("brass") {
        ElasticMaterial {
            name: raw.to_owned(),
            youngs_modulus_pa: 100.0e9,
            poisson_ratio: 0.34,
            yield_strength_pa: 220.0e6,
            density_kg_m3: 8800.0,
        }
    } else if key.contains("ti6") || key.contains("titanium") {
        ElasticMaterial {
            name: raw.to_owned(),
            youngs_modulus_pa: 114.0e9,
            poisson_ratio: 0.34,
            yield_strength_pa: 880.0e6,
            density_kg_m3: 4430.0,
        }
    } else {
        ElasticMaterial {
            name: if raw.trim().is_empty() { "steel".to_owned() } else { raw.to_owned() },
            youngs_modulus_pa: 205.0e9,
            poisson_ratio: 0.29,
            yield_strength_pa: 370.0e6,
            density_kg_m3: 7850.0,
        }
    }
}
