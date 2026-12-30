mod held;

use std::f64::consts::{PI, TAU};

use arc_kernel::solid::{Body, V3};

use crate::error::MachineError;
use crate::gear::{Form, Gear, gears};
use crate::model::Design;
use crate::roll::{element, named};
use held::Held;

#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    pub a: String,
    pub b: String,
    pub teeth: (f64, f64),
    pub ratio: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spin {
    pub parts: Vec<String>,
    pub at: V3,
    pub axis: V3,
    pub speed: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Roll {
    pub path: String,
    pub count: f64,
    pub cage: f64,
    pub spin: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Motion {
    pub turning: Vec<Spin>,
    pub standing: Vec<String>,
    pub pairs: Vec<Pair>,
    pub rolls: Vec<Roll>,
    pub unsaid: Vec<String>,
    pub faults: Vec<String>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Mesh {
    pub a: usize,
    pub b: usize,
    pub ratio: f64,
    pub fits: bool,
}

struct Touch {
    out: [V3; 2],
    at: V3,
}

fn across(from: V3, to: V3, axis: V3) -> V3 {
    let gap = to - from;
    gap - axis * gap.dot(axis)
}

fn near(a: f64, b: f64, most: f64) -> bool {
    (a - b).abs() < most
}

fn parallel(a: &Gear, b: &Gear) -> Option<Touch> {
    if !near(a.axis().dot(b.axis()).abs(), 1.0, 1e-6) {
        return None;
    }
    let gap = across(a.middle(), b.middle(), a.axis());
    let along = (b.middle() - a.middle()).dot(a.axis());
    let wide = f64::midpoint(a.high - a.low, b.high - b.low);
    let meets = near(gap.size(), a.pitch + b.pitch, 0.6 * a.module) && along.abs() < 0.9 * wide;
    meets.then(|| Touch {
        out: [gap.unit(), -gap.unit()],
        at: a.middle() + a.axis() * (along / 2.0),
    })
}

fn conical(a: &Gear, b: &Gear) -> Option<Touch> {
    let cone = |gear: &Gear| match gear.form {
        Form::Bevel { apex, reach, cone, .. } => {
            let way = gear.axis() * reach.signum();
            Some((gear.pose.apply(V3::X * apex), way, cone))
        }
        _ => None,
    };
    let ((tip, one, left), (other, two, right)) = (cone(a)?, cone(b)?);
    let angle = one.dot(two).clamp(-1.0, 1.0).acos();
    if (tip - other).size() > a.module || !near(angle, left + right, 0.01) {
        return None;
    }
    let out = [across(V3::default(), two, one).unit(), across(V3::default(), one, two).unit()];
    Some(Touch { out, at: tip })
}

fn crossed(a: &Gear, b: &Gear) -> Option<Touch> {
    let (Form::Worm { .. }, Form::Wheel { .. }) = (&a.form, &b.form) else {
        return None;
    };
    let gap = across(a.middle(), b.middle(), a.axis());
    let square = near(a.axis().dot(b.axis()), 0.0, 1e-6);
    let level = gap.unit().dot(b.axis()).abs() < 0.01;
    let meets = square && level && near(gap.size(), a.pitch + b.pitch, 0.6 * a.module);
    meets.then(|| Touch {
        out: [gap.unit(), -gap.unit()],
        at: b.middle(),
    })
}

impl Gear {
    fn beside(&self, out: V3) -> V3 {
        match self.form {
            Form::Worm { .. } => self.axis(),
            _ => self.axis().cross(out),
        }
    }

    fn passed(&self, out: V3, at: V3) -> f64 {
        let way = self.pose.unturn(out);
        let angle = way.z.atan2(way.y) - self.turn;
        let x = self.pose.undo(at).x;
        match self.form {
            Form::Straight { rate, .. } => (angle - rate * x) * self.teeth / TAU,
            Form::Worm { along, .. } => (x - along * angle) / (PI * self.module),
            Form::Bevel { .. } | Form::Wheel { .. } => angle * self.teeth / TAU,
        }
    }

    fn shift(&mut self, pitches: f64) {
        self.turn += match self.form {
            Form::Worm { along, .. } => pitches * PI * self.module / along,
            _ => -pitches * TAU / self.teeth,
        };
    }
}

pub(crate) fn meshed(gears: &mut [Gear]) -> Vec<Mesh> {
    let mut out = Vec::new();
    let mut set = vec![false; gears.len()];
    for first in 0..gears.len() {
        for second in 0..gears.len() {
            let (Some(a), Some(b)) = (gears.get(first), gears.get(second)) else {
                continue;
            };
            if a.body == b.body || !near(a.module, b.module, 0.01 * a.module) {
                continue;
            }
            let touch = match (&a.form, &b.form) {
                (Form::Straight { .. }, Form::Straight { .. }) if first < second => parallel(a, b),
                (Form::Bevel { .. }, Form::Bevel { .. }) if first < second => conical(a, b),
                _ => crossed(a, b),
            };
            let Some(Touch { out: [one, two], at }) = touch else {
                continue;
            };
            let sense = a.beside(one).dot(b.beside(two)).signum();
            let ratio = match a.form {
                Form::Worm { along, .. } => -sense * along / b.pitch,
                _ => sense * a.teeth / b.teeth,
            };
            let fits = match (&a.form, &b.form) {
                (Form::Straight { rate: one, .. }, Form::Straight { rate: two, .. }) => {
                    let same = sense * a.axis().dot(b.axis()).signum();
                    near(one * a.pitch, two * b.pitch * same, 0.01)
                }
                _ => true,
            };
            let (here, there) = (a.passed(one, at), b.passed(two, at));
            let free = set.get(second) == Some(&true);
            let (index, by) = if free {
                (first, sense.mul_add(there + 0.5, -here))
            } else {
                (second, sense.mul_add(here + 0.5, -there))
            };
            if let Some(gear) = gears.get_mut(index) {
                gear.shift(by);
            }
            for index in [first, second] {
                if let Some(done) = set.get_mut(index) {
                    *done = true;
                }
            }
            out.push(Mesh {
                a: first,
                b: second,
                ratio,
                fits,
            });
        }
    }
    out
}

fn rolling(design: &Design, bodies: &[Body]) -> Vec<Roll> {
    let every = bodies.iter().flat_map(|body| {
        body.leaves.iter().filter_map(move |leaf| {
            let found = element(design, leaf)?;
            let share = found.size * 2.0 * found.slope.cos() / (2.0 * found.circle);
            Some(Roll {
                path: named(body, leaf),
                count: found.count,
                cage: (1.0 - share) / 2.0,
                spin: found.circle / (2.0 * found.size) * share.mul_add(-share, 1.0),
            })
        })
    });
    every.collect()
}

impl Motion {
    pub(crate) fn runs(&self, [one, two]: &[String; 2]) -> Result<(), MachineError> {
        let holds = |body: &str, gear: &str| {
            let body = body.split('#').next().unwrap_or_default();
            gear.strip_prefix(body).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        let same = |pair: &&Pair| {
            (holds(&pair.a, one) && holds(&pair.b, two)) || (holds(&pair.a, two) && holds(&pair.b, one))
        };
        if self.pairs.iter().any(|pair| same(&pair)) {
            return Ok(());
        }
        Err(MachineError::Design(format!(
            "`{one}` and `{two}` do not mesh where they stand; the tips of two bevel gears meet in one point and their cones add up to the angle between the shafts, and a worm crosses its wheel at a right angle, half of both pitch diameters away, all with one module"
        )))
    }

    pub(crate) fn of(design: &Design, bodies: &[Body]) -> Self {
        let mut gears = gears(design, bodies);
        let meshes = meshed(&mut gears);
        let held = Held::read(design, bodies);
        let name = |index: usize| bodies.get(index).map_or_else(String::new, |one| one.path.clone());
        let mut turning: Vec<(usize, Spin)> = Vec::new();
        let axes = gears.iter().map(|gear| (held.group(gear.body), gear.middle(), gear.axis()));
        for (group, at, axis) in axes.chain(held.rings()) {
            if !held.stands(group) && !turning.iter().any(|(known, _)| *known == group) {
                let parts = held.names(group);
                turning.push((group, Spin { parts, at, axis, speed: None }));
            }
        }
        let home = |gear: &Gear| {
            let group = held.group(gear.body);
            let (index, (_, spin)) =
                turning.iter().enumerate().find(|(_, (known, _))| *known == group)?;
            Some((index, spin.axis.dot(gear.axis()).signum()))
        };
        let links: Vec<(usize, usize, f64)> = meshes
            .iter()
            .filter_map(|mesh| {
                let ((a, one), (b, two)) = (home(gears.get(mesh.a)?)?, home(gears.get(mesh.b)?)?);
                Some((a, b, mesh.ratio * one * two))
            })
            .collect();
        let mut speeds: Vec<Option<f64>> = vec![None; turning.len()];
        if let Some(first) = links.first().and_then(|link| speeds.get_mut(link.0)) {
            *first = Some(1.0);
        }
        for _ in 0..links.len() {
            for (a, b, ratio) in &links {
                let pair = (speeds.get(*a).copied().flatten(), speeds.get(*b).copied().flatten());
                let (index, speed) = match pair {
                    (Some(speed), None) => (*b, speed * ratio),
                    (None, Some(speed)) => (*a, speed / ratio),
                    _ => continue,
                };
                if let Some(slot) = speeds.get_mut(index) {
                    *slot = Some(speed);
                }
            }
        }
        for ((_, spin), speed) in turning.iter_mut().zip(speeds) {
            spin.speed = speed;
        }
        let faults = meshes.iter().filter(|mesh| !mesh.fits).filter_map(|mesh| {
            let (a, b) = (gears.get(mesh.a)?, gears.get(mesh.b)?);
            Some(format!(
                "the teeth of `{}` and `{}` cut into each other: two gears side by side lean opposite ways by the same angle",
                name(a.body),
                name(b.body)
            ))
        });
        let faults = faults.collect();
        let pairs = meshes.iter().filter_map(|mesh| {
            let (a, b) = (gears.get(mesh.a)?, gears.get(mesh.b)?);
            Some(Pair {
                a: name(a.body),
                b: name(b.body),
                teeth: (a.teeth, b.teeth),
                ratio: mesh.ratio,
            })
        });
        let moves: Vec<usize> = turning.iter().map(|(group, _)| *group).collect();
        Self {
            pairs: pairs.collect(),
            faults,
            rolls: rolling(design, bodies),
            standing: held.standing(),
            unsaid: held.unsaid(&moves),
            turning: turning.into_iter().map(|(_, spin)| spin).collect(),
        }
    }
}
