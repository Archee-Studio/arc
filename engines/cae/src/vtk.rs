use std::collections::BTreeSet;
use std::fmt::{self, Write as _};
use thiserror::Error;

const MAX_LEGACY_TITLE_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VtkPoint {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}
impl VtkPoint {
    #[must_use]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VtkVector {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}
impl VtkVector {
    #[must_use]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VtkTensor {
    pub xx: f64,
    pub yy: f64,
    pub zz: f64,
    pub xy: f64,
    pub yz: f64,
    pub xz: f64,
}
impl VtkTensor {
    #[must_use]
    pub const fn new(xx: f64, yy: f64, zz: f64, xy: f64, yz: f64, xz: f64) -> Self {
        Self {
            xx,
            yy,
            zz,
            xy,
            yz,
            xz,
        }
    }
    #[must_use]
    pub const fn to_matrix_9(&self) -> [f64; 9] {
        [
            self.xx, self.xy, self.xz, self.xy, self.yy, self.yz, self.xz, self.yz, self.zz,
        ]
    }
    #[must_use]
    pub fn von_mises(&self) -> f64 {
        let (dxy, dyz, dzx) = (self.xx - self.yy, self.yy - self.zz, self.zz - self.xx);
        (0.5 * (dxy * dxy
            + dyz * dyz
            + dzx * dzx
            + 6.0 * (self.xy * self.xy + self.yz * self.yz + self.xz * self.xz)))
            .sqrt()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum VtkCellKind {
    Line = 3,
    Triangle = 5,
    Quad = 9,
    Tetra = 10,
    Hexahedron = 12,
    Wedge = 13,
    Pyramid = 14,
}
impl VtkCellKind {
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Line => 3,
            Self::Triangle => 5,
            Self::Quad => 9,
            Self::Tetra => 10,
            Self::Hexahedron => 12,
            Self::Wedge => 13,
            Self::Pyramid => 14,
        }
    }
    const fn code_str(self) -> &'static str {
        match self {
            Self::Line => "3",
            Self::Triangle => "5",
            Self::Quad => "9",
            Self::Tetra => "10",
            Self::Hexahedron => "12",
            Self::Wedge => "13",
            Self::Pyramid => "14",
        }
    }
    #[must_use]
    pub const fn expected_nodes(self) -> usize {
        match self {
            Self::Line => 2,
            Self::Triangle => 3,
            Self::Quad | Self::Tetra => 4,
            Self::Pyramid => 5,
            Self::Wedge => 6,
            Self::Hexahedron => 8,
        }
    }
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Line => "VTK_LINE",
            Self::Triangle => "VTK_TRIANGLE",
            Self::Quad => "VTK_QUAD",
            Self::Tetra => "VTK_TETRA",
            Self::Hexahedron => "VTK_HEXAHEDRON",
            Self::Wedge => "VTK_WEDGE",
            Self::Pyramid => "VTK_PYRAMID",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VtkCell {
    pub kind: VtkCellKind,
    pub nodes: Vec<usize>,
}
impl VtkCell {
    #[must_use]
    pub fn line(n0: usize, n1: usize) -> Self {
        Self {
            kind: VtkCellKind::Line,
            nodes: vec![n0, n1],
        }
    }
    #[must_use]
    pub fn triangle(n0: usize, n1: usize, n2: usize) -> Self {
        Self {
            kind: VtkCellKind::Triangle,
            nodes: vec![n0, n1, n2],
        }
    }
    #[must_use]
    pub fn quad(n0: usize, n1: usize, n2: usize, n3: usize) -> Self {
        Self {
            kind: VtkCellKind::Quad,
            nodes: vec![n0, n1, n2, n3],
        }
    }
    #[must_use]
    pub fn tetra(n0: usize, n1: usize, n2: usize, n3: usize) -> Self {
        Self {
            kind: VtkCellKind::Tetra,
            nodes: vec![n0, n1, n2, n3],
        }
    }
    #[must_use]
    pub fn hexahedron(nodes: [usize; 8]) -> Self {
        Self {
            kind: VtkCellKind::Hexahedron,
            nodes: nodes.to_vec(),
        }
    }
    #[must_use]
    pub fn wedge(nodes: [usize; 6]) -> Self {
        Self {
            kind: VtkCellKind::Wedge,
            nodes: nodes.to_vec(),
        }
    }
    #[must_use]
    pub fn pyramid(nodes: [usize; 5]) -> Self {
        Self {
            kind: VtkCellKind::Pyramid,
            nodes: nodes.to_vec(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum VtkField {
    Scalar {
        name: String,
        values: Vec<f64>,
    },
    Vector {
        name: String,
        values: Vec<VtkVector>,
    },
    Tensor {
        name: String,
        values: Vec<VtkTensor>,
    },
}
impl VtkField {
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Scalar { name, .. } | Self::Vector { name, .. } | Self::Tensor { name, .. } => {
                name.as_str()
            }
        }
    }
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Scalar { values, .. } => values.len(),
            Self::Vector { values, .. } => values.len(),
            Self::Tensor { values, .. } => values.len(),
        }
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    #[must_use]
    pub const fn components(&self) -> u8 {
        match self {
            Self::Scalar { .. } => 1,
            Self::Vector { .. } => 3,
            Self::Tensor { .. } => 9,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct VtkMesh {
    pub title: String,
    pub points: Vec<VtkPoint>,
    pub cells: Vec<VtkCell>,
    pub point_data: Vec<VtkField>,
    pub cell_data: Vec<VtkField>,
}
impl VtkMesh {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            points: Vec::new(),
            cells: Vec::new(),
            point_data: Vec::new(),
            cell_data: Vec::new(),
        }
    }
    pub fn add_point(&mut self, x: f64, y: f64, z: f64) -> usize {
        let i = self.points.len();
        self.points.push(VtkPoint::new(x, y, z));
        i
    }
    pub fn add_cell(&mut self, cell: VtkCell) {
        self.cells.push(cell);
    }
    pub fn add_point_field(&mut self, field: VtkField) {
        self.point_data.push(field);
    }
    pub fn add_cell_field(&mut self, field: VtkField) {
        self.cell_data.push(field);
    }
    pub fn validate(&self) -> Result<(), VtkError> {
        if self.points.is_empty() {
            return Err(VtkError::EmptyMesh);
        }
        for (point, p) in self.points.iter().enumerate() {
            if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
                return Err(VtkError::InvalidCoordinate { point });
            }
        }
        let pc = self.points.len();
        for (cell, c) in self.cells.iter().enumerate() {
            let expected = c.kind.expected_nodes();
            if c.nodes.len() != expected {
                return Err(VtkError::WrongNodeCount {
                    cell,
                    kind: c.kind.label(),
                    expected,
                    got: c.nodes.len(),
                });
            }
            if !nodes_valid(&c.nodes, pc) {
                return Err(first_node_error(cell, &c.nodes, pc));
            }
        }
        validate_fields("POINT_DATA", &self.point_data, pc)?;
        validate_fields("CELL_DATA", &self.cell_data, self.cells.len())
    }
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum VtkError {
    #[error("VTK mesh has no points")]
    EmptyMesh,
    #[error("point {point} has a non-finite coordinate")]
    InvalidCoordinate { point: usize },
    #[error("cell {cell} ({kind}) expects {expected} nodes, got {got}")]
    WrongNodeCount {
        cell: usize,
        kind: &'static str,
        expected: usize,
        got: usize,
    },
    #[error("cell {cell} references node {node}, but mesh only has {point_count} points")]
    NodeOutOfRange {
        cell: usize,
        node: usize,
        point_count: usize,
    },
    #[error("cell {cell} repeats node {node}")]
    DuplicateNodeInCell { cell: usize, node: usize },
    #[error("{location} field name {name:?} is empty or contains whitespace/control characters")]
    InvalidFieldName {
        location: &'static str,
        name: String,
    },
    #[error("{location} contains duplicate field name {name:?}")]
    DuplicateFieldName {
        location: &'static str,
        name: String,
    },
    #[error("{location} field {name:?} expects {expected} tuples, got {got}")]
    FieldLengthMismatch {
        location: &'static str,
        name: String,
        expected: usize,
        got: usize,
    },
    #[error("{location} field {name:?} has a non-finite value at index {index}")]
    NonFiniteFieldValue {
        location: &'static str,
        name: String,
        index: usize,
    },
}

#[inline]
fn nodes_valid(nodes: &[usize], pc: usize) -> bool {
    match nodes {
        [a, b] => *a < pc && *b < pc && a != b,
        [a, b, c] => *a < pc && *b < pc && *c < pc && a != b && a != c && b != c,
        [a, b, c, d] => {
            *a < pc
                && *b < pc
                && *c < pc
                && *d < pc
                && a != b
                && a != c
                && a != d
                && b != c
                && b != d
                && c != d
        }
        _ => nodes
            .iter()
            .enumerate()
            .all(|(i, &n)| n < pc && nodes.get(..i).is_none_or(|p| !p.contains(&n))),
    }
}

#[cold]
fn first_node_error(cell: usize, nodes: &[usize], pc: usize) -> VtkError {
    for (i, &node) in nodes.iter().enumerate() {
        if node >= pc {
            return VtkError::NodeOutOfRange {
                cell,
                node,
                point_count: pc,
            };
        }
        if nodes.get(..i).is_some_and(|p| p.contains(&node)) {
            return VtkError::DuplicateNodeInCell { cell, node };
        }
    }
    VtkError::EmptyMesh
}

fn validate_fields(loc: &'static str, fields: &[VtkField], exp: usize) -> Result<(), VtkError> {
    let mut names = (fields.len() > 32).then(BTreeSet::new);
    for (i, f) in fields.iter().enumerate() {
        let n = f.name();
        let bad = if n.is_ascii() {
            n.bytes().any(|b| b <= 0x20 || b == 0x7f)
        } else {
            n.chars().any(|c| c.is_whitespace() || c.is_control())
        };
        if n.is_empty() || bad {
            return Err(VtkError::InvalidFieldName {
                location: loc,
                name: n.to_owned(),
            });
        }
        if match names.as_mut() {
            Some(s) => !s.insert(n),
            None => fields
                .get(..i)
                .is_some_and(|p| p.iter().any(|x| x.name() == n)),
        } {
            return Err(VtkError::DuplicateFieldName {
                location: loc,
                name: n.to_owned(),
            });
        }
        if f.len() != exp {
            return Err(VtkError::FieldLengthMismatch {
                location: loc,
                name: n.to_owned(),
                expected: exp,
                got: f.len(),
            });
        }
        let bad = match f {
            VtkField::Scalar { values, .. } => values.iter().position(|v| !v.is_finite()),
            VtkField::Vector { values, .. } => values
                .iter()
                .position(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite()),
            VtkField::Tensor { values, .. } => values.iter().position(|t| {
                !t.xx.is_finite()
                    || !t.yy.is_finite()
                    || !t.zz.is_finite()
                    || !t.xy.is_finite()
                    || !t.yz.is_finite()
                    || !t.xz.is_finite()
            }),
        };
        if let Some(index) = bad {
            return Err(VtkError::NonFiniteFieldValue {
                location: loc,
                name: n.to_owned(),
                index,
            });
        }
    }
    Ok(())
}

struct FmtBuf {
    bytes: [u8; 40],
    len: usize,
}
impl FmtBuf {
    const fn new() -> Self {
        Self {
            bytes: [0u8; 40],
            len: 0,
        }
    }
    fn as_str(&self) -> &str {
        self.bytes
            .get(..self.len)
            .and_then(|s| std::str::from_utf8(s).ok())
            .unwrap_or("")
    }
}
impl fmt::Write for FmtBuf {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let src = s.as_bytes();
        let end = self.len.checked_add(src.len()).ok_or(fmt::Error)?;
        self.bytes
            .get_mut(self.len..end)
            .ok_or(fmt::Error)?
            .copy_from_slice(src);
        self.len = end;
        Ok(())
    }
}

#[inline]
fn usize_str(buf: &mut [u8; 20], mut v: usize) -> &str {
    let mut n = 0usize;
    for slot in buf.iter_mut().rev() {
        *slot = b'0' + u8::try_from(v % 10).unwrap_or(0);
        v /= 10;
        n += 1;
        if v == 0 {
            break;
        }
    }
    buf.get(20 - n..)
        .and_then(|s| std::str::from_utf8(s).ok())
        .unwrap_or("")
}

fn push_all(out: &mut String, parts: &[&str]) {
    for p in parts {
        out.push_str(p);
    }
}

fn push_usize(out: &mut String, v: usize) {
    let mut b = [0u8; 20];
    out.push_str(usize_str(&mut b, v));
}

#[inline]
fn exact_u64(x: f64) -> Option<u64> {
    let bits = x.to_bits();
    let re = (bits >> 52) & 0x7ff;
    if re == 0 {
        return (bits == 0).then_some(0);
    }
    if !(1023..=1075).contains(&re) {
        return None;
    }
    let shift = 52 - (re - 1023);
    let mant = (1u64 << 52) | (bits & ((1u64 << 52) - 1));
    if shift > 0 && (mant & ((1u64 << shift) - 1)) != 0 {
        return None;
    }
    Some(mant >> shift)
}

#[inline]
fn dyadic_push(out: &mut impl fmt::Write, raw: f64) -> bool {
    let abs = raw.abs();
    if abs < 4_398_046_511_104.0
        && let Some(q) = exact_u64(abs * 8.0)
        && let Ok(whole) = usize::try_from(q >> 3)
    {
        let mut ib = [0u8; 20];
        if raw.is_sign_negative() {
            out.write_str("-").unwrap_or(());
        }
        out.write_str(usize_str(&mut ib, whole)).unwrap_or(());
        out.write_str(match q & 7 {
            1 => ".125",
            2 => ".25",
            3 => ".375",
            4 => ".5",
            5 => ".625",
            6 => ".75",
            7 => ".875",
            _ => "",
        })
        .unwrap_or(());
        return true;
    }
    false
}

#[inline]
fn fmt_f64<'a>(buf: &'a mut FmtBuf, own: &'a mut String, raw: f64) -> &'a str {
    buf.len = 0;
    let v = if raw.to_bits() == (-0.0_f64).to_bits() {
        0.0
    } else {
        raw
    };
    if dyadic_push(buf, v) || write!(buf, "{v}").is_ok() {
        return buf.as_str();
    }
    own.clear();
    write!(own, "{v}").unwrap_or(());
    own.as_str()
}

#[inline]
fn push_f64(out: &mut String, raw: f64) {
    let v = if raw.to_bits() == (-0.0_f64).to_bits() {
        0.0
    } else {
        raw
    };
    if !dyadic_push(out, v) {
        write!(out, "{v}").unwrap_or(());
    }
}

#[inline]
fn push_vec3(out: &mut String, indent: &str, x: f64, y: f64, z: f64) {
    out.push_str(indent);
    push_f64(out, x);
    out.push(' ');
    push_f64(out, y);
    out.push(' ');
    push_f64(out, z);
    out.push('\n');
}

fn write_tensors(out: &mut String, values: &[VtkTensor], indent: &str, sep: char) {
    let (mut b, mut o) = (
        [FmtBuf::new(), FmtBuf::new(), FmtBuf::new()],
        [String::new(), String::new(), String::new()],
    );
    let [b1, b2, b3] = &mut b;
    let [o1, o2, o3] = &mut o;
    for t in values {
        let (sxy, sxz, syz) = (
            fmt_f64(b1, o1, t.xy),
            fmt_f64(b2, o2, t.xz),
            fmt_f64(b3, o3, t.yz),
        );
        out.push_str(indent);
        push_f64(out, t.xx);
        push_all(out, &[" ", sxy, " ", sxz]);
        out.push(sep);
        push_all(out, &[sxy, " "]);
        push_f64(out, t.yy);
        push_all(out, &[" ", syz]);
        out.push(sep);
        push_all(out, &[sxz, " ", syz, " "]);
        push_f64(out, t.zz);
        out.push('\n');
    }
}

fn sanitize_legacy_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len().min(MAX_LEGACY_TITLE_BYTES));
    for ch in title.chars() {
        let m = match ch {
            '\n' | '\r' | '\t' => ' ',
            c if c.is_control() => continue,
            c => c,
        };
        if out.len() + m.len_utf8() > MAX_LEGACY_TITLE_BYTES {
            break;
        }
        out.push(m);
    }
    out
}

