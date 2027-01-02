use std::collections::BTreeMap;

use arc_compiler::syntax::JoinKind;
use arc_kernel::geom::TopoId;
use arc_kernel::solid::{Box3, FeatureKind, Outline, Pose, Shape, Trim, V3, Vertex};

use crate::error::MachineError;
use crate::model::{Design, Even, Fact, Join, Node, Piece, Round, Seat, Shift, Step};
use crate::text::intern;
use crate::value::{Quantity, Value};

const FORM: u32 = 2;
const DEEP: usize = 200;

type Read<T> = Result<T, MachineError>;

fn broken(what: &str) -> MachineError {
    MachineError::Air(what.to_owned())
}

pub(crate) struct Input<'a> {
    bytes: &'a [u8],
    depth: usize,
}

impl Input<'_> {
    fn take<const N: usize>(&mut self) -> Read<[u8; N]> {
        let (head, rest) = self
            .bytes
            .split_first_chunk::<N>()
            .ok_or_else(|| broken("the machine ends too early"))?;
        self.bytes = rest;
        Ok(*head)
    }

    fn within<T>(&mut self, read: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        if self.depth >= DEEP {
            return Err(broken("the machine is nested too deep"));
        }
        self.depth += 1;
        let found = read(self);
        self.depth -= 1;
        found
    }
}

trait Wire: Sized {
    fn put(&self, out: &mut Vec<u8>);
    fn take(from: &mut Input<'_>) -> Read<Self>;
}

fn count(size: usize, out: &mut Vec<u8>) {
    out.extend_from_slice(&u64::try_from(size).unwrap_or(u64::MAX).to_le_bytes());
}

fn counted(from: &mut Input<'_>) -> Read<usize> {
    let size = usize::try_from(u64::from_le_bytes(from.take()?)).unwrap_or(usize::MAX);
    if size > from.bytes.len() {
        return Err(broken("a list is longer than the machine"));
    }
    Ok(size)
}

macro_rules! plain {
    ($($kind:ty),+) => {$(
        impl Wire for $kind {
            fn put(&self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_le_bytes());
            }
            fn take(from: &mut Input<'_>) -> Read<Self> {
                Ok(Self::from_le_bytes(from.take()?))
            }
        }
    )+};
}

macro_rules! record {
    ($($kind:ty { $($field:ident),+ })+) => {$(
        impl Wire for $kind {
            fn put(&self, out: &mut Vec<u8>) {
                let Self { $($field),+ } = self;
                $($field.put(out);)+
            }
            fn take(from: &mut Input<'_>) -> Read<Self> {
                from.within(|from| Ok(Self { $($field: Wire::take(from)?),+ }))
            }
        }
    )+};
}

macro_rules! choice {
    ($($kind:ty { $($code:literal = $name:ident),+ })+) => {$(
        impl Wire for $kind {
            fn put(&self, out: &mut Vec<u8>) {
                out.push(match self { $(Self::$name => $code),+ });
            }
            fn take(from: &mut Input<'_>) -> Read<Self> {
                match u8::take(from)? {
                    $($code => Ok(Self::$name),)+
                    _ => Err(broken(concat!("unknown ", stringify!($kind)))),
                }
            }
        }
    )+};
}

plain!(u8, i16, u32, u64, f64);

record! {
    V3 { x, y, z }
    Pose { at, x, y, z }
    Box3 { low, high }
    Vertex { x, y, bulge }
    Outline { vertices }
    Trim { shape, pose, kind }
    Quantity { base, dims, unit, fit, worked }
    Shift { name, size, from, to, stated, middle }
    Even { from, to, middle, host }
    Fact { name, value, input, hidden, per }
    Piece { shape, pose, cut, trims }
    Round { size, pieces, kind }
    Seat { hosts, lifted }
    Join { kind, targets, hosts, options }
    Step { path, on }
    Node {
        name, path, of, solid, cut, fused, facts, poses, pieces, piece_kinds, piece_edge_kinds,
        host, seat, sunk, loose, shifts, evens, rounds, rests, role, topo_id, paper, gone, per, joins,
        nodes
    }
    Design { root, overlaps, shared, order }
}

choice! {
    FeatureKind {
        0 = Plain, 1 = Chamfer, 2 = Fillet, 3 = Round, 4 = Thread, 5 = Knurl, 6 = Draft, 7 = Blend
    }
    JoinKind { 0 = Chain, 1 = On, 2 = In }
}

impl Wire for bool {
    fn put(&self, out: &mut Vec<u8>) {
        out.push(u8::from(*self));
    }

    fn take(from: &mut Input<'_>) -> Read<Self> {
        match u8::take(from)? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(broken("a flag is neither true nor false")),
        }
    }
}

impl Wire for String {
    fn put(&self, out: &mut Vec<u8>) {
        count(self.len(), out);
        out.extend_from_slice(self.as_bytes());
    }

    fn take(from: &mut Input<'_>) -> Read<Self> {
        let size = counted(from)?;
        let (text, rest) = from
            .bytes
            .split_at_checked(size)
            .ok_or_else(|| broken("a text ends too early"))?;
        from.bytes = rest;
        let text = std::str::from_utf8(text).map_err(|err| broken(&err.to_string()))?;
        Ok(text.to_owned())
    }
}

impl Wire for &'static str {
    fn put(&self, out: &mut Vec<u8>) {
        (*self).to_owned().put(out);
    }

    fn take(from: &mut Input<'_>) -> Read<Self> {
        String::take(from).map(intern)
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn put(&self, out: &mut Vec<u8>) {
        count(self.len(), out);
        for item in self {
            item.put(out);
        }
    }

    fn take(from: &mut Input<'_>) -> Read<Self> {
        let size = counted(from)?;
        (0..size).map(|_| T::take(from)).collect()
    }
}

