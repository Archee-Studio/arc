use arc_kernel::solid::{Box3, Pose, V3};
use arc_machine::{Machine, Node};
use arc_paper::flip::Reel;

const NEAR: f64 = 1e-3;

pub(super) struct Thing<'a> {
    pub node: &'a Node,
    pub cuts: Vec<&'a Node>,
    pub on: Vec<String>,
    pub needs: Vec<usize>,
    pub room: Option<Box3>,
    pub sides: Vec<(String, V3)>,
}

impl Thing<'_> {
    pub(super) fn names(&self) -> Vec<String> {
        let own = std::iter::once(&self.node.path);
        own.chain(self.cuts.iter().map(|cut| &cut.path)).cloned().collect()
    }
}

pub(super) fn bare(path: &str) -> &str {
    path.split('#').next().unwrap_or(path)
}

pub(super) fn under(path: &str, prefix: &str) -> bool {
    path.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '#']))
}

pub(super) fn strip_root<'a>(root: &Node, path: &'a str) -> &'a str {
    path.strip_prefix(root.path.as_str())
        .map_or(path, |rest| rest.trim_start_matches('.'))
}

fn owns(node: &Node) -> bool {
    !node.pieces.is_empty() || node.nodes.iter().any(|child| (child.solid || child.fused) && !child.cut)
}

pub(super) fn above(path: &str) -> impl Iterator<Item = &str> {
    path.char_indices().rev().filter(|(_, one)| *one == '.').filter_map(|(at, _)| path.get(..at))
}

fn inside_part(root: &Node, path: &str) -> bool {
    above(path)
        .filter(|up| *up != root.path)
        .any(|up| root.find(strip_root(root, up)).is_some_and(owns))
}

fn room(machine: &Machine, path: &str) -> Option<Box3> {
    let leaves = machine.bodies.iter().flat_map(|body| &body.leaves);
    let mine = leaves.filter(|leaf| !leaf.cut && under(&leaf.path, path));
    mine.map(|leaf| leaf.bounds).reduce(|all, one| all.joined(&one))
}

pub(super) fn centre_of(room: Box3) -> V3 {
    (room.low + room.high) * 0.5
}

pub(super) fn stand(root: &Node, path: &str) -> Pose {
    let mut node = root;
    let mut pose = Pose::default();
    for name in strip_root(root, path).split('.').filter(|name| !name.is_empty()) {
        let Some(next) = node.nodes.iter().find(|child| child.name == name) else {
            break;
        };
        pose = next.poses.first().map_or(pose, |own| pose.then(own));
        node = next;
    }
    pose
}

fn hosts(root: &Node, path: &str) -> Vec<String> {
    let mut found = Vec::new();
    for owner in root.walk() {
        let full = |name: &String| format!("{}.{name}", owner.path);
        for join in &owner.joins {
            if join.targets.iter().any(|name| bare(&full(name)) == path) {
                found.extend(join.hosts.iter().map(full));
            }
        }
    }
    found
}

fn facing(root: &Node, hosts: &[String]) -> Option<V3> {
    hosts.iter().find_map(|host| {
        let (of, name) = host.rsplit_once('.')?;
        let node = root.find(strip_root(root, bare(of)))?;
        let face = arc_machine::face(node, name)?;
        Some(stand(root, bare(of)).turn(face.x))
    })
}

fn main_way(v: V3) -> Option<V3> {
    let sizes = [(v.x, V3::X), (v.y, V3::Y), (v.z, V3::Z)];
    let (size, axis) = sizes.into_iter().max_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))?;
    (size.abs() > NEAR).then_some(axis * size.signum())
}

pub(super) fn all<'m>(machine: &'m Machine, reel: &Reel<'_>) -> Vec<Thing<'m>> {
    let design = &machine.design;
    let root = &design.root;
    let mut found: Vec<Thing<'m>> = Vec::new();
    let mut loose: Vec<(&'m Node, Option<String>)> = Vec::new();
    let thing = |node, on| Thing { node, cuts: Vec::new(), on, needs: Vec::new(), room: None, sides: Vec::new() };
    for step in &design.order {
        let path = bare(&step.path);
        let Some(node) = root.find(strip_root(root, path)) else {
            continue;
        };
        if node.cut {
            loose.push((node, node.host.clone().or_else(|| step.on.first().cloned())));
        } else if !inside_part(root, path) && (node.solid || owns(node)) {
            found.push(thing(node, step.on.iter().map(|on| bare(on).to_owned()).collect()));
        }
    }
    for (cut, host) in loose {
        let host = host.unwrap_or_default();
        let holders = found.iter_mut().filter(|one| under(bare(&host), &one.node.path));
        if let Some(one) = holders.max_by_key(|one| one.node.path.len()) {
            one.cuts.push(cut);
        }
    }
    if found.is_empty() && owns(root) {
        found.push(thing(root, Vec::new()));
    }
    let paths: Vec<String> = found.iter().map(|one| one.node.path.clone()).collect();
    let holding = |path: &str| paths.iter().position(|one| under(path, one));
    for one in &mut found {
        one.room = room(machine, &one.node.path);
    }
    let rooms: Vec<Option<Box3>> = found.iter().map(|one| one.room).collect();
    for (at, one) in found.iter_mut().enumerate() {
        let path = one.node.path.as_str();
        let mut sides: Vec<(String, V3)> = Vec::new();
        for level in std::iter::once(path).chain(above(path)).take_while(|level| *level != root.path) {
            let named = hosts(root, level);
            let away = |need: &usize| *need != at && !paths.get(*need).is_some_and(|other| under(other, level) && level != path);
            let mut needs: Vec<usize> = named.iter().filter_map(|host| holding(host)).filter(away).collect();
            let steps = design.order.iter().filter(|step| bare(&step.path) == level);
            for on in steps.flat_map(|step| &step.on) {
                match holding(bare(on)) {
                    Some(need) => needs.extend(Some(need).filter(away)),
                    None if needs.is_empty() => {
                        let inner = paths.iter().enumerate().filter(|(_, other)| under(other, bare(on)));
                        needs.extend(inner.map(|(need, _)| need).filter(away));
                    }
                    None => {}
                }
            }
            if !needs.is_empty() {
                let centre = |at: usize| rooms.get(at).copied().flatten().map(centre_of);
                let offset = |from: usize| Some(centre(at)? - centre(from)?);
                let outward = |way: V3| {
                    let out = offset(0).map_or(0.0, |out| out.dot(way));
                    if out < -NEAR { way * -1.0 } else { way }
                };
                let nested = above(level).next().is_some_and(|up| up != root.path);
                let side = match facing(root, &named) {
                    Some(way) if nested => outward(way),
                    Some(way) => way,
                    None => {
                        let way = needs.first().and_then(|need| main_way(offset(*need)?));
                        let way = outward(way.unwrap_or_else(|| stand(root, path).x));
                        let under: Vec<String> = needs.iter().filter_map(|need| paths.get(*need)).cloned().collect();
                        reel.open_side(&[level.to_owned()], &under, way)
                    }
                };
                sides.push((level.to_owned(), side));
            }
            one.needs.extend(needs);
        }
        let mut seen = Vec::new();
        one.needs.retain(|need| !seen.contains(need) && { seen.push(*need); true });
        if sides.is_empty() {
            sides.push((path.to_owned(), stand(root, path).x));
        }
        one.sides = sides;
    }
    found
}
