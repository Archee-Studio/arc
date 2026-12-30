use arc_kernel::solid::{Pose, V3};

use super::way::{WAYS, Way};

type Sides = [[Vec<Way>; 2]; 3];

pub(super) struct Frame {
    pub(super) back: Pose,
    pub(super) sides: Sides,
    pub(super) straight: bool,
}

impl Frame {
    pub(super) fn world() -> Self {
        Self {
            back: Pose::default(),
            sides: [
                [vec![Way::Left], vec![Way::Right]],
                [vec![Way::Front], vec![Way::Back]],
                [vec![Way::Bottom], vec![Way::Top]],
            ],
            straight: true,
        }
    }

    pub(super) fn sloped(face: &Pose) -> Self {
        let back = Pose::new(V3::default(), face.x, face.y);
        let mut sides: Sides = Default::default();
        let ways = [back.x, back.y, back.z];
        for (pair, way) in sides.iter_mut().zip(ways) {
            let [low, high] = pair;
            for side in WAYS {
                let lean = side.out().dot(way);
                if lean > 0.3 {
                    high.push(side);
                } else if lean < -0.3 {
                    low.push(side);
                }
            }
        }
        let [first, rest @ ..] = &mut sides;
        let level = rest
            .iter()
            .position(|pair| pair.first().is_some_and(|low| low.len() == 1));
        if let Some(level) = level {
            let own = rest.get(level).cloned().unwrap_or_default().concat();
            for (_, pair) in rest
                .iter_mut()
                .enumerate()
                .filter(|(index, _)| *index != level)
            {
                for side in pair.iter_mut() {
                    side.retain(|way| !own.contains(way));
                }
            }
        }
        *first = Default::default();
        Self {
            back,
            sides,
            straight: false,
        }
    }

    pub(super) fn tipped(&self, level: &Pose) -> Pose {
        let out = self.back.x;
        let up = [Way::Top, Way::Bottom, Way::Right, Way::Left, Way::Back, Way::Front]
            .into_iter()
            .map(Way::out)
            .fold(V3::Z, |best, way| if way.dot(out) > best.dot(out) + 1e-9 { way } else { best });
        let about = up.cross(out);
        let (sin, cos) = (about.size(), up.dot(out));
        let about = about.unit();
        let lean = |way: V3| way * cos + about.cross(way) * sin + about * (about.dot(way) * (1.0 - cos));
        let tilted = Pose::new(V3::default(), lean(level.x), lean(level.y));
        self.back.inverse().then(&tilted)
    }

    pub(super) fn find(&self, way: Way) -> Option<(usize, bool)> {
        self.sides
            .iter()
            .enumerate()
            .find_map(|(axis, [low, high])| {
                let here = low.contains(&way) || high.contains(&way);
                here.then(|| (axis, high.contains(&way)))
            })
    }

    pub(super) fn words(&self, axis: usize) -> (&'static str, &'static str) {
        let name = |side: &Vec<Way>| side.first().map_or("low", |way| way.name());
        let pair = self.sides.get(axis);
        pair.map_or(("low", "high"), |[low, high]| (name(low), name(high)))
    }
}
