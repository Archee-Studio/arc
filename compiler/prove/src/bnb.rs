use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

use arc_syntax::{Expr, ExprKind, Op};
use serde::{Deserialize, Serialize};

use super::interval::{Interval, IntervalError};

pub const MAX_BOXES: usize = 8192;
const INLINE_VARS: usize = 12;
const ZERO_IV: Interval = Interval { lo: 0.0, hi: 0.0 };

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProveConfig {
    pub max_boxes: usize,
    pub max_corner_vars: usize,
}

impl Default for ProveConfig {
    fn default() -> Self {
        Self {
            max_boxes: MAX_BOXES,
            max_corner_vars: super::corners::MAX_CORNER_VARS,
        }
    }
}

impl ProveConfig {
    #[must_use]
    pub const fn with_max_boxes(mut self, max_boxes: usize) -> Self {
        self.max_boxes = max_boxes;
        self
    }
    #[must_use]
    pub const fn with_max_corner_vars(mut self, max_corner_vars: usize) -> Self {
        self.max_corner_vars = max_corner_vars;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ProofVerdict {
    Proved {
        boxes_checked: usize,
        min_margin: f64,
    },
    Counterexample {
        witness: BTreeMap<String, f64>,
        observed: f64,
        bound: f64,
    },
    Undecided {
        remaining_boxes: usize,
        worst_bound: f64,
    },
    Unsupported {
        reason: String,
    },
}

impl ProofVerdict {
    #[must_use]
    pub const fn is_proved(&self) -> bool {
        matches!(self, Self::Proved { .. })
    }
    #[must_use]
    pub const fn is_refuted(&self) -> bool {
        matches!(self, Self::Counterexample { .. })
    }
    #[must_use]
    pub const fn status_name(&self) -> &'static str {
        match self {
            Self::Proved { .. } => "proved",
            Self::Counterexample { .. } => "counterexample",
            Self::Undecided { .. } => "undecided",
            Self::Unsupported { .. } => "unsupported",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoundKind {
    Closed,
    Open,
}

impl BoundKind {
    pub(crate) const fn is_strict(self) -> bool {
        matches!(self, Self::Open)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RelKind {
    Ge,
    Gt,
    Le,
    Lt,
    Eq,
    Ne,
}

pub(crate) fn rel_of(op: Op) -> Option<RelKind> {
    match op {
        Op::AtLeast => Some(RelKind::Ge),
        Op::More => Some(RelKind::Gt),
        Op::AtMost => Some(RelKind::Le),
        Op::Less => Some(RelKind::Lt),
        Op::Equal => Some(RelKind::Eq),
        Op::Differ => Some(RelKind::Ne),
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum OpCode {
    Const(Interval),
    Var(usize),
    Neg,
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Sqrt,
    Abs,
    Sin,
    Cos,
    Tan,
    Atan,
    Atan2,
    Exp,
    Ln,
    Min,
    Max,
    Hypot,
}

fn ie<T>(res: Result<T, IntervalError>) -> Result<T, String> {
    res.map_err(|e| e.to_string())
}

fn num_iv(value: f64, factor: Option<f64>) -> Result<Interval, String> {
    let n = ie(Interval::point(value))?;
    match factor {
        Some(f) => ie(n.mul(ie(Interval::point(f))?)),
        None => Ok(n),
    }
}

fn apply_bin(op: OpCode, l: Interval, r: Interval) -> Result<Interval, String> {
    match op {
        OpCode::Add => ie(l.add(r)),
        OpCode::Sub => ie(l.sub(r)),
        OpCode::Mul => ie(l.mul(r)),
        OpCode::Div => ie(l.div(r)),
        OpCode::Pow => ie(l.pow_real(r)),
        OpCode::Atan2 => ie(l.atan2(r)),
        OpCode::Min => Ok(l.min(r)),
        OpCode::Max => Ok(l.max(r)),
        OpCode::Hypot => ie(l.hypot(r)),
        _ => Err("bad binop".to_owned()),
    }
}

fn apply_un(op: OpCode, x: Interval) -> Result<Interval, String> {
    match op {
        OpCode::Neg => Ok(x.neg()),
        OpCode::Abs => Ok(x.abs()),
        OpCode::Sqrt => ie(x.sqrt()),
        OpCode::Sin => ie(x.sin()),
        OpCode::Cos => ie(x.cos()),
        OpCode::Tan => ie(x.tan()),
        OpCode::Atan => ie(x.atan()),
        OpCode::Exp => ie(x.exp()),
        OpCode::Ln => ie(x.ln()),
        _ => Err("bad unop".to_owned()),
    }
}

fn call_code(name: &str, arity: usize) -> Option<OpCode> {
    match (name, arity) {
        ("sqrt", 1) => Some(OpCode::Sqrt),
        ("abs", 1) => Some(OpCode::Abs),
        ("sin", 1) => Some(OpCode::Sin),
        ("cos", 1) => Some(OpCode::Cos),
        ("tan", 1) => Some(OpCode::Tan),
        ("atan", 1) => Some(OpCode::Atan),
        ("exp", 1) => Some(OpCode::Exp),
        ("ln", 1) => Some(OpCode::Ln),
        ("atan2", 2) => Some(OpCode::Atan2),
        ("min", 2) => Some(OpCode::Min),
        ("max", 2) => Some(OpCode::Max),
        ("hypot", 2) => Some(OpCode::Hypot),
        _ => None,
    }
}

fn bin_code(op: Op) -> Option<OpCode> {
    match op {
        Op::Add => Some(OpCode::Add),
        Op::Sub => Some(OpCode::Sub),
        Op::Mul => Some(OpCode::Mul),
        Op::Div => Some(OpCode::Div),
        Op::Power => Some(OpCode::Pow),
        _ => None,
    }
}

pub(crate) fn eval_expr(expr: &Expr, env: &BTreeMap<String, Interval>) -> Result<Interval, String> {
    match &expr.kind {
        ExprKind::Number { value, unit, .. } => num_iv(*value, unit.as_ref().map(|u| u.factor)),
        ExprKind::Path(p) => {
            let k = p.text();
            env.get(&k)
                .copied()
                .ok_or_else(|| format!("unbound variable `{k}`"))
        }
        ExprKind::Negate(x) => Ok(eval_expr(x, env)?.neg()),
        ExprKind::Binary(op, l, r) => {
            let c = bin_code(*op)
                .ok_or_else(|| format!("operator `{}` is not arithmetic", op.text()))?;
            apply_bin(c, eval_expr(l, env)?, eval_expr(r, env)?)
        }
        ExprKind::Call { name, args } => {
            let c = call_code(&name.text, args.len())
                .ok_or_else(|| format!("unsupported function call `{}`", name.text))?;
            match args.as_slice() {
                [x] => apply_un(c, eval_expr(x, env)?),
                [a, b] => apply_bin(c, eval_expr(a, env)?, eval_expr(b, env)?),
                _ => Err(format!("unsupported function call `{}`", name.text)),
            }
        }
        _ => Err("expression is not numeric arithmetic".to_owned()),
    }
}

fn combine_margin(rel: RelKind, l: Interval, r: Interval) -> Result<(Interval, BoundKind), String> {
    match rel {
        RelKind::Ge => Ok((ie(l.sub(r))?, BoundKind::Closed)),
        RelKind::Gt => Ok((ie(l.sub(r))?, BoundKind::Open)),
        RelKind::Le => Ok((ie(r.sub(l))?, BoundKind::Closed)),
        RelKind::Lt => Ok((ie(r.sub(l))?, BoundKind::Open)),
        RelKind::Eq => Ok((ie(l.sub(r))?.abs().neg(), BoundKind::Closed)),
        RelKind::Ne => Ok((ie(l.sub(r))?.abs(), BoundKind::Open)),
    }
}

pub(crate) fn eval_margin(
    rel: RelKind,
    lhs: &Expr,
    rhs: &Expr,
    env: &BTreeMap<String, Interval>,
) -> Result<(Interval, BoundKind), String> {
    combine_margin(rel, eval_expr(lhs, env)?, eval_expr(rhs, env)?)
}

fn compile_expr(
    expr: &Expr,
    idx: &BTreeMap<String, usize>,
    out: &mut Vec<OpCode>,
) -> Result<(), String> {
    match &expr.kind {
        ExprKind::Number { value, unit, .. } => {
            out.push(OpCode::Const(num_iv(
                *value,
                unit.as_ref().map(|u| u.factor),
            )?));
            Ok(())
        }
        ExprKind::Path(p) => {
            let k = p.text();
            let s = idx
                .get(&k)
                .copied()
                .ok_or_else(|| format!("unbound variable `{k}`"))?;
            out.push(OpCode::Var(s));
            Ok(())
        }
        ExprKind::Negate(x) => {
            compile_expr(x, idx, out)?;
            out.push(OpCode::Neg);
            Ok(())
        }
        ExprKind::Binary(op, l, r) => {
            let c = bin_code(*op)
                .ok_or_else(|| format!("operator `{}` is not arithmetic", op.text()))?;
            compile_expr(l, idx, out)?;
            compile_expr(r, idx, out)?;
            out.push(c);
            Ok(())
        }
        ExprKind::Call { name, args } => {
            let c = call_code(&name.text, args.len())
                .ok_or_else(|| format!("unsupported function call `{}`", name.text))?;
            for a in args {
                compile_expr(a, idx, out)?;
            }
            out.push(c);
            Ok(())
        }
        _ => Err("expression is not numeric arithmetic".to_owned()),
    }
}

fn eval_ops(
    ops: &[OpCode],
    vars: &[Interval],
    stk: &mut Vec<Interval>,
) -> Result<Interval, String> {
    stk.clear();
    for &op in ops {
        let v = match op {
            OpCode::Const(c) => c,
            OpCode::Var(s) => vars.get(s).copied().ok_or_else(|| "bad slot".to_owned())?,
            OpCode::Neg
            | OpCode::Abs
            | OpCode::Sqrt
            | OpCode::Sin
            | OpCode::Cos
            | OpCode::Tan
            | OpCode::Atan
            | OpCode::Exp
            | OpCode::Ln => apply_un(op, stk.pop().ok_or_else(|| "underflow".to_owned())?)?,
            _ => {
                let r = stk.pop().ok_or_else(|| "underflow".to_owned())?;
                let l = stk.pop().ok_or_else(|| "underflow".to_owned())?;
                apply_bin(op, l, r)?
            }
        };
        stk.push(v);
    }
    stk.pop().ok_or_else(|| "underflow".to_owned())
}

fn eval_margin_ops(
    rel: RelKind,
    l_ops: &[OpCode],
    r_ops: &[OpCode],
    vars: &[Interval],
    stk: &mut Vec<Interval>,
) -> Result<(Interval, BoundKind), String> {
    let l = eval_ops(l_ops, vars, stk)?;
    let r = eval_ops(r_ops, vars, stk)?;
    combine_margin(rel, l, r)
}

fn margin_holds(val: f64, kind: BoundKind) -> bool {
    if kind.is_strict() {
        val > 0.0
    } else {
        val >= 0.0
    }
}

fn margin_fails(iv: Interval, kind: BoundKind) -> bool {
    if kind.is_strict() {
        iv.hi <= 0.0
    } else {
        iv.hi < 0.0
    }
}

fn fill_points(src: &[Interval], dst: &mut [Interval]) -> bool {
    for (s, d) in src.iter().zip(dst.iter_mut()) {
        let Ok(pt) = Interval::point(s.mid()) else {
            return false;
        };
        *d = pt;
    }
    true
}

fn widest_dim(ivs: &[Interval]) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, iv) in ivs.iter().enumerate() {
        let m = iv.mid();
        if m <= iv.lo || m >= iv.hi {
            continue;
        }
        let w = iv.width();
        if best.is_none_or(|(_, bw)| w > bw) {
            best = Some((i, w));
        }
    }
    best.map(|(i, _)| i)
}

struct BoxSlab {
    data: Vec<Interval>,
    free: Vec<u32>,
    stride: usize,
}

impl BoxSlab {
    fn with_capacity(stride: usize, cap: usize) -> Self {
        Self {
            data: Vec::with_capacity(stride.saturating_mul(cap)),
            free: Vec::with_capacity(cap / 2),
            stride,
        }
    }
    fn range(&self, slot: u32) -> Option<std::ops::Range<usize>> {
        let s = usize::try_from(slot).ok()?.checked_mul(self.stride)?;
        Some(s..s.checked_add(self.stride)?)
    }
    fn alloc_copy(&mut self, src: &[Interval]) -> Option<u32> {
        if self.stride == 0 {
            return Some(0);
        }
        if let Some(slot) = self.free.pop() {
            let r = self.range(slot)?;
            self.data.get_mut(r)?.copy_from_slice(src);
            return Some(slot);
        }
        let slot = u32::try_from(self.data.len() / self.stride).ok()?;
        self.data.extend_from_slice(src);
        Some(slot)
    }
    fn load_into(&self, slot: u32, dst: &mut [Interval]) -> bool {
        if self.stride == 0 {
            return true;
        }
        let Some(src) = self.range(slot).and_then(|r| self.data.get(r)) else {
            return false;
        };
        dst.copy_from_slice(src);
        true
    }
    fn set_dim(&mut self, slot: u32, dim: usize, val: Interval) -> bool {
        let Some(cell) = self
            .range(slot)
            .and_then(|r| r.start.checked_add(dim))
            .and_then(|p| self.data.get_mut(p))
        else {
            return false;
        };
        *cell = val;
        true
    }
    fn release(&mut self, slot: u32) {
        if self.stride > 0 {
            self.free.push(slot);
        }
    }
}

#[derive(Clone, Copy)]
struct QueueItem {
    id: u32,
    slot: u32,
    priority: f64,
}

impl PartialEq for QueueItem {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl Eq for QueueItem {}
impl PartialOrd for QueueItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for QueueItem {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .priority
            .total_cmp(&self.priority)
            .then_with(|| other.id.cmp(&self.id))
    }
}

#[must_use]
pub fn prove_expr_with_config(
    expr: &Expr,
    bounds: &[(String, Interval)],
    config: ProveConfig,
) -> ProofVerdict {
    prove_expr(expr, bounds, config.max_boxes)
}

pub fn prove_expr(expr: &Expr, bounds: &[(String, Interval)], max_boxes: usize) -> ProofVerdict {
    if let ExprKind::Binary(Op::And, left, right) = &expr.kind {
        return match (
            prove_expr(left, bounds, max_boxes),
            prove_expr(right, bounds, max_boxes),
        ) {
            (
                ProofVerdict::Proved {
                    boxes_checked: lb,
                    min_margin: lm,
                },
                ProofVerdict::Proved {
                    boxes_checked: rb,
                    min_margin: rm,
                },
            ) => ProofVerdict::Proved {
                boxes_checked: lb.saturating_add(rb),
                min_margin: lm.min(rm),
            },
            (c @ ProofVerdict::Counterexample { .. }, _)
            | (_, c @ ProofVerdict::Counterexample { .. }) => c,
            (u @ ProofVerdict::Unsupported { .. }, _)
            | (_, u @ ProofVerdict::Unsupported { .. }) => u,
            (d @ ProofVerdict::Undecided { .. }, _) | (_, d @ ProofVerdict::Undecided { .. }) => d,
        };
    }
    let ExprKind::Binary(op, lhs, rhs) = &expr.kind else {
        return ProofVerdict::Unsupported {
            reason: "check is not a comparison".to_owned(),
        };
    };
    let Some(rel) = rel_of(*op) else {
        return ProofVerdict::Unsupported {
            reason: format!("operator `{}` is not a comparison", op.text()),
        };
    };
    prove_relation(rel, lhs, rhs, bounds, max_boxes)
}

fn split_and_push(
    slab: &mut BoxSlab,
    heap: &mut BinaryHeap<QueueItem>,
    cur: &[Interval],
    slot: u32,
    priority: f64,
    next_id: &mut u32,
) -> bool {
    let Some(dim) = widest_dim(cur) else {
        return false;
    };
    let Some(target) = cur.get(dim).copied() else {
        return false;
    };
    let (lo_half, hi_half) = target.split();
    let Some(left_slot) = slab.alloc_copy(cur) else {
        return false;
    };
    if !slab.set_dim(left_slot, dim, lo_half) || !slab.set_dim(slot, dim, hi_half) {
        return false;
    }
    for s in [left_slot, slot] {
        heap.push(QueueItem {
            id: *next_id,
            slot: s,
            priority,
        });
        *next_id = next_id.wrapping_add(1);
    }
    true
}

fn counterexample(
    names: &[String],
    l_ops: &[OpCode],
    r_ops: &[OpCode],
    cur: &[Interval],
    mid_buf: &mut [Interval],
    stk: &mut Vec<Interval>,
    fallback: f64,
) -> ProofVerdict {
    let witness = names
        .iter()
        .zip(cur.iter())
        .map(|(n, iv)| (n.clone(), iv.mid()))
        .collect();
    let (observed, bound) = if fill_points(cur, mid_buf)
        && let Ok(l) = eval_ops(l_ops, mid_buf, stk)
        && let Ok(r) = eval_ops(r_ops, mid_buf, stk)
    {
        (l.mid(), r.mid())
    } else {
        (fallback, 0.0)
    };
    ProofVerdict::Counterexample {
        witness,
        observed,
        bound,
    }
}

fn undecided(heap: &BinaryHeap<QueueItem>, worst: f64) -> ProofVerdict {
    ProofVerdict::Undecided {
        remaining_boxes: heap.len().saturating_add(1),
        worst_bound: if worst.is_finite() {
            worst
        } else {
            f64::NEG_INFINITY
        },
    }
}

fn prove_relation(
    rel: RelKind,
    lhs: &Expr,
    rhs: &Expr,
    bounds: &[(String, Interval)],
    max_boxes: usize,
) -> ProofVerdict {
    let n_vars = bounds.len();
    let mut names = Vec::with_capacity(n_vars);
    let mut initial = Vec::with_capacity(n_vars);
    let mut idx = BTreeMap::new();
    for (i, (k, v)) in bounds.iter().enumerate() {
        idx.insert(k.clone(), i);
        names.push(k.clone());
        initial.push(*v);
    }
    let (mut l_ops, mut r_ops) = (Vec::new(), Vec::new());
    if let Err(reason) =
        compile_expr(lhs, &idx, &mut l_ops).and_then(|()| compile_expr(rhs, &idx, &mut r_ops))
    {
        return ProofVerdict::Unsupported { reason };
    }
    let budget = max_boxes.max(1);
    let cap = budget.min(4096);
    let mut slab = BoxSlab::with_capacity(n_vars, cap);
    let Some(root) = slab.alloc_copy(&initial) else {
        return ProofVerdict::Undecided {
            remaining_boxes: 1,
            worst_bound: f64::NEG_INFINITY,
        };
    };
    let mut heap = BinaryHeap::with_capacity(cap);
    let mut next_id = 1_u32;
    heap.push(QueueItem {
        id: 0,
        slot: root,
        priority: f64::NEG_INFINITY,
    });
    let mut cur_in = [ZERO_IV; INLINE_VARS];
    let mut mid_in = [ZERO_IV; INLINE_VARS];
    let mut cur_hp = if n_vars > INLINE_VARS {
        vec![ZERO_IV; n_vars]
    } else {
        Vec::new()
    };
    let mut mid_hp = if n_vars > INLINE_VARS {
        vec![ZERO_IV; n_vars]
    } else {
        Vec::new()
    };
    let mut stk = Vec::with_capacity(l_ops.len().max(r_ops.len()).max(8));
    let (mut checked, mut min_margin, mut worst) = (0_usize, f64::INFINITY, f64::INFINITY);

    while let Some(item) = heap.pop() {
        if checked >= budget {
            return undecided(&heap, worst);
        }
        checked += 1;
        let cur = if n_vars <= INLINE_VARS {
            cur_in.get_mut(..n_vars).unwrap_or(&mut [])
        } else {
            &mut cur_hp
        };
        let mid_b = if n_vars <= INLINE_VARS {
            mid_in.get_mut(..n_vars).unwrap_or(&mut [])
        } else {
            &mut mid_hp
        };
        if !slab.load_into(item.slot, cur) {
            return undecided(&heap, f64::NEG_INFINITY);
        }
        let (margin, strict) = match eval_margin_ops(rel, &l_ops, &r_ops, cur, &mut stk) {
            Ok(pair) => pair,
            Err(reason) => {
                if checked < budget
                    && split_and_push(
                        &mut slab,
                        &mut heap,
                        cur,
                        item.slot,
                        f64::NEG_INFINITY,
                        &mut next_id,
                    )
                {
                    continue;
                }
                if reason.contains("division by interval containing zero")
                    || reason.contains("domain error")
                {
                    return undecided(&heap, f64::NEG_INFINITY);
                }
                return ProofVerdict::Unsupported { reason };
            }
        };
        if margin_holds(margin.lo, strict) {
            min_margin = min_margin.min(margin.lo);
            slab.release(item.slot);
            continue;
        }
        worst = worst.min(margin.lo);
        if margin_fails(margin, strict) {
            return counterexample(&names, &l_ops, &r_ops, cur, mid_b, &mut stk, margin.mid());
        }
        if fill_points(cur, mid_b)
            && let Ok((mm, ms)) = eval_margin_ops(rel, &l_ops, &r_ops, mid_b, &mut stk)
            && margin_fails(mm, ms)
        {
            return counterexample(&names, &l_ops, &r_ops, cur, mid_b, &mut stk, mm.mid());
        }
        if !split_and_push(
            &mut slab,
            &mut heap,
            cur,
            item.slot,
            margin.lo,
            &mut next_id,
        ) {
            return undecided(&heap, worst);
        }
    }
    ProofVerdict::Proved {
        boxes_checked: checked,
        min_margin: if min_margin.is_finite() {
            min_margin
        } else {
            0.0
        },
    }
}