fn write_xml_escaped(out: &mut String, mut rest: &str) {
    while let Some(pos) = rest
        .bytes()
        .position(|b| matches!(b, b'&' | b'<' | b'>' | b'"' | b'\''))
    {
        let (Some((h, t)), Some(ch)) = (rest.split_at_checked(pos), rest.as_bytes().get(pos))
        else {
            break;
        };
        out.push_str(h);
        out.push_str(match ch {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            _ => "&apos;",
        });
        let Some(next) = t.get(1..) else { return };
        rest = next;
    }
    out.push_str(rest);
}

fn field_bytes(fields: &[VtkField], indent: usize) -> usize {
    fields
        .iter()
        .map(|f| {
            128 + f.name().len()
                + f.len()
                    * (indent
                        + match f {
                            VtkField::Scalar { .. } => 12,
                            VtkField::Vector { .. } => 36,
                            VtkField::Tensor { .. } => 108,
                        })
        })
        .sum()
}

fn write_tuples(out: &mut String, field: &VtkField, indent: &str) {
    match field {
        VtkField::Scalar { values, .. } => {
            for &v in values {
                out.push_str(indent);
                push_f64(out, v);
                out.push('\n');
            }
        }
        VtkField::Vector { values, .. } => {
            for v in values {
                push_vec3(out, indent, v.x, v.y, v.z);
            }
        }
        VtkField::Tensor { values, .. } => write_tensors(out, values, indent, ' '),
    }
}

