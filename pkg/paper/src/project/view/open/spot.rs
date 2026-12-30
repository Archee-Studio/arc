use arc_machine::{Node, Value};
use arc_kernel::solid::{Body, Box3};

pub(crate) use crate::ink::flat::{Box2, P2};
use crate::project::view::camera::Camera;
use crate::project::view::detail::{lost, spot};
use crate::project::view::open::Piece;
use crate::project::view::sight::Plane;

pub(crate) fn matches_prefix(path: &str, prefix: &str) -> bool {
    if prefix.is_empty() {
        return false;
    }
    let clean = |s: &str| {
        s.split('.')
            .map(|seg| seg.split('#').next().unwrap_or(seg))
            .collect::<Vec<_>>()
            .join(".")
    };
    let clean_path = clean(path);
    let clean_prefix = clean(prefix);
    clean_path == clean_prefix
        || clean_path
            .strip_prefix(&clean_prefix)
            .is_some_and(|rest| rest.starts_with('.'))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Section,
    Exterior,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Spot {
    pub(crate) around: Box3,
    pub(crate) also: Vec<Box3>,
    pub(crate) path: String,
    pub(crate) view: Option<String>,
    pub(crate) margin: Option<f64>,
    pub(crate) named: bool,
    mode: Mode,
    at: Option<f64>,
    exclude: Vec<String>,
    slice: Vec<String>,
    ring: Vec<P2>,
    veil: Vec<Body>,
}

impl Spot {
    pub(crate) const fn mode(&self) -> Mode {
        self.mode
    }

    pub(crate) const fn ringed_spot(&self) -> bool {
        !self.ring.is_empty()
    }

    pub(crate) const fn fresh(&self) -> bool {
        self.ring.is_empty()
    }

    pub(crate) const fn polygon(&self) -> bool {
        self.fresh()
    }

    pub(crate) fn excludes(&self, path: &str) -> bool {
        self.exclude
            .iter()
            .any(|prefix| matches_prefix(path, prefix))
    }

    pub(crate) fn slices(&self, path: &str) -> bool {
        self.slice.iter().any(|prefix| matches_prefix(path, prefix))
    }

    pub(crate) fn ringed(
        body: (Box3, String),
        view: String,
        (ring, veil): (Vec<P2>, Vec<Body>),
    ) -> Self {
        Self {
            around: body.0,
            also: Vec::new(),
            path: body.1,
            view: Some(view),
            margin: None,
            named: false,
            mode: Mode::Section,
            at: None,
            exclude: Vec::new(),
            slice: Vec::new(),
            ring,
            veil,
        }
    }

    pub(crate) fn boxed(around: Box3, view: &str) -> Self {
        Self {
            around,
            also: Vec::new(),
            path: String::new(),
            view: Some(view.to_owned()),
            margin: None,
            named: false,
            mode: Mode::Section,
            at: None,
            exclude: Vec::new(),
            slice: Vec::new(),
            ring: Vec::new(),
            veil: Vec::new(),
        }
    }

    pub(crate) fn shows(&self, name: &str) -> bool {
        self.view.as_deref().map_or_else(
            || match self.mode {
                Mode::Section => {
                    matches!(name, "front" | "section") || name.starts_with("section ")
                }
                Mode::Exterior => name.starts_with("section"),
            },
            |view| view == name,
        )
    }

    pub(crate) fn piece(&self, camera: &Camera, _deep: f64) -> Piece {
        let at = self.around.middle();
        let plane_at = self.at.map_or(at, |shift| at + camera.toward * shift);
        let plane = Some(Plane {
            at: plane_at,
            toward: camera.toward,
        });
        if !self.ring.is_empty() {
            return Piece::ringed(
                plane,
                self.ring.clone(),
                Box2::around(self.ring.iter().copied()),
                self.veil.clone(),
                *camera,
                self.exclude.clone(),
            );
        }
        let boxes = std::iter::once(&self.around).chain(&self.also);
        let flat = boxes.filter_map(|b| Box2::around(b.corners().map(|p| camera.flat(p))));
        Piece::wanted(plane, flat.collect(), *camera, self.exclude.clone())
    }
}

fn paths(root: &Node, value: &Value, name: &str) -> Vec<String> {
    let prefix = |item: &str| {
        let bare: Vec<&str> = item
            .split('.')
            .filter_map(|step| step.split('#').next())
            .filter(|step| !step.is_empty())
            .collect();
        if bare.is_empty() {
            String::new()
        } else {
            format!("{}.{}", root.path, bare.join("."))
        }
    };
    let items: Vec<String> = match value.field(name) {
        Some(Value::List(items)) => items.iter().filter_map(Value::text).map(prefix).collect(),
        Some(one) => one.text().map(prefix).into_iter().collect(),
        None => Vec::new(),
    };
    items.into_iter().filter(|s| !s.is_empty()).collect()
}

fn one(root: &Node, value: &Value) -> Result<Spot, String> {
    let named = value.text();
    let listed: Vec<&str> = match value.field("of") {
        Some(Value::List(items)) => items.iter().filter_map(Value::text).collect(),
        _ => Vec::new(),
    };
    let path = named
        .or_else(|| value.field("of").and_then(Value::text))
        .or_else(|| listed.first().copied())
        .ok_or(
        "cad.open names the solid to lay open, such as \"bore\", { of = \"bore\", view = \"left\" }",
    )?;
    let around = spot(root, path).ok_or_else(|| {
        let fix = lost(root, path);
        format!("cad.open asks for `{path}`, which is not here; {fix}")
    })?;
    let mut also = Vec::new();
    for more in listed.iter().skip(1) {
        also.push(spot(root, more).ok_or_else(|| {
            let fix = lost(root, more);
            format!("cad.open asks for `{more}`, which is not here; {fix}")
        })?);
    }
    let size = |name: &str| {
        value
            .field(name)
            .and_then(Value::number)
            .map(|q| q.base)
            .filter(|v| v.is_finite())
    };
    let mode = match value.field("mode").and_then(Value::text) {
        None | Some("section") => Mode::Section,
        Some("exterior") => Mode::Exterior,
        Some(other) => {
            return Err(format!(
                "cad.open `mode` knows no \"{other}\"; use \"section\" or \"exterior\""
            ));
        }
    };
    let bare: Vec<&str> = path
        .split('.')
        .filter_map(|step| step.split('#').next())
        .collect();
    Ok(Spot {
        around,
        also,
        path: format!("{}.{}", root.path, bare.join(".")),
        view: value.field("view").and_then(Value::text).map(str::to_owned),
        margin: size("margin"),
        named: named.is_some() || value.field("margin").is_some(),
        mode,
        at: size("at"),
        ring: Vec::new(),
        veil: Vec::new(),
        exclude: paths(root, value, "exclude"),
        slice: paths(root, value, "slice"),
    })
}

pub(crate) fn broken(root: &Node) -> (Vec<Spot>, Vec<String>) {
    let asked = match root.hint("cad", "open") {
        Some(Value::List(items)) => items.as_slice(),
        None | Some(Value::Flag(_)) => return (Vec::new(), Vec::new()),
        Some(one) => std::slice::from_ref(one),
    };
    let (mut out, mut wrong) = (Vec::new(), Vec::new());
    for value in asked {
        match one(root, value) {
            Ok(spot) => out.push(spot),
            Err(message) => wrong.push(message),
        }
    }
    (out, wrong)
}
