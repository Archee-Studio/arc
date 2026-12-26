use core::fmt::{self, Write};
use core::ops::{Add, Div, Mul, Neg, Sub};

const U: u32 = u32::MAX;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Var(pub u32);
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dual {
    pub val: f64,
    pub dot: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dual4 {
    pub val: f64,
    pub dot: [f64; 4],
}
impl Dual4 {
    pub const fn new(val: f64, dot: [f64; 4]) -> Self {
        Self { val, dot }
    }
}
macro_rules! du { ($($m:ident => $o:ident),+) => { $(pub fn $m(self) -> Self { self.u(Op::$o, 0.0) })+ }; }
macro_rules! db { ($($t:ident::$f:ident => $o:ident),+) => { $(impl $t for Dual { type Output=Self; fn $f(self,o:Self)->Self{self.b(o,Op::$o)} })+ }; }
impl Dual {
    pub const fn new(val: f64, dot: f64) -> Self {
        Self { val, dot }
    }
    pub const fn constant(val: f64) -> Self {
        Self { val, dot: 0.0 }
    }
    pub const fn variable(val: f64) -> Self {
        Self { val, dot: 1.0 }
    }
    fn u(self, op: Op, p: f64) -> Self {
        let (v, d, _) = eop(op, self.val, 0.0, p);
        Self::new(v, d * self.dot)
    }
    fn b(self, o: Self, op: Op) -> Self {
        let (v, l, r) = eop(op, self.val, o.val, 0.0);
        Self::new(v, l * self.dot + r * o.dot)
    }
    du!(sin=>Sin,cos=>Cos,exp=>Exp,ln=>Ln,sqrt=>Sqrt,sq=>Sq);
    pub fn pow_const(self, p: f64) -> Self {
        self.u(Op::PowConst, p)
    }
    pub fn hypot(self, o: Self) -> Self {
        self.b(o, Op::Hypot)
    }
    pub fn atan2(self, x: Self) -> Self {
        self.b(x, Op::Atan2)
    }
}
db!(Add::add=>Add,Sub::sub=>Sub,Mul::mul=>Mul,Div::div=>Div);
impl Neg for Dual {
    type Output = Self;
    fn neg(self) -> Self {
        self.u(Op::Neg, 0.0)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdError {
    Validation(String),
    Singular(usize),
    Format,
}
impl fmt::Display for AdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Validation(m) => f.write_str(m),
            Self::Singular(c) => write!(f, "singular {c}"),
            Self::Format => f.write_str("fmt"),
        }
    }
}
impl From<fmt::Error> for AdError {
    fn from(_err: fmt::Error) -> Self {
        Self::Format
    }
}
impl std::error::Error for AdError {}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Op {
    Input,
    Const,
    Add,
    Sub,
    Mul,
    Div,
    Neg,
    Sin,
    Cos,
    Exp,
    Ln,
    Sqrt,
    Sq,
    PowConst,
    Hypot,
    Atan2,
}
impl Op {
    #[inline]
    fn ar(self) -> u8 {
        match self {
            Self::Input | Self::Const => 0,
            Self::Add | Self::Sub | Self::Mul | Self::Div | Self::Hypot | Self::Atan2 => 2,
            _ => 1,
        }
    }
}
#[inline]
fn ix(v: u32) -> usize {
    usize::try_from(v).unwrap_or(usize::MAX)
}
#[inline]
fn u3(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(U)
}
#[inline]
fn gf(s: &[f64], i: usize) -> f64 {
    s.get(i).copied().unwrap_or(0.0)
}
#[inline]
fn g4(s: &[[f64; 4]], i: usize) -> [f64; 4] {
    s.get(i).copied().unwrap_or([0.0; 4])
}
#[inline]
fn gu(s: &[u32], i: usize) -> u32 {
    s.get(i).copied().unwrap_or(0)
}
#[inline]
fn sf(s: &mut [f64], i: usize, v: f64) {
    if let Some(x) = s.get_mut(i) {
        *x = v;
    }
}
#[inline]
fn af(s: &mut [f64], i: usize, v: f64) {
    if let Some(x) = s.get_mut(i) {
        *x += v;
    }
}
#[inline]
fn s4(s: &mut [[f64; 4]], i: usize, v: [f64; 4]) {
    if let Some(x) = s.get_mut(i) {
        *x = v;
    }
}
#[inline]
fn l1(a: f64, d: [f64; 4]) -> [f64; 4] {
    [a * d[0], a * d[1], a * d[2], a * d[3]]
}
#[inline]
fn l2(a: f64, u: [f64; 4], b: f64, w: [f64; 4]) -> [f64; 4] {
    [
        a * u[0] + b * w[0],
        a * u[1] + b * w[1],
        a * u[2] + b * w[2],
        a * u[3] + b * w[3],
    ]
}
#[inline]
fn eop(op: Op, a: f64, b: f64, p: f64) -> (f64, f64, f64) {
    match op {
        Op::Input | Op::Const => (p, 0.0, 0.0),
        Op::Add => (a + b, 1.0, 1.0),
        Op::Sub => (a - b, 1.0, -1.0),
        Op::Mul => (a * b, b, a),
        Op::Div => {
            let i = 1.0 / b;
            let v = a * i;
            (v, i, -v * i)
        }
        Op::Neg => (-a, -1.0, 0.0),
        Op::Sin => {
            let (s, c) = a.sin_cos();
            (s, c, 0.0)
        }
        Op::Cos => {
            let (s, c) = a.sin_cos();
            (c, -s, 0.0)
        }
        Op::Exp => {
            let e = a.exp();
            (e, e, 0.0)
        }
        Op::Ln => (a.ln(), if a > 0.0 { 1.0 / a } else { 0.0 }, 0.0),
        Op::Sqrt => {
            let s = a.sqrt();
            (s, if s > 0.0 { 0.5 / s } else { 0.0 }, 0.0)
        }
        Op::Sq => (a * a, 2.0 * a, 0.0),
        Op::PowConst => (
            a.powf(p),
            if p.abs() < f64::MIN_POSITIVE {
                0.0
            } else {
                p * a.powf(p - 1.0)
            },
            0.0,
        ),
        Op::Hypot => {
            let r = a.hypot(b);
            if r > 0.0 {
                (r, a / r, b / r)
            } else {
                (r, 0.0, 0.0)
            }
        }
        Op::Atan2 => {
            let d = b * b + a * a;
            if d > 0.0 {
                (a.atan2(b), b / d, -a / d)
            } else {
                (a.atan2(b), 0.0, 0.0)
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct AdWorkspace {
    v: Vec<f64>,
    dl: Vec<f64>,
    dr: Vec<f64>,
    ds: Vec<f64>,
    d4: Vec<[f64; 4]>,
    adj: Vec<f64>,
    sd4: Vec<[f64; 4]>,
    sd1: Vec<f64>,
}
impl AdWorkspace {
    pub fn new() -> Self {
        Self::default()
    }
}
macro_rules! tb { ($($m:ident=>$o:ident),+) => { $(pub fn $m(&mut self,a:Var,b:Var)->Var{self.push(Op::$o,a.0,b.0,0.0)})+ }; }
macro_rules! tu { ($($m:ident=>$o:ident),+) => { $(pub fn $m(&mut self,a:Var)->Var{self.push(Op::$o,a.0,0,0.0)})+ }; }

#[derive(Clone, Debug, Default)]
pub struct AdTape {
    op: Vec<Op>,
    l: Vec<u32>,
    r: Vec<u32>,
    a: Vec<f64>,
    nin: usize,
    out: Vec<Var>,
}
impl AdTape {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn num_inputs(&self) -> usize {
        self.nin
    }
    pub fn num_outputs(&self) -> usize {
        self.out.len()
    }
    pub fn num_ops(&self) -> usize {
        self.op.len()
    }
    fn push(&mut self, op: Op, l: u32, r: u32, a: f64) -> Var {
        let id = u3(self.op.len());
        self.op.push(op);
        self.l.push(l);
        self.r.push(r);
        self.a.push(a);
        Var(id)
    }
    pub fn input(&mut self) -> Var {
        let i = u3(self.nin);
        self.nin += 1;
        self.push(Op::Input, i, 0, 0.0)
    }
    pub fn constant(&mut self, v: f64) -> Var {
        self.push(Op::Const, 0, 0, v)
    }
    pub fn output(&mut self, v: Var) {
        self.out.push(v);
    }
    pub fn pow_const(&mut self, a: Var, p: f64) -> Var {
        self.push(Op::PowConst, a.0, 0, p)
    }
    tb!(add=>Add,sub=>Sub,mul=>Mul,div=>Div,hypot=>Hypot,atan2=>Atan2);
    tu!(neg=>Neg,sin=>Sin,cos=>Cos,exp=>Exp,ln=>Ln,sqrt=>Sqrt,sq=>Sq);

    #[inline]
    fn nd(&self, i: usize) -> (usize, usize, f64) {
        (ix(gu(&self.l, i)), ix(gu(&self.r, i)), gf(&self.a, i))
    }
    fn chk(&self) -> Result<(), AdError> {
        let n = self.op.len();
        if n >= ix(U)
            || self.nin >= ix(U)
            || self.l.len() != n
            || self.r.len() != n
            || self.a.len() != n
        {
            return Err(err("tape"));
        }
        for (i, &op) in self.op.iter().enumerate() {
            let (l, r, _) = self.nd(i);
            let ar = op.ar();
            if (op == Op::Input && l >= self.nin) || (ar >= 1 && l >= i) || (ar == 2 && r >= i) {
                return Err(err("op"));
            }
        }
        if self.out.iter().any(|o| ix(o.0) >= n) {
            return Err(err("out"));
        }
        Ok(())
    }
    fn chk_x(&self, x: &[f64]) -> Result<(), AdError> {
        self.chk()?;
        if x.len() != self.nin {
            Err(err("x"))
        } else {
            Ok(())
        }
    }
    fn fwd(&self, x: &[f64], t: &[f64], w: &mut AdWorkspace, md: u8) {
        let n = self.op.len();
        w.v.resize(n, 0.0);
        if md == 1 {
            w.dl.resize(n, 0.0);
            w.dr.resize(n, 0.0);
        } else if md == 2 {
            w.ds.resize(n, 0.0);
        }
        for (i, &op) in self.op.iter().enumerate() {
            let (l, r, a) = self.nd(i);
            let (v, dl, dr) = if op == Op::Input {
                (gf(x, l), 0.0, 0.0)
            } else if op == Op::Const {
                (a, 0.0, 0.0)
            } else {
                eop(op, gf(&w.v, l), gf(&w.v, r), a)
            };
            sf(&mut w.v, i, v);
            if md == 1 {
                sf(&mut w.dl, i, dl);
                sf(&mut w.dr, i, dr);
            } else if md == 2 {
                let d = if op == Op::Input {
                    gf(t, l)
                } else if op == Op::Const {
                    0.0
                } else {
                    dl * gf(&w.ds, l) + if op.ar() == 2 { dr * gf(&w.ds, r) } else { 0.0 }
                };
                sf(&mut w.ds, i, d);
            }
        }
    }
    pub fn eval_into(&self, x: &[f64], y: &mut [f64], w: &mut AdWorkspace) -> Result<(), AdError> {
        self.chk_x(x)?;
        if y.len() != self.out.len() {
            return Err(err("y"));
        }
        self.fwd(x, &[], w, 0);
        for (d, &o) in y.iter_mut().zip(&self.out) {
            *d = gf(&w.v, ix(o.0));
        }
        Ok(())
    }
    pub fn eval(&self, x: &[f64]) -> Result<Vec<f64>, AdError> {
        let (mut w, mut y) = (AdWorkspace::new(), vec![0.0; self.out.len()]);
        self.eval_into(x, &mut y, &mut w)?;
        Ok(y)
    }
    pub fn forward_jvp_into(
        &self,
        x: &[f64],
        t: &[f64],
        y: &mut [f64],
        w: &mut AdWorkspace,
    ) -> Result<(), AdError> {
        self.chk_x(x)?;
        if t.len() != self.nin || y.len() != self.out.len() {
            return Err(err("jvp"));
        }
        self.fwd(x, t, w, 2);
        for (d, &o) in y.iter_mut().zip(&self.out) {
            *d = gf(&w.ds, ix(o.0));
        }
        Ok(())
    }
    pub fn forward_jvp(&self, x: &[f64], t: &[f64]) -> Result<Vec<f64>, AdError> {
        let (mut w, mut y) = (AdWorkspace::new(), vec![0.0; self.out.len()]);
        self.forward_jvp_into(x, t, &mut y, &mut w)?;
        Ok(y)
    }
    pub fn reverse_vjp_into(
        &self,
        x: &[f64],
        c: &[f64],
        g: &mut [f64],
        w: &mut AdWorkspace,
    ) -> Result<(), AdError> {
        self.chk_x(x)?;
        if c.len() != self.out.len() || g.len() != self.nin {
            return Err(err("vjp"));
        }
        self.fwd(x, &[], w, 1);
        w.adj.resize(self.op.len(), 0.0);
        w.adj.fill(0.0);
        g.fill(0.0);
        for (&o, &v) in self.out.iter().zip(c) {
            af(&mut w.adj, ix(o.0), v);
        }
        for (i, &op) in self.op.iter().enumerate().rev() {
            let (a, (l, r, _), ar) = (gf(&w.adj, i), self.nd(i), op.ar());
            if op == Op::Input {
                af(g, l, a);
            } else if ar >= 1 {
                af(&mut w.adj, l, a * gf(&w.dl, i));
                if ar == 2 {
                    af(&mut w.adj, r, a * gf(&w.dr, i));
                }
            }
        }
        Ok(())
    }
    pub fn reverse_vjp(&self, x: &[f64], c: &[f64]) -> Result<Vec<f64>, AdError> {
        let (mut w, mut g) = (AdWorkspace::new(), vec![0.0; self.nin]);
        self.reverse_vjp_into(x, c, &mut g, &mut w)?;
        Ok(g)
    }
    pub fn sparsity(&self) -> Result<SparsityCsr, AdError> {
        self.chk()?;
        let nw = self.nin.div_ceil(64);
        let mut b = vec![0u64; self.op.len() * nw];
        if nw > 0 {
            for (i, &op) in self.op.iter().enumerate() {
                let (d, (l, r, a), ar) = (i * nw, self.nd(i), op.ar());
                if op == Op::Input {
                    if let Some(s) = b.get_mut(d + l / 64) {
                        *s |= 1u64 << (l % 64);
                    }
                } else if op == Op::PowConst && a.abs() < f64::MIN_POSITIVE {
                    continue;
                } else if ar >= 1 {
                    for k in 0..nw {
                        let v = b.get(l * nw + k).copied().unwrap_or(0)
                            | if ar == 2 {
                                b.get(r * nw + k).copied().unwrap_or(0)
                            } else {
                                0
                            };
                        if let Some(s) = b.get_mut(d + k) {
                            *s = v;
                        }
                    }
                }
            }
        }
        Ok(SparsityCsr::from_bits(self.nin, &self.out, nw, &b))
    }
    fn sw5(&self, x: &[f64], w: &mut AdWorkspace) {
        for (i, &op) in self.op.iter().enumerate() {
            let (l, r, a) = self.nd(i);
            let (v, a4, a1) = if op == Op::Input {
                (gf(x, l), g4(&w.sd4, l), gf(&w.sd1, l))
            } else if op == Op::Const {
                (a, [0.0; 4], 0.0)
            } else {
                let (v, dl, dr) = eop(op, gf(&w.v, l), gf(&w.v, r), a);
                let (u4, u1) = (g4(&w.d4, l), gf(&w.ds, l));
                if op.ar() == 2 {
                    (v, l2(dl, u4, dr, g4(&w.d4, r)), dl * u1 + dr * gf(&w.ds, r))
                } else {
                    (v, l1(dl, u4), dl * u1)
                }
            };
            sf(&mut w.v, i, v);
            s4(&mut w.d4, i, a4);
            sf(&mut w.ds, i, a1);
        }
    }
    fn sw0(&self, x: &[f64], w: &mut AdWorkspace, sd: usize) {
        for (i, &op) in self.op.iter().enumerate() {
            let (l, r, a) = self.nd(i);
            let (v, dl, dr, d) = if op == Op::Input {
                (gf(x, l), 0.0, 0.0, g4(&w.sd4, l))
            } else if op == Op::Const {
                (a, 0.0, 0.0, [0.0; 4])
            } else {
                let (v, dl, dr) = eop(op, gf(&w.v, l), gf(&w.v, r), a);
                (
                    v,
                    dl,
                    dr,
                    if op.ar() == 2 {
                        l2(dl, g4(&w.d4, l), dr, g4(&w.d4, r))
                    } else {
                        l1(dl, g4(&w.d4, l))
                    },
                )
            };
            sf(&mut w.v, i, v);
            s4(&mut w.d4, i, d);
            if sd > 0 {
                sf(&mut w.dl, i, dl);
                sf(&mut w.dr, i, dr);
            }
        }
    }
    fn swc(&self, w: &mut AdWorkspace, wd: usize) {
        for (i, &op) in self.op.iter().enumerate() {
            let ((l, r, _), ar) = (self.nd(i), op.ar());
            if wd > 0 {
                let d = if op == Op::Input {
                    g4(&w.sd4, l)
                } else if ar == 2 {
                    l2(gf(&w.dl, i), g4(&w.d4, l), gf(&w.dr, i), g4(&w.d4, r))
                } else if ar == 1 {
                    l1(gf(&w.dl, i), g4(&w.d4, l))
                } else {
                    [0.0; 4]
                };
                s4(&mut w.d4, i, d);
            } else {
                let d = if op == Op::Input {
                    gf(&w.sd1, l)
                } else if ar == 2 {
                    gf(&w.dl, i) * gf(&w.ds, l) + gf(&w.dr, i) * gf(&w.ds, r)
                } else if ar == 1 {
                    gf(&w.dl, i) * gf(&w.ds, l)
                } else {
                    0.0
                };
                sf(&mut w.ds, i, d);
            }
        }
    }
    pub fn sparse_jacobian_values_into(
        &self,
        x: &[f64],
        sp: &SparsityCsr,
        col: &ColumnColoring,
        vals: &mut [f64],
        w: &mut AdWorkspace,
    ) -> Result<(), AdError> {
        self.chk_x(x)?;
        if sp.num_rows != self.out.len() || sp.num_cols != self.nin || vals.len() != sp.nnz() {
            return Err(err("sp"));
        }
        if col.groups.is_empty() {
            vals.fill(0.0);
            return Ok(());
        }
        let (k, n) = (col.num_colors, self.op.len());
        w.v.resize(n, 0.0);
        w.d4.resize(n, [0.0; 4]);
        w.ds.resize(n, 0.0);
        if k > 5 {
            w.dl.resize(n, 0.0);
            w.dr.resize(n, 0.0);
        }
        w.sd4.resize(self.nin, [0.0; 4]);
        w.sd4.fill([0.0; 4]);
        w.sd1.resize(self.nin, 0.0);
        w.sd1.fill(0.0);
        if k == 5 {
            sd4(col, 0, 4, &mut w.sd4, 1.0);
            if let Some(g) = col.groups.get(4) {
                for &c in g {
                    sf(&mut w.sd1, ix(c), 1.0);
                }
            }
            self.sw5(x, w);
            scat(sp, &self.out, col, 0, 4, w, vals);
            scat(sp, &self.out, col, 4, 1, w, vals);
            return Ok(());
        }
        let mut b = 0usize;
        while b < k {
            let ln = (k - b).min(4);
            if ln == 1 && b > 0 {
                if let Some(g) = col.groups.get(b) {
                    for &c in g {
                        sf(&mut w.sd1, ix(c), 1.0);
                    }
                }
                self.swc(w, 0);
                scat(sp, &self.out, col, b, 1, w, vals);
            } else {
                sd4(col, b, ln, &mut w.sd4, 1.0);
                if b == 0 {
                    self.sw0(x, w, usize::from(k > 4));
                } else {
                    self.swc(w, 1);
                }
                scat(sp, &self.out, col, b, ln, w, vals);
                sd4(col, b, ln, &mut w.sd4, 0.0);
            }
            b += ln;
        }
        Ok(())
    }
    pub fn sparse_jacobian_colored_with(
        &self,
        x: &[f64],
        sp: &SparsityCsr,
        col: &ColumnColoring,
        w: &mut AdWorkspace,
    ) -> Result<SparseMatrix, AdError> {
        let mut values = vec![0.0; sp.nnz()];
        self.sparse_jacobian_values_into(x, sp, col, &mut values, w)?;
        Ok(SparseMatrix {
            sparsity: sp.clone(),
            values,
        })
    }
    pub fn sparse_jacobian_colored(&self, x: &[f64]) -> Result<SparseMatrix, AdError> {
        let sp = self.sparsity()?;
        let col = sp.color_columns();
        self.sparse_jacobian_colored_with(x, &sp, &col, &mut AdWorkspace::new())
    }
    pub fn implicit_sensitivity(&self, st: &[f64], pr: &[f64]) -> Result<Vec<f64>, AdError> {
        let (n, m) = (st.len(), pr.len());
        if self.out.len() != n || self.nin != n + m {
            return Err(err("imp"));
        }
        let mut x = Vec::with_capacity(n + m);
        x.extend_from_slice(st);
        x.extend_from_slice(pr);
        let j = self.sparse_jacobian_colored(&x)?;
        let (mut jx, mut rhs) = (vec![0.0; n * n], vec![0.0; n * m]);
        for r in 0..n {
            let (s, e) = j.sparsity.rg(r);
            for p in s..e {
                let (c, v) = (ix(gu(&j.sparsity.col_indices, p)), gf(&j.values, p));
                if c < n {
                    sf(&mut jx, r * n + c, v);
                } else {
                    sf(&mut rhs, r * m + (c - n), -v);
                }
            }
        }
        lu_solve(n, m, &mut jx, &mut rhs)?;
        Ok(rhs)
    }
    pub fn emit_c99(&self, fn_name: &str) -> Result<String, AdError> {
        self.emit(fn_name, 1)
    }
    pub fn emit_rust(&self, fn_name: &str) -> Result<String, AdError> {
        self.emit(fn_name, 0)
    }
    fn emit(&self, nm: &str, c: u8) -> Result<String, AdError> {
        self.chk()?;
        vid(nm)?;
        let (n, m, mut o) = (
            self.nin,
            self.out.len(),
            String::with_capacity(256 + self.op.len() * 64),
        );
        if c > 0 {
            writeln!(
                o,
                "#include <math.h>\n\nvoid {nm}(const double *x, double *y, double *g) {{"
            )?;
        } else {
            writeln!(
                o,
                "pub fn {nm}(x: &[f64; {n}], y: &mut [f64; {m}], g: &mut [f64; {n}]) {{"
            )?;
        }
        for (i, &op) in self.op.iter().enumerate() {
            let (l, r, a) = (gu(&self.l, i), gu(&self.r, i), gf(&self.a, i));
            writeln!(
                o,
                "    {} v{i}{} = {};",
                if c > 0 { "const double" } else { "let" },
                if c > 0 { "" } else { ": f64" },
                ex(c, op, l, r, a)
            )?;
        }
        for (k, &ov) in self.out.iter().enumerate() {
            writeln!(o, "    y[{k}] = v{};", ov.0)?;
        }
        if c > 0 {
            for j in 0..n {
                writeln!(o, "    g[{j}] = 0.0;")?;
            }
            for i in 0..self.op.len() {
                writeln!(o, "    double a{i} = 0.0;")?;
            }
        } else {
            writeln!(o, "    g.fill(0.0);")?;
            for i in 0..self.op.len() {
                writeln!(o, "    let mut a{i}: f64 = 0.0;")?;
            }
        }
        for &ov in &self.out {
            writeln!(o, "    a{} += 1.0;", ov.0)?;
        }
        for (i, &op) in self.op.iter().enumerate().rev() {
            wr_rev(
                &mut o,
                c,
                i,
                op,
                gu(&self.l, i),
                gu(&self.r, i),
                gf(&self.a, i),
            )?;
        }
        writeln!(o, "}}")?;
        Ok(o)
    }
}
fn err(m: &str) -> AdError {
    AdError::Validation(m.to_owned())
}

fn sd4(col: &ColumnColoring, b: usize, ln: usize, sd: &mut [[f64; 4]], v: f64) {
    for l in 0..ln {
        if let Some(cs) = col.groups.get(b + l) {
            for &c in cs {
                if let Some(s) = sd.get_mut(ix(c)).and_then(|a| a.get_mut(l)) {
                    *s = v;
                }
            }
        }
    }
}
fn scat(
    sp: &SparsityCsr,
    out: &[Var],
    col: &ColumnColoring,
    b: usize,
    ln: usize,
    w: &AdWorkspace,
    vals: &mut [f64],
) {
    let hi = b + ln;
    for (r, &ov) in out.iter().enumerate() {
        let (row, d1, (s, e)) = (g4(&w.d4, ix(ov.0)), gf(&w.ds, ix(ov.0)), sp.rg(r));
        for p in s..e {
            let c = ix(col
                .colors
                .get(ix(gu(&sp.col_indices, p)))
                .copied()
                .unwrap_or(U));
            if c >= b && c < hi {
                sf(
                    vals,
                    p,
                    if ln == 1 && b > 0 {
                        d1
                    } else {
                        row.get(c - b).copied().unwrap_or(0.0)
                    },
                );
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SparsityCsr {
    pub num_rows: usize,
    pub num_cols: usize,
    pub row_offsets: Vec<u32>,
    pub col_indices: Vec<u32>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnColoring {
    pub colors: Vec<u32>,
    pub num_colors: usize,
    pub groups: Vec<Vec<u32>>,
}
impl SparsityCsr {
    fn from_bits(nc: usize, out: &[Var], nw: usize, bits: &[u64]) -> Self {
        let (mut ro, mut ci) = (Vec::with_capacity(out.len() + 1), Vec::new());
        ro.push(0);
        for &ov in out {
            let off = ix(ov.0) * nw;
            for w in 0..nw {
                let mut wd = bits.get(off + w).copied().unwrap_or(0);
                while wd != 0 {
                    let c = w * 64 + ix(wd.trailing_zeros());
                    if c < nc {
                        ci.push(u3(c));
                    }
                    wd &= wd - 1;
                }
            }
            ro.push(u3(ci.len()));
        }
        Self {
            num_rows: out.len(),
            num_cols: nc,
            row_offsets: ro,
            col_indices: ci,
        }
    }
    pub fn nnz(&self) -> usize {
        self.col_indices.len()
    }
    fn rg(&self, r: usize) -> (usize, usize) {
        (
            ix(gu(&self.row_offsets, r)),
            ix(gu(&self.row_offsets, r + 1)),
        )
    }
    pub fn row_cols(&self, r: usize) -> &[u32] {
        let (s, e) = self.rg(r);
        self.col_indices.get(s..e).unwrap_or(&[])
    }
    pub fn contains(&self, r: usize, c: usize) -> bool {
        u32::try_from(c)
            .ok()
            .is_some_and(|v| self.row_cols(r).binary_search(&v).is_ok())
    }
    pub fn color_columns(&self) -> ColumnColoring {
        let mut cnt = vec![0u32; self.num_cols];
        for &c in &self.col_indices {
            if let Some(s) = cnt.get_mut(ix(c)) {
                *s += 1;
            }
        }
        let (mut off, mut acc) = (Vec::with_capacity(self.num_cols + 1), 0u32);
        off.push(0);
        for &k in &cnt {
            acc += k;
            off.push(acc);
        }
        let (mut cur, mut rix) = (off.clone(), vec![0u32; self.col_indices.len()]);
        for r in 0..self.num_rows {
            for &c in self.row_cols(r) {
                if let Some(p) = cur.get_mut(ix(c)) {
                    let k = ix(*p);
                    *p += 1;
                    if let Some(d) = rix.get_mut(k) {
                        *d = u3(r);
                    }
                }
            }
        }
        let (mut colors, mut forb, mut groups) = (
            vec![U; self.num_cols],
            vec![0u32; self.num_cols + 1],
            Vec::<Vec<u32>>::new(),
        );
        for c in 0..self.num_cols {
            let (cs, ce) = (ix(gu(&off, c)), ix(gu(&off, c + 1)));
            if cs == ce {
                continue;
            }
            let st = u3(c + 1);
            for p in cs..ce {
                for &o in self.row_cols(ix(gu(&rix, p))) {
                    if ix(o) != c
                        && let Some(&oc) = colors.get(ix(o))
                        && oc != U
                        && let Some(f) = forb.get_mut(ix(oc))
                    {
                        *f = st;
                    }
                }
            }
            let mut ch = 0usize;
            while forb.get(ch).copied().unwrap_or(0) == st {
                ch += 1;
            }
            if let Some(s) = colors.get_mut(c) {
                *s = u3(ch);
            }
            while groups.len() <= ch {
                groups.push(Vec::new());
            }
            if let Some(g) = groups.get_mut(ch) {
                g.push(u3(c));
            }
        }
        ColumnColoring {
            num_colors: groups.len(),
            colors,
            groups,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SparseMatrix {
    pub sparsity: SparsityCsr,
    pub values: Vec<f64>,
}
impl SparseMatrix {
    pub fn get(&self, r: usize, c: usize) -> f64 {
        let Ok(c32) = u32::try_from(c) else {
            return 0.0;
        };
        let (s, e) = self.sparsity.rg(r);
        match self.sparsity.row_cols(r).binary_search(&c32) {
            Ok(k) if s + k < e => gf(&self.values, s + k),
            _ => 0.0,
        }
    }
    pub fn to_dense(&self) -> Vec<f64> {
        let mut d = vec![0.0; self.sparsity.num_rows * self.sparsity.num_cols];
        for r in 0..self.sparsity.num_rows {
            let (s, e) = self.sparsity.rg(r);
            for p in s..e {
                sf(
                    &mut d,
                    r * self.sparsity.num_cols + ix(gu(&self.sparsity.col_indices, p)),
                    gf(&self.values, p),
                );
            }
        }
        d
    }
}

fn lu_solve(n: usize, m: usize, a: &mut [f64], b: &mut [f64]) -> Result<(), AdError> {
    for k in 0..n {
        let (mut pr, mut pa) = (k, gf(a, k * n + k).abs());
        for r in (k + 1)..n {
            let v = gf(a, r * n + k).abs();
            if v > pa {
                pa = v;
                pr = r;
            }
        }
        if !pa.is_finite() || pa < 1e-14 {
            return Err(AdError::Singular(k));
        }
        if pr != k {
            for c in k..n {
                let (x, y) = (gf(a, k * n + c), gf(a, pr * n + c));
                sf(a, k * n + c, y);
                sf(a, pr * n + c, x);
            }
            for c in 0..m {
                let (x, y) = (gf(b, k * m + c), gf(b, pr * m + c));
                sf(b, k * m + c, y);
                sf(b, pr * m + c, x);
            }
        }
        let d = gf(a, k * n + k);
        for r in (k + 1)..n {
            let f = gf(a, r * n + k) / d;
            sf(a, r * n + k, 0.0);
            for c in (k + 1)..n {
                af(a, r * n + c, -f * gf(a, k * n + c));
            }
            for c in 0..m {
                af(b, r * m + c, -f * gf(b, k * m + c));
            }
        }
    }
    for k in (0..n).rev() {
        let d = gf(a, k * n + k);
        for c in 0..m {
            let mut s = gf(b, k * m + c);
            for j in (k + 1)..n {
                s -= gf(a, k * n + j) * gf(b, j * m + c);
            }
            sf(b, k * m + c, s / d);
        }
    }
    Ok(())
}
fn vid(s: &str) -> Result<(), AdError> {
    let mut c = s.chars();
    let Some(f) = c.next() else {
        return Err(err("id"));
    };
    if !(f.is_ascii_alphabetic() || f == '_') || !c.all(|x| x.is_ascii_alphanumeric() || x == '_') {
        return Err(err("id"));
    }
    Ok(())
}
fn ff(v: f64) -> String {
    let s = format!("{v:.17}");
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{s}.0")
    }
}
fn f1(c: u8, cn: &str, rn: &str, l: u32) -> String {
    if c > 0 {
        format!("{cn}(v{l})")
    } else {
        format!("v{l}.{rn}()")
    }
}
fn f2(c: u8, nm: &str, l: u32, r: u32) -> String {
    if c > 0 {
        format!("{nm}(v{l}, v{r})")
    } else {
        format!("v{l}.{nm}(v{r})")
    }
}
fn ex(c: u8, op: Op, l: u32, r: u32, a: f64) -> String {
    match op {
        Op::Input => format!("x[{l}]"),
        Op::Const => ff(a),
        Op::Add => format!("v{l}+v{r}"),
        Op::Sub => format!("v{l}-v{r}"),
        Op::Mul => format!("v{l}*v{r}"),
        Op::Div => format!("v{l}/v{r}"),
        Op::Neg => format!("-v{l}"),
        Op::Sq => format!("v{l}*v{l}"),
        Op::Sin => f1(c, "sin", "sin", l),
        Op::Cos => f1(c, "cos", "cos", l),
        Op::Exp => f1(c, "exp", "exp", l),
        Op::Ln => f1(c, "log", "ln", l),
        Op::Sqrt => f1(c, "sqrt", "sqrt", l),
        Op::PowConst => {
            if c > 0 {
                format!("pow(v{l},{})", ff(a))
            } else {
                format!("v{l}.powf({})", ff(a))
            }
        }
        Op::Hypot => f2(c, "hypot", l, r),
        Op::Atan2 => f2(c, "atan2", l, r),
    }
}
fn wr_rev(o: &mut String, c: u8, i: usize, op: Op, l: u32, r: u32, a: f64) -> Result<(), AdError> {
    let (p, q) = if c > 0 { ("(", ")") } else { ("", "") };
    let s = match op {
        Op::Input => format!("g[{l}] += a{i};"),
        Op::Const => String::new(),
        Op::Add => format!("a{l} += a{i}; a{r} += a{i};"),
        Op::Sub => format!("a{l} += a{i}; a{r} -= a{i};"),
        Op::Mul => format!("a{l} += a{i}*v{r}; a{r} += a{i}*v{l};"),
        Op::Div => format!("a{l} += a{i}/v{r}; a{r} -= a{i}*v{i}/v{r};"),
        Op::Neg => format!("a{l} -= a{i};"),
        Op::Exp => format!("a{l} += a{i}*v{i};"),
        Op::Ln => format!("a{l} += a{i}/v{l};"),
        Op::Sqrt => format!("a{l} += a{i}*(0.5/v{i});"),
        Op::Sq => format!("a{l} += a{i}*(2.0*v{l});"),
        Op::Sin => format!("a{l} += a{i}*{};", f1(c, "cos", "cos", l)),
        Op::Cos => format!("a{l} -= a{i}*{};", f1(c, "sin", "sin", l)),
        Op::PowConst if a.abs() >= f64::MIN_POSITIVE => format!(
            "a{l} += a{i}*({}*{});",
            ff(a),
            if c > 0 {
                format!("pow(v{l},{})", ff(a - 1.0))
            } else {
                format!("v{l}.powf({})", ff(a - 1.0))
            }
        ),
        Op::PowConst => String::new(),
        Op::Hypot => {
            format!("if {p}v{i}>0.0{q} {{ a{l} += a{i}*(v{l}/v{i}); a{r} += a{i}*(v{r}/v{i}); }}")
        }
        Op::Atan2 => format!(
            "{{ {} d=v{r}*v{r}+v{l}*v{l}; if {p}d>0.0{q} {{ a{l} += a{i}*(v{r}/d); a{r} -= a{i}*(v{l}/d); }} }}",
            if c > 0 { "const double" } else { "let" }
        ),
    };
    if !s.is_empty() {
        writeln!(o, "    {s}")?;
    }
    Ok(())
}
#[cfg(test)]
#[path = "sparse_ad.test.rs"]
mod tests;