fn write_legacy_primary(out: &mut String, field: &VtkField) {
    match field {
        VtkField::Scalar { name, .. } => {
            push_all(
                out,
                &["SCALARS ", name, " double 1\nLOOKUP_TABLE default\n"],
            );
            write_tuples(out, field, "");
        }
        VtkField::Vector { name, .. } => {
            push_all(out, &["VECTORS ", name, " double\n"]);
            write_tuples(out, field, "");
        }
        VtkField::Tensor { name, values } => {
            push_all(out, &["TENSORS ", name, " double\n"]);
            write_tensors(out, values, "", '\n');
        }
    }
}

fn write_legacy_section(out: &mut String, header: &str, count: usize, fields: &[VtkField]) {
    if fields.is_empty() {
        return;
    }
    out.push_str(header);
    out.push(' ');
    push_usize(out, count);
    out.push('\n');
    let (mut s, mut v, mut t, mut extras) = (false, false, false, Vec::new());
    for f in fields {
        let p = match f {
            VtkField::Scalar { .. } if !s => {
                s = true;
                true
            }
            VtkField::Vector { .. } if !v => {
                v = true;
                true
            }
            VtkField::Tensor { .. } if !t => {
                t = true;
                true
            }
            _ => false,
        };
        if p {
            write_legacy_primary(out, f);
        } else {
            extras.push(f);
        }
    }
    if !extras.is_empty() {
        out.push_str("FIELD FieldData ");
        push_usize(out, extras.len());
        out.push('\n');
        for f in extras {
            push_all(out, &[f.name(), " "]);
            out.push(char::from(b'0' + f.components()));
            out.push(' ');
            push_usize(out, f.len());
            out.push_str(" double\n");
            write_tuples(out, f, "");
        }
    }
}

