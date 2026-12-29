use arc_kernel::solid::Pose;

#[derive(Clone, Copy, Debug)]
pub(super) struct Spot {
    pub(super) child: usize,
    pub(super) id: usize,
    pub(super) pose: Pose,
    pub(super) face: bool,
    pub(super) hub: Option<Pose>,
    pub(super) mirror: bool,
}

impl Spot {
    pub(super) fn seat(&self, base: &Pose, around: f64) -> Pose {
        let turn = Pose::about_x(around);
        self.hub.map_or_else(
            || base.then(&turn),
            |hub| hub.then(&turn).then(&hub.inverse()).then(base),
        )
    }
}

pub(super) fn axis(face: &Pose) -> Pose {
    Pose::new(face.at, -face.x, face.y)
}
