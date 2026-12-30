use arc_kernel::solid::{Pose, V3};

use crate::value::{Quantity, Value};

use super::Placer;
use super::fields::Fields;
use super::orient::about_z;
use super::spot::Spot;
use super::things::Things;
use super::types::{Found, Join, Link, Placed, Wrong, join_chain, join_host, path_text};

const NEAR: f64 = 0.02;

#[derive(Clone, Debug)]
struct Wheel {
    name: String,
    path: String,
    child: usize,
    pose: Pose,
    middle: f64,
    width: f64,
    module: f64,
    teeth: f64,
    helix: f64,
    level: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Mesh {
    wheel: Wheel,
    pinion: Wheel,
    link: Link,
}

fn long(size: f64) -> Value {
    Value::Number(Quantity::length((size * 1000.0).round() / 1000.0))
}

fn turned(angle: f64) -> String {
    format!("{} deg", (angle.to_degrees() * 1000.0).round() / 1000.0)
}

impl Mesh {
    pub(super) fn corner(&self) -> Option<[String; 2]> {
        let level = self.wheel.level && self.pinion.level;
        (!level).then(|| [self.wheel.path.clone(), self.pinion.path.clone()])
    }

    fn distance(&self) -> f64 {
        let (one, two) = (&self.wheel, &self.pinion);
        one.module * (one.teeth + two.teeth) / (2.0 * one.helix.cos())
    }

    fn sizes(&self) -> String {
        let (one, two) = (&self.pinion, &self.wheel);
        let lean = if one.helix.abs() > 1e-9 {
            format!(" at a helix of {}", turned(one.helix.abs()))
        } else {
            String::new()
        };
        format!("{} and {} teeth of module {}{lean}", one.teeth, two.teeth, long(one.module))
    }

    fn agree(&self) -> Found<()> {
        let (one, two) = (&self.wheel, &self.pinion);
        let names = format!("`{}` and `{}` cannot run together", one.name, two.name);
        if (one.module - two.module).abs() > 1e-6 {
            return Err(Wrong::new(
                format!("{names}: their modules are {} and {}", long(one.module), long(two.module)),
                "give both the same module",
            ));
        }
        if one.level && two.level && (one.helix + two.helix).abs() > 1e-6 {
            return Err(Wrong::new(
                format!("{names}: their helix is {} and {}", turned(one.helix), turned(two.helix)),
                format!("side by side they lean opposite ways: helix = {} for `{}`", turned(-two.helix), one.name),
            ));
        }
        Ok(())
    }