pub fn export_legacy_vtk(mesh: &VtkMesh) -> Result<String, VtkError> {
    mesh.validate()?;
    let total_ints: usize = mesh.cells.iter().map(|c| 1 + c.nodes.len()).sum();
    let est = 512
        + mesh.points.len() * 36
        + total_ints * 7
        + mesh.cells.len() * 4
        + field_bytes(&mesh.point_data, 0)
        + field_bytes(&mesh.cell_data, 0);
    let mut out = String::with_capacity(est);
    push_all(
        &mut out,
        &[
            "# vtk DataFile Version 3.0\n",
            &sanitize_legacy_title(&mesh.title),
            "\nASCII\nDATASET UNSTRUCTURED_GRID\nPOINTS ",
        ],
    );
    push_usize(&mut out, mesh.points.len());
    out.push_str(" double\n");
    for p in &mesh.points {
        push_vec3(&mut out, "", p.x, p.y, p.z);
    }
    out.push_str("CELLS ");
    push_usize(&mut out, mesh.cells.len());
    out.push(' ');
    push_usize(&mut out, total_ints);
    out.push('\n');
    for c in &mesh.cells {
        push_usize(&mut out, c.nodes.len());
        for &n in &c.nodes {
            out.push(' ');
            push_usize(&mut out, n);
        }
        out.push('\n');
    }
    out.push_str("CELL_TYPES ");
    push_usize(&mut out, mesh.cells.len());
    out.push('\n');
    for c in &mesh.cells {
        push_all(&mut out, &[c.kind.code_str(), "\n"]);
    }
    write_legacy_section(&mut out, "POINT_DATA", mesh.points.len(), &mesh.point_data);
    write_legacy_section(&mut out, "CELL_DATA", mesh.cells.len(), &mesh.cell_data);
    Ok(out)
}

