use arc_solid::{Pose, V3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    Left,
    Right,
    Front,
    Back,
    Bottom,
    Top,
}

pub(crate) const WAYS: [Way; 6] = [
    Way::Front,
    Way::Back,
    Way::Left,
    Way::Right,
    Way::Top,
    Way::Bottom,
];

pub(super) const AXES: [V3; 3] = [V3::X, V3::Y, V3::Z];

impl Way {
    pub(crate) fn named(name: &str) -> Option<Self> {
        WAYS.into_iter().find(|way| way.name() == name)
    }

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Front => "front",
            Self::Back => "back",
            Self::Bottom => "bottom",
            Self::Top => "top",
        }
    }

    pub(crate) const fn axis(self) -> usize {
        match self {
            Self::Left | Self::Right => 0,
            Self::Front | Self::Back => 1,
            Self::Bottom | Self::Top => 2,
        }
    }

    pub(crate) const fn high(self) -> bool {
        matches!(self, Self::Right | Self::Back | Self::Top)
    }

    pub(super) const fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Front => Self::Back,
            Self::Back => Self::Front,
            Self::Bottom => Self::Top,
            Self::Top => Self::Bottom,
        }
    }

    pub(crate) fn out(self) -> V3 {
        let way = unit(self.axis());
        if self.high() { way } else { -way }
    }

    pub(super) fn facing(way: V3) -> Option<Self> {
        WAYS.into_iter().find(|own| own.out().dot(way) > 1.0 - 1e-9)
    }

    pub(crate) fn pose(self) -> Pose {
        let across = match self {
            Self::Right => V3::Y,
            Self::Left => -V3::Y,
            Self::Back => -V3::X,
            Self::Front | Self::Top | Self::Bottom => V3::X,
        };
        Pose::new(V3::default(), self.out(), across)
    }
}

pub(super) fn unit(axis: usize) -> V3 {
    AXES.get(axis).copied().unwrap_or_default()
}

pub(super) fn at(p: V3, axis: usize) -> f64 {
    unit(axis).dot(p)
}

pub(super) fn set(p: V3, axis: usize, value: f64) -> V3 {
    p + unit(axis) * (value - at(p, axis))
}

pub(super) fn listed(ways: &[Way]) -> String {
    let names: Vec<&str> = ways.iter().map(|way| way.name()).collect();
    names.join(", ")
}
