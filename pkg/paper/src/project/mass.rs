use crate::{place, tallied};
use arc_kernel::mesh::weigh;
use arc_machine::{Design, density};
use arc_kernel::solid::Body;

fn total(design: &Design, bodies: &[Body]) -> Option<f64> {
    let mut sum = 0.0;
    for body in bodies {
        sum += density(&design.root, &body.path)? * weigh(body).ok()?.volume;
    }
    Some(sum)
}

pub(crate) fn fill(design: &mut Design, bodies: &[Body]) {
    if place(design, "mass") {
        let mass = total(design, bodies);
        tallied(design, None, mass);
    }
}
