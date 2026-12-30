use arc_kernel::mesh::{Brep, Edge, Face, Line, Shell, Surface};
use arc_kernel::solid::V3;

use crate::mcad::error::StepError;

#[derive(Debug, Default)]
struct Book {
    lines: Vec<String>,
}

fn real(value: f64) -> String {
    let value = if value.abs() < 1e-12 { 0.0 } else { value };
    let text = format!("{value:.10}");
    let text = text.trim_end_matches('0');
    if text == "-0." { "0." } else { text }.to_owned()
}

fn words(text: &str) -> String {
    text.chars()
        .map(|letter| match letter {
            '\'' => "''".to_owned(),
            '\\' => "\\\\".to_owned(),
            ' '..='~' => letter.to_string(),
            _ => format!("\\X4\\{:08X}\\X0\\", u32::from(letter)),
        })
        .collect()
}

fn list(items: &[usize]) -> String {
    let names: Vec<String> = items.iter().map(|item| format!("#{item}")).collect();
    format!("({})", names.join(","))
}

macro_rules! sign {
    ($flag:expr) => {
        if $flag { ".T." } else { ".F." }
    };
}

const TINY: f64 = 1e-12;
const DOT: f64 = 1e-9;

fn dot(edge: &Edge) -> bool {
    let first = edge.points.first().copied().unwrap_or_default();
    edge.points.iter().all(|point| (*point - first).size() < DOT)
}

fn dedup_points(points: &[V3]) -> Vec<V3> {
    let mut clean: Vec<V3> = Vec::with_capacity(points.len());
    for &p in points {
        if clean.last().is_none_or(|prev| (p - *prev).size() >= TINY) {
            clean.push(p);
        }
    }
    clean
}

fn grips(points: &[V3]) -> (Vec<V3>, Vec<f64>) {
    let points = dedup_points(points);
    if points.len() < 2 {
        return (Vec::new(), Vec::new());
    }
    let closed = match (points.first(), points.last()) {
        (Some(first), Some(last)) => points.len() >= 3 && (*first - *last).size() < 1e-9,
        _ => false,
    };
    let count = points.len();
    let at = |index: usize| points.get(index).copied().unwrap_or_default();
    let slope = |index: usize| {
        let (before, after) = match (index, closed) {
            (0, true) => (at(count - 2), at(1)),
            (0, false) => return None,
            (index, true) if index + 1 == count => (at(count - 2), at(1)),
            (index, false) if index + 1 == count => return None,
            (index, _) => (at(index - 1), at(index + 1)),
        };
        let here = at(index);
        let (a, b) = ((here - before).size(), (after - here).size());
        if !a.is_finite() || !b.is_finite() || a < TINY || b < TINY || a + b < TINY {
            return None;
        }
        let mixed = (here - before) * (b / a) + (after - here) * (a / b);
        Some(mixed * (1.0 / (a + b)))
    };
    let mut out = vec![at(0)];
    let mut knots = vec![0.0];
    let mut reach = 0.0;
    for index in 1..count {
        let (a, b) = (at(index - 1), at(index));
        let size = (b - a).size();
        if !size.is_finite() || size < TINY {
            continue;
        }
        let chord = (b - a) * (1.0 / size);
        let (from, to) = (slope(index - 1), slope(index));
        let mirror =
            |other: Option<V3>| other.map_or(chord, |way| chord * (2.0 * chord.dot(way)) - way);
        let start = from.unwrap_or_else(|| mirror(to));
        let end = to.unwrap_or_else(|| mirror(from));
        out.push(a + start * (size / 3.0));
        out.push(b - end * (size / 3.0));
        out.push(b);
        reach += size;
        knots.push(reach);
    }
    (out, knots)
}

impl Book {
    fn add(&mut self, body: &str) -> usize {
        let next = self.lines.len() + 1;
        self.lines.push(format!("#{next}={body};\n"));
        next
    }

