use arc_kernel::geom::Transform3;
use arc_kernel::mesh::{
    AssemblyBody, AssemblyOrderReport, ClashFinding, DuplicatePlacement, MeshError, TriMesh,
    check_assembly_clashes, skin_of, solve_assembly_order,
};
use arc_kernel::solid::Body;
use rayon::prelude::*;

use crate::error::MachineError;
use crate::model::{Design, Node};

const METRES: f64 = 1e-3;
const FLEX_MATERIALS: [&str; 15] = [
    "rubber",
    "elastomer",
    "nbr",
    "fkm",
    "viton",
    "epdm",
    "silicone",
    "neoprene",
    "polyurethane",
    "v-belt",
    "belt",
    "gasket",
    "o-ring",
    "oring",
    "packing",
];
const FLEX_LEAVES: [&str; 7] = [
    "belt",
    "v_belt",
    "v-belt",
    "gasket",
    "oring",
    "o_ring",
    "packing",
];

#[derive(Clone, Debug, Default)]
pub struct Solids {
    pub bodies: Vec<AssemblyBody>,
    shared: Vec<Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clashes {
    pub met: Vec<ClashFinding>,
    pub stated: Vec<ClashFinding>,
    pub twins: Vec<DuplicatePlacement>,
}

fn broken(why: MeshError) -> MachineError {
    MachineError::Design(why.to_string())
}

fn is_flexible_part(root: &Node, path: &str, part_type: &str) -> bool {
    if let Some(mat) = root.stated(path, "material") {
        let low = mat.to_ascii_lowercase();
        if FLEX_MATERIALS.iter().any(|kw| low.contains(kw)) {
            return true;
        }
    }
    let pt_low = part_type.to_ascii_lowercase();
    if FLEX_MATERIALS.iter().any(|kw| pt_low.contains(kw)) {
        return true;
    }
    let bare = path.split('#').next().unwrap_or(path);
    let leaf = bare.rsplit('.').next().unwrap_or(bare).to_ascii_lowercase();
    FLEX_LEAVES.iter().any(|kw| leaf == *kw)
}

impl Design {
    pub fn solids(&self, bodies: &[Body]) -> Result<Solids, MachineError> {
        let made = bodies.par_iter().map(|body| {
            let skin = skin_of(body).map_err(|why| MachineError::Design(why.to_string()))?;
            let part_type = self.root.stated(&body.path, "part_type").unwrap_or_default();
            let bends = is_flexible_part(&self.root, &body.path, &part_type);
            Ok(AssemblyBody {
                name: body.path.clone(),
                part_type,
                mesh: TriMesh::of_skin(&body.path, &skin, METRES).map_err(broken)?,
                pose: Transform3::IDENTITY,
                bends,
            })
        });
        Ok(Solids {
            bodies: made.collect::<Result<_, MachineError>>()?,
            shared: self.stated(bodies),
        })
    }
}

impl Solids {
    pub fn clashes(&self, clear_mm: f64) -> Result<Clashes, MachineError> {
        let found = check_assembly_clashes(&self.bodies, clear_mm * METRES).map_err(broken)?;
        let (stated, met) = found.clashes.into_iter().partition(|clash| clash.stated(&self.shared));
        Ok(Clashes { met, stated, twins: found.duplicates })
    }

    pub fn order(&self, most: Option<usize>) -> Result<AssemblyOrderReport, MachineError> {
        solve_assembly_order(&self.bodies, most, &self.shared).map_err(broken)
    }
}