fn write_xml_data_section(out: &mut String, tag: &str, fields: &[VtkField]) {
    if fields.is_empty() {
        push_all(out, &["      <", tag, "/>\n"]);
        return;
    }
    push_all(out, &["      <", tag]);
    for (attr, name) in [
        (
            "Scalars",
            fields
                .iter()
                .find(|f| matches!(f, VtkField::Scalar { .. }))
                .map(VtkField::name),
        ),
        (
            "Vectors",
            fields
                .iter()
                .find(|f| matches!(f, VtkField::Vector { .. }))
                .map(VtkField::name),
        ),
        (
            "Tensors",
            fields
                .iter()
                .find(|f| matches!(f, VtkField::Tensor { .. }))
                .map(VtkField::name),
        ),
    ] {
        if let Some(n) = name {
            push_all(out, &[" ", attr, "=\""]);
            write_xml_escaped(out, n);
            out.push('"');
        }
    }
    out.push_str(">\n");
    for f in fields {
        out.push_str("        <DataArray type=\"Float64\" Name=\"");
        write_xml_escaped(out, f.name());
        out.push('"');
        if f.components() > 1 {
            out.push_str(" NumberOfComponents=\"");
            out.push(char::from(b'0' + f.components()));
            out.push('"');
        }
        out.push_str(" format=\"ascii\">\n");
        write_tuples(out, f, "          ");
        out.push_str("        </DataArray>\n");
    }
    push_all(out, &["      </", tag, ">\n"]);
}

