use arc_kernel::solid::{Body, Leaf, V3};

const STRICT: f64 = 0.02;

pub(crate) struct Mesh<'a> {
    pub(crate) other: &'a str,
    pub(crate) behind: bool,
}

pub(crate) struct Teeth<'a> {
    leaves: Vec<(&'a str, &'a Leaf)>,
}

impl<'a> Teeth<'a> {
    pub(crate) fn new(bodies: &'a [Body], plain: &[String]) -> Self {
        let bare = |leaf: &&Leaf| !leaf.cut && plain.contains(&leaf.path);
        let leaves = bodies.iter().flat_map(|body| {
            let found = body.leaves.iter().filter(bare);
            found.map(move |leaf| (body.path.as_str(), leaf))
        });
        let mut leaves: Vec<(&str, &Leaf)> = leaves.collect();
        let size = |leaf: &Leaf| leaf.bounds.size().size();
        leaves.sort_by(|a, b| size(a.1).total_cmp(&size(b.1)));
        Self { leaves }
    }

    pub(crate) fn owns(&self, path: &str) -> bool {
        self.leaves.iter().any(|(_, leaf)| leaf.path == path)
    }

    pub(crate) fn mesh(&self, path: &str, p: V3) -> Option<Mesh<'a>> {
        let own = self.leaves.iter().position(|(body, _)| *body == path);
        let meets = |(_, (body, leaf)): &(usize, &(&str, &Leaf))| *body != path && inside(leaf, p);
        let (index, (other, _)) = self.leaves.iter().enumerate().find(meets)?;
        Some(Mesh {
            other,
            behind: own.is_some_and(|own| index < own),
        })
    }
}

fn inside(leaf: &Leaf, p: V3) -> bool {
    leaf.contains(p)
        && [V3::X, V3::Y, V3::Z]
            .into_iter()
            .all(|way| leaf.contains(p + way * STRICT) && leaf.contains(p - way * STRICT))
}