impl<T: Wire> Wire for Option<T> {
    fn put(&self, out: &mut Vec<u8>) {
        self.is_some().put(out);
        if let Some(value) = self {
            value.put(out);
        }
    }

    fn take(from: &mut Input<'_>) -> Read<Self> {
        bool::take(from)?.then(|| T::take(from)).transpose()
    }
}

impl<A: Wire, B: Wire> Wire for (A, B) {
    fn put(&self, out: &mut Vec<u8>) {
        self.0.put(out);
        self.1.put(out);
    }

    fn take(from: &mut Input<'_>) -> Read<Self> {
        Ok((A::take(from)?, B::take(from)?))
    }
}

impl Wire for BTreeMap<String, Value> {
    fn put(&self, out: &mut Vec<u8>) {
        count(self.len(), out);
        for (name, value) in self {
            name.put(out);
            value.put(out);
        }
    }

    fn take(from: &mut Input<'_>) -> Read<Self> {
        Ok(Vec::<(String, Value)>::take(from)?.into_iter().collect())
    }
}

impl Wire for [i16; 5] {
    fn put(&self, out: &mut Vec<u8>) {
        for step in self {
            step.put(out);
        }
    }

    fn take(from: &mut Input<'_>) -> Read<Self> {
        let mut dims = [0; 5];
        for step in &mut dims {
            *step = i16::take(from)?;
        }
        Ok(dims)
    }
}

impl Wire for TopoId {
    fn put(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(self.as_bytes());
    }

    fn take(from: &mut Input<'_>) -> Read<Self> {
        Ok(Self::from_bytes(from.take()?))
    }
}

impl Wire for Shape {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Self::Extrude { outline, length } => {
                0_u8.put(out);
                outline.put(out);
                length.put(out);
            }
            Self::Turn { outline, sweep } => {
                1_u8.put(out);
                outline.put(out);
                sweep.put(out);
            }
            Self::Loft {
                sections,
                steps,
                smooth,
            } => {
                2_u8.put(out);
                sections.put(out);
                u64::try_from(*steps).unwrap_or(1).put(out);
                smooth.put(out);
            }
            Self::Sweep {
                outline,
                holes,
                path,
                twist,
                scale,
            } => {
                3_u8.put(out);
                outline.put(out);
                holes.put(out);
                path.put(out);
                twist.put(out);
                scale.put(out);
            }
            Self::Shell {
                inner,
                thickness,
                open,
            } => {
                4_u8.put(out);
                inner.as_ref().put(out);
                thickness.put(out);
                let raw: Vec<u64> = open
                    .iter()
                    .map(|idx| u64::try_from(*idx).unwrap_or(0))
                    .collect();
                raw.put(out);
            }
        }
    }

    fn take(from: &mut Input<'_>) -> Read<Self> {
        match u8::take(from)? {
            0 => Ok(Self::Extrude {
                outline: Outline::take(from)?,
                length: f64::take(from)?,
            }),
            1 => Ok(Self::Turn {
                outline: Outline::take(from)?,
                sweep: f64::take(from)?,
            }),
            2 => {
                let sections = Vec::<Vec<V3>>::take(from)?;
                let steps = usize::try_from(u64::take(from)?).unwrap_or(1);
                let smooth = bool::take(from)?;
                Ok(Self::Loft {
                    sections,
                    steps,
                    smooth,
                })
            }
            3 => Ok(Self::Sweep {
                outline: Outline::take(from)?,
                holes: Vec::<Outline>::take(from)?,
                path: Vec::<V3>::take(from)?,
                twist: f64::take(from)?,
                scale: f64::take(from)?,
            }),
            4 => {
                let inner = Box::new(Self::take(from)?);
                let thickness = f64::take(from)?;
                let raw = Vec::<u64>::take(from)?;
                let open = raw
                    .into_iter()
                    .filter_map(|v| usize::try_from(v).ok())
                    .collect();
                Ok(Self::Shell {
                    inner,
                    thickness,
                    open,
                })
            }
            _ => Err(broken("unknown shape")),
        }
    }
}

impl Wire for Value {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Self::Number(size) => {
                out.push(0);
                size.put(out);
            }
            Self::Text(text) => {
                out.push(1);
                text.put(out);
            }
            Self::Flag(flag) => {
                out.push(2);
                flag.put(out);
            }
            Self::List(items) => {
                out.push(3);
                items.put(out);
            }
            Self::Record(fields) => {
                out.push(4);
                fields.put(out);
            }
        }
    }

    fn take(from: &mut Input<'_>) -> Read<Self> {
        from.within(|from| match u8::take(from)? {
            0 => Quantity::take(from).map(Self::Number),
            1 => String::take(from).map(Self::Text),
            2 => bool::take(from).map(Self::Flag),
            3 => Vec::take(from).map(Self::List),
            4 => Vec::take(from).map(Self::Record),
            _ => Err(broken("unknown value")),
        })
    }
}

pub(crate) fn pack(design: &Design) -> Vec<u8> {
    let mut out = Vec::new();
    FORM.put(&mut out);
    design.put(&mut out);
    out
}

pub(crate) fn unpack(bytes: &[u8]) -> Read<Design> {
    let mut from = Input { bytes, depth: 0 };
    if u32::take(&mut from)? != FORM {
        return Err(broken("this machine was written by another version of arc"));
    }
    let design = Design::take(&mut from)?;
    if from.bytes.is_empty() {
        Ok(design)
    } else {
        Err(broken("something follows the machine"))
    }
}