    fn stands(&self, placed: &Placed) -> Found<()> {
        let at = |wheel: &Wheel| {
            let child = placed.children.get(wheel.child)?;
            let pose = child.poses.first()?.then(&wheel.pose);
            Some((pose.apply(V3::X * wheel.middle), pose.x))
        };
        let (Some((from, axis)), Some((to, other))) = (at(&self.pinion), at(&self.wheel)) else {
            return Ok(());
        };
        let names = format!("`{}` and `{}`", self.wheel.name, self.pinion.name);
        if axis.cross(other).size() > 1e-6 {
            return Err(Wrong::new(
                format!("the shafts of {names} are not parallel"),
                "gears made with `gear` run side by side; a bevel or worm pair turns a corner",
            ));
        }
        let gap = to - from;
        let along = gap.dot(axis);
        let (far, need) = ((gap - axis * along).size(), self.distance());
        if (far - need).abs() > NEAR * self.pinion.module {
            let way = if far < need { "further apart" } else { "closer" };
            return Err(Wrong::new(
                format!("{names} stand {} apart, but {} need {}", long(far), self.sizes(), long(need)),
                format!("put the shafts {} {way}, or change the module, the teeth or the helix", long((far - need).abs())),
            ));
        }
        if along.abs() >= f64::midpoint(self.wheel.width, self.pinion.width) {
            return Err(Wrong::new(
                format!("{names} pass each other: their middles stand {} apart along the shafts", long(along.abs())),
                "move one along its shaft",
            ));
        }
        Ok(())
    }
}

impl Placer<'_> {
    fn toothed(&self, id: usize, pose: Pose) -> Found<Option<(usize, Pose)>> {
        let entry = self.entry(id)?;
        let has = |name: &str| entry.fact(name).and_then(Value::number).is_some();
        if has("module") && (has("teeth") || has("starts")) {
            return Ok(Some((id, pose)));
        }
        if entry.solid {
            return Ok(None);
        }
        for child in &self.place(id)?.children {
            let Some(own) = child.poses.first() else {
                continue;
            };
            if let Some(found) = self.toothed(child.id, pose.then(own))? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    fn wheel(&self, spot: &Spot, path: &[String]) -> Found<Wheel> {
        let name = path_text(path);
        let none = || {
            Wrong::new(
                format!("`{name}` has no teeth, so it cannot mesh"),
                "name two gears: join wheel on pinion { mesh = true }",
            )
        };
        if spot.face {
            return Err(none());
        }
        let (id, pose) = self.toothed(spot.id, spot.pose)?.ok_or_else(none)?;
        let entry = self.entry(id)?;
        let size = |key: &str| Some(entry.fact(key)?.number()?.base);
        let span = self.bounds(id)?.ok_or_else(none)?;
        let level = size("teeth").is_some() && size("cone").is_none() && size("starts").is_none();
        Ok(Wheel {
            name,
            path: entry.path.clone(),
            child: spot.child,
            pose,
            middle: f64::midpoint(span.low.x, span.high.x),
            width: span.high.x - span.low.x,
            module: size("module").unwrap_or(0.0),
            teeth: size("teeth").unwrap_or(0.0),
            helix: size("helix").unwrap_or(0.0),
            level,
        })
    }

    pub(super) fn mesh(
        &self,
        id: usize,
        join: &Join,
        fields: &Fields,
        things: &Things,
        placed: &mut Placed,
    ) -> Found<()> {
        let chain = join_chain(join);
        let (Some((_, path)), [mover]) = (join_host(join), chain.as_slice()) else {
            return Err(Wrong::new(
                "`mesh` needs the two gears",
                "write join wheel on pinion { mesh = true }",
            ));
        };
        let wheel = self.wheel(&self.spot(id, mover, things)?, mover)?;
        let pinion = self.wheel(&self.spot(id, &path, things)?, &path)?;
        if wheel.child == pinion.child {
            return Err(Wrong::new(
                format!("`{}` and `{}` are in one part, where they cannot turn", wheel.name, pinion.name),
                "put each on its own shaft",
            ));
        }
        placed.meets.push(vec![wheel.path.clone(), pinion.path.clone()]);
        let link = Link {
            mover: wheel.child,
            host: pinion.child,
            host_label: Some(pinion.name.clone()),
            poses: Vec::new(),
            shifts: Vec::new(),
        };
        let mut mesh = Mesh { wheel, pinion, link };
        mesh.agree()?;
        let first = |index: usize| fields.list(index).first().copied().unwrap_or(0.0);
        let (sin, cos) = first(3).sin_cos();
        let far = mesh.distance();
        let to = V3::new(mesh.pinion.middle + first(0), far * cos, far * sin);
        let turn = if fields.flip { about_z(std::f64::consts::PI) } else { Pose::default() };
        let back = mesh.wheel.pose.then(&Pose::shift(V3::X * mesh.wheel.middle)).inverse();
        mesh.link.poses = vec![mesh.pinion.pose.then(&Pose::shift(to)).then(&turn).then(&back)];
        placed.meshes.push(mesh);
        Ok(())
    }

    pub(super) fn paired(placed: &Placed, links: &mut Vec<Link>) -> Found<()> {
        let mut group: Vec<usize> = (0..placed.children.len()).collect();
        let mut unite = |one: usize, two: usize| {
            let (Some(from), Some(to)) = (group.get(one).copied(), group.get(two).copied()) else {
                return false;
            };
            for slot in group.iter_mut().filter(|slot| **slot == from) {
                *slot = to;
            }
            from != to
        };
        for link in links.iter() {
            let _ = unite(link.mover, link.host);
        }
        for stand in &placed.stands {
            for host in &stand.hosts {
                let _ = unite(stand.mover.child, host.spot.child);
            }
        }
        for mesh in &placed.meshes {
            if !unite(mesh.wheel.child, mesh.pinion.child) {
                continue;
            }
            if !mesh.wheel.level || !mesh.pinion.level {
                return Err(Wrong::new(
                    format!("`{}` and `{}` turn a corner, so `mesh` cannot place them", mesh.wheel.name, mesh.pinion.name),
                    "join both shafts to the housing or to each other; `mesh` then says that the two run together",
                ));
            }
            links.push(mesh.link.clone());
        }
        Ok(())
    }

    pub(super) fn run_together(placed: &Placed) -> Found<()> {
        let mut level = placed.meshes.iter().filter(|mesh| mesh.wheel.level && mesh.pinion.level);
        level.try_for_each(|mesh| mesh.stands(placed))
    }
}