    fn point(&mut self, p: V3) -> usize {
        let (x, y, z) = (real(p.x), real(p.y), real(p.z));
        self.add(&format!("CARTESIAN_POINT('',({x},{y},{z}))"))
    }

    fn way(&mut self, v: V3) -> usize {
        let (x, y, z) = (real(v.x), real(v.y), real(v.z));
        self.add(&format!("DIRECTION('',({x},{y},{z}))"))
    }

    fn frame(&mut self, at: V3, axis: V3, side: V3) -> usize {
        let (at, axis, side) = (self.point(at), self.way(axis), self.way(side));
        self.add(&format!("AXIS2_PLACEMENT_3D('',#{at},#{axis},#{side})"))
    }

    fn surface(&mut self, surface: &Surface) -> usize {
        match *surface {
            Surface::Plane { at, normal } => {
                let frame = self.frame(at, normal, normal.normal());
                self.add(&format!("PLANE('',#{frame})"))
            }
            Surface::Cylinder { at, axis, radius } => {
                let frame = self.frame(at, axis, axis.normal());
                let radius = real(radius);
                self.add(&format!("CYLINDRICAL_SURFACE('',#{frame},{radius})"))
            }
            Surface::Cone {
                at,
                axis,
                radius,
                slope,
            } => {
                let axis = axis * slope.signum();
                let frame = self.frame(at, axis, axis.normal());
                let (radius, angle) = (real(radius), real(slope.abs().atan()));
                self.add(&format!("CONICAL_SURFACE('',#{frame},{radius},{angle})"))
            }
            Surface::Sphere { at, radius } => {
                let frame = self.frame(at, V3::Z, V3::X);
                let radius = real(radius);
                self.add(&format!("SPHERICAL_SURFACE('',#{frame},{radius})"))
            }
            Surface::Torus {
                at,
                axis,
                major,
                minor,
            } => {
                let frame = self.frame(at, axis, axis.normal());
                let (major, minor) = (real(major), real(minor));
                self.add(&format!("TOROIDAL_SURFACE('',#{frame},{major},{minor})"))
            }
        }
    }

