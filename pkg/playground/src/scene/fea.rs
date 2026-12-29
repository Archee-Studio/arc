use std::collections::BTreeMap;

use arc_cad::mcad::GlbExtraVal;
use arc_kernel::mesh::TriMesh;
use arc_sim::fea::{
    SolidFeaField, SurfaceMeshReport, analyze_surface_mesh, solve_solid_conforming_fea,
};

use crate::scene::paper::{FeaScalars, compute_clash_counts, is_shell_part, pack_part_extras};
use crate::scene::{ExtractedScene, ScenePart};

const MAX_FEA_PARTS: usize = 12;
const SCENE_FEA_CELLS: usize = 6;

#[derive(Debug)]
pub(crate) struct PartSceneAnalysis {
    pub(crate) surface: SurfaceMeshReport,
    pub(crate) fea: Option<SolidFeaField>,
    pub(crate) clashes: usize,
}

pub(crate) fn compute_stress_summary(scene: &ExtractedScene) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for part in scene.parts.iter().take(MAX_FEA_PARTS) {
        let total_force_n = compute_total_force_n(scene, &part.mesh);
        if let Ok(report) = solve_solid_conforming_fea(
            &part.name,
            &part.mesh,
            &part.material_name,
            total_force_n,
            SCENE_FEA_CELLS,
        ) && report.peak_von_mises_mpa.is_finite()
        {
            let _ = out.insert(part.name.clone(), report.peak_von_mises_mpa);
        }
    }
    out
}

pub(crate) fn compute_scene_analysis(scene: &ExtractedScene) -> Vec<PartSceneAnalysis> {
    let bodies = scene.to_assembly_bodies();
    let clash_counts = compute_clash_counts(&bodies);
    let mut out = Vec::with_capacity(scene.parts.len());
    for (idx, part) in scene.parts.iter().enumerate() {
        let surface = analyze_surface_mesh(&part.mesh);
        let fea = if idx < MAX_FEA_PARTS {
            let total_force_n = compute_total_force_n(scene, &part.mesh);
            solve_solid_conforming_fea(
                &part.name,
                &part.mesh,
                &part.material_name,
                total_force_n,
                SCENE_FEA_CELLS,
            )
            .ok()
        } else {
            None
        };
        let clashes = clash_counts.get(&part.name).copied().unwrap_or(0);
        out.push(PartSceneAnalysis {
            surface,
            fea,
            clashes,
        });
    }
    out
}

pub(crate) fn build_part_extras(
    part: &ScenePart,
    analysis: &PartSceneAnalysis,
) -> Vec<(String, GlbExtraVal)> {
    let scalars = match &analysis.fea {
        Some(field) => FeaScalars::from_field(field),
        None => FeaScalars::empty_for_material(&part.material_name),
    };
    let is_shell = is_shell_part(&part.name.to_ascii_lowercase());
    pack_part_extras(
        part.name.clone(),
        part.material_name.clone(),
        is_shell,
        scalars,
        &analysis.surface,
        analysis.clashes,
    )
}

fn compute_total_force_n(scene: &ExtractedScene, mesh: &TriMesh) -> f64 {
    let lx = mesh
        .aabb()
        .map_or(0.05, |aabb| aabb.extents().x.max(1e-3));
    scene
        .kinematics
        .joints
        .iter()
        .find_map(|j| j.torque_limit_nm)
        .map_or(500.0, |torque| (torque / lx).clamp(50.0, 50_000.0))
}
