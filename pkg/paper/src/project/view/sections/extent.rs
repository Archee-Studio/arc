use arc_kernel::solid::{Body, Box3};

pub(crate) fn solid(bodies: &[Body], target: &str) -> Option<Box3> {
    let own = |body: &&Body| {
        let rest = body.path.strip_prefix(target);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '#']))
    };
    let each = bodies.iter().filter(own).filter_map(Body::bounds);
    each.reduce(|a, b| a.joined(&b))
}
