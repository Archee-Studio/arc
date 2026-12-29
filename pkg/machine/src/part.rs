use arc_kernel::solid::{Body, Pose};

use crate::fit::limits_um;
use crate::model::{Design, Join, Node};
use crate::unit::DIM_STEP;
use crate::value::{Quantity, Value};
use crate::Machine;

const DENSITY: [i16; 5] = [-18, 6, 0, 0, 0];
const LENGTH: [i16; 5] = [DIM_STEP, 0, 0, 0, 0];
const MICRO: f64 = 1e-3;

#[derive(Clone, Debug, PartialEq)]
pub struct Size<'a> {
    pub name: String,
    pub value: &'a Quantity,
    pub limits: Option<(f64, f64)>,
    pub per: Option<&'a str>,
}

#[derive(Clone, Debug)]
pub struct Part<'a> {
    pub path: &'a str,
    pub name: &'a str,
    pub of: &'a str,
    pub material: Option<String>,
    pub per: Option<&'a str>,
    pub pose: Pose,
    pub body: &'a Body,
    pub on: Vec<&'a str>,
    pub joins: &'a [Join],
    pub sizes: Vec<Size<'a>>,
}

fn told(node: &Node, name: &str) -> Option<(f64, f64)> {
    let limits = node.hint("cad", "tolerances")?.field(name)?;
    let Value::List(limits) = limits else {
        return None;
    };
    let [upper, lower] = limits.as_slice() else {
        return None;
    };
    Some((upper.number()?.base, lower.number()?.base))
}

fn fitted(size: &Quantity) -> Option<(f64, f64)> {
    let (upper, lower) = limits_um(size.base, size.fit.as_deref()?)?;
    Some((upper * MICRO, lower * MICRO))
}

fn sizes<'a>(node: &'a Node, lead: &str, out: &mut Vec<Size<'a>>) {
    for fact in node.facts.iter().filter(|fact| !fact.hidden) {
        if let Some(value) = fact.value.number().filter(|size| size.dims == LENGTH) {
            out.push(Size {
                name: format!("{lead}{}", fact.name),
                value,
                limits: told(node, &fact.name).or_else(|| fitted(value)),
                per: fact.per.as_deref(),
            });
        }
    }
    for child in node.nodes.iter().filter(|child| child.solid || child.cut || child.fused) {
        sizes(child, &format!("{lead}{}.", child.name), out);
    }
}

fn stations(node: &Node, pose: &Pose, tag: &str, out: &mut Vec<(String, Pose)>) {
    out.push((format!("{}{tag}", node.path), *pose));
    for child in node.nodes.iter().filter(|child| !child.solid && !child.cut) {
        for (index, inner) in child.poses.iter().enumerate() {
            let copy = if child.poses.len() > 1 {
                format!("{tag}#{}", index + 1)
            } else {
                tag.to_owned()
            };
            stations(child, &pose.then(inner), &copy, out);
        }
    }
}

pub(crate) fn node_path(path: &str) -> &str {
    path.split('#').next().unwrap_or(path)
}

pub fn density(root: &Node, path: &str) -> Option<f64> {
    root.inherited(path, |node| {
        let given = node.fact("density").and_then(Value::number)?;
        (given.dims == DENSITY).then_some(given.base)
    })
}

impl Design {
    pub(crate) fn at(&self, path: &str) -> Option<&Node> {
        let rest = node_path(path).strip_prefix(self.root.path.as_str())?;
        self.root.find(rest.trim_start_matches('.'))
    }

    fn turn(&self, node: &Node) -> usize {
        let own = |path: &str| {
            node.nodes
                .iter()
                .any(|child| (child.solid || child.fused) && !child.cut && child.path == path)
        };
        self.order
            .iter()
            .position(|step| own(&step.path))
            .unwrap_or(0)
    }

    fn body<'a>(&'a self, path: &'a str) -> &'a str {
        let mut at = path;
        for _ in 0..=self.order.len() {
            let whole = at.rsplit_once('.').map_or("", |(whole, _)| whole);
            at = match self.at(at) {
                Some(node) if node.fused => node.host.as_deref().unwrap_or(whole),
                Some(node) if node.solid => whole,
                _ => break,
            };
        }
        at
    }

    fn holds<'a>(&'a self, path: &'a str) -> Vec<&'a str> {
        let mut at = path;
        loop {
            let Some(step) = self.order.iter().find(|step| step.path == at) else {
                return Vec::new();
            };
            let whole = at.rsplit_once('.').map_or("", |(whole, _)| whole);
            if step.on.is_empty() {
                at = whole;
                continue;
            }
            let mut on: Vec<&str> = Vec::new();
            for host in &step.on {
                let host = self.body(host);
                if !on.contains(&host) {
                    on.push(host);
                }
            }
            return on;
        }
    }
}

impl Machine {
    #[must_use]
    pub fn parts(&self) -> Vec<Part<'_>> {
        let root = &self.design.root;
        let mut poses = Vec::new();
        stations(root, &Pose::default(), "", &mut poses);
        let mut out: Vec<(usize, Part<'_>)> = Vec::with_capacity(self.bodies.len());
        for body in &self.bodies {
            let Some(node) = self.design.at(&body.path) else {
                continue;
            };
            let pose = poses.iter().find(|(path, _)| *path == body.path);
            let mut own = Vec::new();
            sizes(node, "", &mut own);
            out.push((
                self.design.turn(node),
                Part {
                    path: &body.path,
                    name: node.fact("name").and_then(Value::text).unwrap_or(&node.name),
                    of: &node.of,
                    material: root.stated(&body.path, "material"),
                    per: node.per.as_deref(),
                    pose: pose.map_or_else(Pose::default, |(_, pose)| *pose),
                    body,
                    on: self.design.holds(node_path(&body.path)),
                    joins: &node.joins,
                    sizes: own,
                },
            ));
        }
        out.sort_by_key(|(turn, _)| *turn);
        out.into_iter().map(|(_, part)| part).collect()
    }
}