    fn edge(&mut self, edge: &Edge, corners: &[usize]) -> Result<usize, &'static str> {
        let first = *edge.points.first().ok_or("edge has no points")?;
        let last = *edge.points.last().ok_or("edge has no points")?;
        let curve = match &edge.line {
            Line::Straight => {
                let at = self.point(first);
                let way = self.way((last - first).unit());
                let size = real((last - first).size());
                let vector = self.add(&format!("VECTOR('',#{way},{size})"));
                self.add(&format!("LINE('',#{at},#{vector})"))
            }
            Line::Circle { at, normal, radius } => {
                let frame = self.frame(*at, *normal, (first - *at).unit());
                self.add(&format!("CIRCLE('',#{frame},{})", real(*radius)))
            }
            Line::Free => {
                let (grips, knots) = grips(&edge.points);
                if grips.len() < 4 || knots.len() < 2 {
                    return Err("degenerate freeform edge");
                }
                let grips: Vec<usize> = grips.into_iter().map(|p| self.point(p)).collect();
                let last = knots.len() - 1;
                let many: Vec<&str> = (0..knots.len())
                    .map(|index| {
                        if index == 0 || index == last {
                            "4"
                        } else {
                            "3"
                        }
                    })
                    .collect();
                let knots: Vec<String> = knots.into_iter().map(real).collect();
                self.add(&format!(
                    "B_SPLINE_CURVE_WITH_KNOTS('',3,{},.UNSPECIFIED.,{},.F.,({}),({}),.UNSPECIFIED.)",
                    list(&grips),
                    sign!(edge.ends.0 == edge.ends.1),
                    many.join(","),
                    knots.join(",")
                ))
            }
        };
        let a = corners
            .get(edge.ends.0)
            .ok_or("edge start vertex out of range")?;
        let b = corners
            .get(edge.ends.1)
            .ok_or("edge end vertex out of range")?;
        Ok(self.add(&format!("EDGE_CURVE('',#{a},#{b},#{curve},.T.)")))
    }

    fn face(&mut self, part: &str, face: &Face, edges: &[Option<usize>]) -> Result<usize, StepError> {
        let mut bounds = Vec::new();
        for ring in &face.loops {
            let mut sides = Vec::with_capacity(ring.len());
            for (edge_index, along) in ring {
                let edge = edges
                    .get(*edge_index)
                    .ok_or_else(|| StepError::MissingEdge {
                        part: part.to_owned(),
                        index: *edge_index,
                    })?;
                let Some(edge) = edge else { continue };
                sides.push(self.add(&format!("ORIENTED_EDGE('',*,*,#{edge},{})", sign!(*along))));
            }
            if sides.is_empty() && !ring.is_empty() {
                continue;
            }
            let ring = self.add(&format!("EDGE_LOOP('',{})", list(&sides)));
            bounds.push(self.add(&format!("FACE_BOUND('',#{ring},.T.)")));
        }
        if bounds.is_empty() {
            let at = match face.surface {
                Surface::Torus {
                    at,
                    axis,
                    major,
                    minor,
                } => at + axis.normal() * (major + minor),
                Surface::Sphere { at, radius } => at + V3::Z * radius,
                Surface::Plane { at, .. }
                | Surface::Cylinder { at, .. }
                | Surface::Cone { at, .. } => at,
            };
            let point = self.point(at);
            let corner = self.add(&format!("VERTEX_POINT('',#{point})"));
            let ring = self.add(&format!("VERTEX_LOOP('',#{corner})"));
            bounds.push(self.add(&format!("FACE_BOUND('',#{ring},.T.)")));
        }
        let surface = self.surface(&face.surface);
        Ok(self.add(&format!(
            "ADVANCED_FACE('',{},#{surface},{})",
            list(&bounds),
            sign!(face.outward)
        )))
    }

    fn solids(&mut self, name: &str, brep: &Brep) -> Result<Vec<usize>, StepError> {
        let mut corners: Vec<usize> = brep
            .corners
            .iter()
            .map(|p| {
                let point = self.point(*p);
                self.add(&format!("VERTEX_POINT('',#{point})"))
            })
            .collect();
        let mut edges = Vec::with_capacity(brep.edges.len());
        for edge in brep.edges.iter().filter(|edge| dot(edge)) {
            let (Some(kept), Some(gone)) = (corners.get(edge.ends.0), corners.get(edge.ends.1)) else {
                continue;
            };
            let (kept, gone) = (*kept, *gone);
            for corner in corners.iter_mut().filter(|corner| **corner == gone) {
                *corner = kept;
            }
        }
        for (index, edge) in brep.edges.iter().enumerate() {
            if dot(edge) {
                edges.push(None);
                continue;
            }
            let id = self
                .edge(edge, &corners)
                .map_err(|reason| StepError::Edge {
                    part: name.to_owned(),
                    index,
                    reason,
                })?;
            edges.push(Some(id));
        }
        let mut shells = Vec::new();
        for shell in &brep.shells {
            let mut faces = Vec::with_capacity(shell.faces.len());
            for face in &shell.faces {
                faces.push(self.face(name, face, &edges)?);
            }
            shells.push(self.add(&format!("CLOSED_SHELL('',{})", list(&faces))));
        }
        let holds = |outer: &Shell, inner: &Shell| {
            let (a, b) = (inner.low - outer.low, outer.high - inner.high);
            [a.x, a.y, a.z, b.x, b.y, b.z].iter().all(|gap| *gap > 0.0)
        };
        let mut out = Vec::new();
        for (shell, id) in brep.shells.iter().zip(&shells) {
            if shell.volume <= 0.0 {
                continue;
            }
            let voids: Vec<usize> = brep
                .shells
                .iter()
                .zip(&shells)
                .filter(|(inner, _)| inner.volume < 0.0 && holds(shell, inner))
                .map(|(_, inner)| self.add(&format!("ORIENTED_CLOSED_SHELL('',*,#{inner},.T.)")))
                .collect();
            let name = words(name);
            out.push(if voids.is_empty() {
                self.add(&format!("MANIFOLD_SOLID_BREP('{name}',#{id})"))
            } else {
                self.add(&format!("BREP_WITH_VOIDS('{name}',#{id},{})", list(&voids)))
            });
        }
        if out.is_empty() {
            return Err(StepError::EmptySolid {
                part: name.to_owned(),
            });
        }
        Ok(out)
    }

    fn product(&mut self, name: &str, context: (usize, usize)) -> usize {
        let name = words(name);
        let (application, part) = context;
        let product = self.add(&format!("PRODUCT('{name}','{name}','',(#{application}))"));
        self.add(&format!(
            "PRODUCT_RELATED_PRODUCT_CATEGORY('part','',(#{product}))"
        ));
        let formation = self.add(&format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
        self.add(&format!(
            "PRODUCT_DEFINITION('design','',#{formation},#{part})"
        ))
    }
}