pub fn export_vtu_xml(mesh: &VtkMesh) -> Result<String, VtkError> {
    mesh.validate()?;
    let total_nodes: usize = mesh.cells.iter().map(|c| c.nodes.len()).sum();
    let est = 1024
        + mesh.points.len() * 46
        + total_nodes * 7
        + mesh.cells.len() * 34
        + field_bytes(&mesh.point_data, 10)
        + field_bytes(&mesh.cell_data, 10);
    let mut out = String::with_capacity(est);
    out.push_str("<?xml version=\"1.0\"?>\n<VTKFile type=\"UnstructuredGrid\" version=\"0.1\" byte_order=\"LittleEndian\">\n  <UnstructuredGrid>\n    <Piece NumberOfPoints=\"");
    push_usize(&mut out, mesh.points.len());
    out.push_str("\" NumberOfCells=\"");
    push_usize(&mut out, mesh.cells.len());
    out.push_str("\">\n");
    write_xml_data_section(&mut out, "PointData", &mesh.point_data);
    write_xml_data_section(&mut out, "CellData", &mesh.cell_data);
    out.push_str("      <Points>\n        <DataArray type=\"Float64\" Name=\"Points\" NumberOfComponents=\"3\" format=\"ascii\">\n");
    for p in &mesh.points {
        push_vec3(&mut out, "          ", p.x, p.y, p.z);
    }
    out.push_str("        </DataArray>\n      </Points>\n      <Cells>\n        <DataArray type=\"Int64\" Name=\"connectivity\" format=\"ascii\">\n");
    for c in &mesh.cells {
        out.push_str("          ");
        for (i, &n) in c.nodes.iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            push_usize(&mut out, n);
        }
        out.push('\n');
    }
    out.push_str("        </DataArray>\n        <DataArray type=\"Int64\" Name=\"offsets\" format=\"ascii\">\n");
    let mut off = 0usize;
    for c in &mesh.cells {
        off += c.nodes.len();
        out.push_str("          ");
        push_usize(&mut out, off);
        out.push('\n');
    }
    out.push_str("        </DataArray>\n        <DataArray type=\"UInt8\" Name=\"types\" format=\"ascii\">\n");
    for c in &mesh.cells {
        push_all(&mut out, &["          ", c.kind.code_str(), "\n"]);
    }
    out.push_str(
        "        </DataArray>\n      </Cells>\n    </Piece>\n  </UnstructuredGrid>\n</VTKFile>\n",
    );
    Ok(out)
}

#[cfg(test)]
#[path = "vtk.test.rs"]
mod tests;
