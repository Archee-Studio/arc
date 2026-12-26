use std::fmt::{self, Write as _};

use arc_solid::V3;

use crate::brep::Brep;

pub(super) const TINY: f64 = 1e-12;

struct StackBuf {
    buf: [u8; 64],
    len: usize,
}

impl fmt::Write for StackBuf {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let bytes = s.as_bytes();
        let take = bytes.len().min(self.buf.len().saturating_sub(self.len));
        if let (Some(d), Some(src)) = (
            self.buf.get_mut(self.len..self.len + take),
            bytes.get(..take),
        ) {
            d.copy_from_slice(src);
            self.len += take;
        }
        Ok(())
    }
}

pub(super) fn push_u(out: &mut String, mut n: usize) {
    if n == 0 {
        out.push('0');
        return;
    }
    let (mut d, mut p) = ([0u8; 20], 20);
    while n > 0 {
        p -= 1;
        if let Some(s) = d.get_mut(p) {
            *s = b'0' + u8::try_from(n % 10).unwrap_or(0);
        }
        n /= 10;
    }
    if let Some(s) = d.get(p..).and_then(|x| std::str::from_utf8(x).ok()) {
        out.push_str(s);
    }
}

pub(super) fn push_f(out: &mut String, value: f64) {
    let v = if value.abs() < TINY { 0.0 } else { value };
    let mut sb = StackBuf {
        buf: [0; 64],
        len: 0,
    };
    if write!(sb, "{v:.10}").is_err() {
        out.push_str("0.");
        return;
    }
    let t = sb
        .buf
        .get(..sb.len)
        .and_then(|s| std::str::from_utf8(s).ok())
        .unwrap_or("0.")
        .trim_end_matches('0');
    out.push_str(if t == "-0." { "0." } else { t });
}

pub(super) fn push_w(out: &mut String, text: &str) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for ch in text.chars() {
        match ch {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(ch),
            _ => {
                let (mut b, mut v) = ([0u8; 8], u32::from(ch));
                for s in b.iter_mut().rev() {
                    *s = HEX
                        .get(usize::try_from(v & 0xF).unwrap_or(0))
                        .copied()
                        .unwrap_or(b'0');
                    v >>= 4;
                }
                out.push_str("\\X4\\");
                if let Ok(s) = std::str::from_utf8(&b) {
                    out.push_str(s);
                }
                out.push_str("\\X0\\");
            }
        }
    }
}

pub(super) fn push_r(out: &mut String, id: usize) {
    out.push('#');
    push_u(out, id);
}

pub(super) fn push_list(out: &mut String, items: &[usize]) {
    push_seq(out, items, push_r);
}

pub(super) fn push_seq<T: Copy>(out: &mut String, items: &[T], f: fn(&mut String, T)) {
    out.push('(');
    for (i, &x) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        f(out, x);
    }
    out.push(')');
}

pub(super) fn estimate_bytes(parts: &[(String, Brep)]) -> usize {
    let mut t = 2048_usize;
    for (_, b) in parts {
        let faces: usize = b.shells.iter().map(|s| s.faces.len()).sum();
        let loops: usize = b
            .shells
            .iter()
            .flat_map(|s| &s.faces)
            .flat_map(|f| &f.loops)
            .map(Vec::len)
            .sum();
        t = t
            .saturating_add(b.corners.len().saturating_mul(96))
            .saturating_add(b.edges.len().saturating_mul(210))
            .saturating_add(faces.saturating_mul(260))
            .saturating_add(loops.saturating_mul(48));
    }
    t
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

pub(super) fn grips(points: &[V3]) -> (Vec<V3>, Vec<f64>) {
    let points = dedup_points(points);
    if points.len() < 2 {
        return (Vec::new(), Vec::new());
    }
    let closed = matches!((points.first(), points.last()), (Some(f), Some(l)) if points.len() >= 3 && (*f - *l).size() < 1e-9);
    let count = points.len();
    let at = |i: usize| points.get(i).copied().unwrap_or_default();
    let slope = |i: usize| {
        let (before, after) = match (i, closed) {
            (0, true) => (at(count - 2), at(1)),
            (0, false) => return None,
            (k, true) if k + 1 == count => (at(count - 2), at(1)),
            (k, false) if k + 1 == count => return None,
            (k, _) => (at(k - 1), at(k + 1)),
        };
        let here = at(i);
        let (a, b) = ((here - before).size(), (after - here).size());
        if !a.is_finite() || !b.is_finite() || a < TINY || b < TINY || a + b < TINY {
            return None;
        }
        Some(((here - before) * (b / a) + (after - here) * (a / b)) * (1.0 / (a + b)))
    };
    let (mut out, mut knots, mut reach) = (
        Vec::with_capacity((count - 1) * 3 + 1),
        Vec::with_capacity(count),
        0.0,
    );
    out.push(at(0));
    knots.push(0.0);
    for i in 1..count {
        let (a, b) = (at(i - 1), at(i));
        let size = (b - a).size();
        if !size.is_finite() || size < TINY {
            continue;
        }
        let chord = (b - a) * (1.0 / size);
        let (from, to) = (slope(i - 1), slope(i));
        let mirror = |o: Option<V3>| o.map_or(chord, |w| chord * (2.0 * chord.dot(w)) - w);
        out.push(a + from.unwrap_or_else(|| mirror(to)) * (size / 3.0));
        out.push(b - to.unwrap_or_else(|| mirror(from)) * (size / 3.0));
        out.push(b);
        reach += size;
        knots.push(reach);
    }
    (out, knots)
}
