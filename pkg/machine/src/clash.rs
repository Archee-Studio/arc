use arc_kernel::geom::Transform3;
use arc_kernel::mesh::{
    AssemblyBody, AssemblyOrderReport, ClashFinding, DuplicatePlacement, MeshError, TriMesh,
    check_assembly_clashes, skin_of, solve_assembly_order,
};
use arc_kernel::solid::Body;
use rayon::prelude::*;

use crate::error::MachineError;
use crate::model::Design;

const METRES: f64 = 1e-3;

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

impl Design {
    pub fn solids(&self, bodies: &[Body]) -> Result<Solids, MachineError> {
        let made = bodies.par_iter().map(|body| {
            let skin = skin_of(body).map_err(|why| MachineError::Design(why.to_string()))?;
            Ok(AssemblyBody {
                name: body.path.clone(),
                part_type: String::new(),
                mesh: TriMesh::of_skin(&body.path, &skin, METRES).map_err(broken)?,
                pose: Transform3::IDENTITY,
                bends: false,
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