pub(crate) fn step(name: &str, parts: &[(String, Brep)]) -> Result<Vec<u8>, StepError> {
    let mut book = Book::default();
    let application =
        book.add("APPLICATION_CONTEXT('core data for automotive mechanical design processes')");
    book.add(&format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{application})"
    ));
    let product = book.add(&format!("PRODUCT_CONTEXT('',#{application},'mechanical')"));
    let part = book.add(&format!(
        "PRODUCT_DEFINITION_CONTEXT('part definition',#{application},'design')"
    ));
    let length = book.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
    let angle = book.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
    let solid = book.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
    let near = book.add(&format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-05),#{length},'distance_accuracy_value','')"
    ));
    let space = book.add(&format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{near}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{length},#{angle},#{solid}))REPRESENTATION_CONTEXT('',''))"
    ));
    let origin = book.frame(V3::default(), V3::Z, V3::X);
    let mut shown = Vec::new();
    for (path, brep) in parts {
        let mut items = vec![origin];
        items.extend(book.solids(path, brep)?);
        let shape = book.add(&format!(
            "ADVANCED_BREP_SHAPE_REPRESENTATION('{}',{},#{space})",
            words(path),
            list(&items)
        ));
        let definition = book.product(path, (product, part));
        let held = book.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{definition})"));
        book.add(&format!(
            "SHAPE_DEFINITION_REPRESENTATION(#{held},#{shape})"
        ));
        shown.push((path, definition, shape));
    }
    if shown.len() > 1 {
        let shape = book.add(&format!(
            "SHAPE_REPRESENTATION('{}',(#{origin}),#{space})",
            words(name)
        ));
        let definition = book.product(name, (product, part));
        let held = book.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{definition})"));
        book.add(&format!(
            "SHAPE_DEFINITION_REPRESENTATION(#{held},#{shape})"
        ));
        for (path, child, inner) in shown {
            let path = words(path);
            let used = book.add(&format!(
                "NEXT_ASSEMBLY_USAGE_OCCURRENCE('{path}','{path}','',#{definition},#{child},$)"
            ));
            let placed = book.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{used})"));
            let turn = book.add(&format!(
                "ITEM_DEFINED_TRANSFORMATION('','',#{origin},#{origin})"
            ));
            let link = book.add(&format!(
                "(REPRESENTATION_RELATIONSHIP('','',#{inner},#{shape})REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{turn})SHAPE_REPRESENTATION_RELATIONSHIP())"
            ));
            book.add(&format!(
                "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{link},#{placed})"
            ));
        }
    }
    let name = words(name);
    Ok(format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('{name}'),'2;1');\nFILE_NAME('{name}.step','2000-01-01T00:00:00',(''),(''),'arc 0.1.0','arc','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
        book.lines.concat()
    )
    .into_bytes())
}
