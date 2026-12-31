use std::collections::{BTreeMap, VecDeque};
use std::f64::consts::PI;
use std::fmt::Write as _;

use arc_compiler::eval::{EvaluatedPart, Value as Ev};
use arc_compiler::syntax::JoinKind;

pub const POWERGRAPH_SCHEMA: &str = "arc.powergraph.0.1.0";
pub const KINEMATIC_SCHEMA: &str = "arc.kinematic.0.1.0";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DomainKind { Rotational, Axial, Fluid, Electrical, Thermal }
impl DomainKind {
    const ALL: [Self; 5] = [Self::Rotational, Self::Axial, Self::Fluid, Self::Electrical, Self::Thermal];
    const fn meta(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Rotational => ("rotational", "omega", "torque"),
            Self::Axial => ("axial", "velocity", "force"),
            Self::Fluid => ("fluid", "pressure", "mass_flow"),
            Self::Electrical => ("electrical", "voltage", "current"),
            Self::Thermal => ("thermal", "temp", "heat_rate"),
        }
    }
    #[must_use] pub const fn as_str(self) -> &'static str { self.meta().0 }
    #[must_use] pub const fn conjugate(self) -> (&'static str, &'static str) { (self.meta().1, self.meta().2) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BondKind { Junction1, Transformer, Gyrator }
impl BondKind {
    #[must_use] pub const fn as_str(self) -> &'static str {
        match self { Self::Junction1 => "1", Self::Transformer => "TF", Self::Gyrator => "GY" }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelixHand { Straight, Left, Right }
impl HelixHand {
    #[must_use] pub const fn as_str(self) -> &'static str {
        match self { Self::Straight => "straight", Self::Left => "left", Self::Right => "right" }
    }
    #[must_use] pub fn from_rad(r: f64) -> Self {
        if r > 1e-6 { Self::Right } else if r < -1e-6 { Self::Left } else { Self::Straight }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PowerNode {
    pub id: String, pub kind: BondKind, pub domains: Vec<DomainKind>, pub role: String,
    pub p_w: Option<f64>, pub w: Option<f64>, pub t_nm: Option<f64>,
}
impl PowerNode {
    #[must_use] pub fn new(id: &str, kind: BondKind, d: DomainKind) -> Self {
        Self { id: id.into(), kind, domains: vec![d], role: String::new(), p_w: None, w: None, t_nm: None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PowerBond {
    pub id: String, pub from: String, pub to: String, pub domain: DomainKind, pub ratio: f64,
    pub eta: f64, pub hf: HelixHand, pub ht: HelixHand, pub hdeg: Option<(f64, f64)>, pub mesh: bool, pub share: f64,
}
impl PowerBond {
    #[must_use] pub fn mesh(id: &str, from: &str, to: &str, ratio: f64, eta: f64, a: f64, b: f64) -> Self {
        Self { id: id.into(), from: from.into(), to: to.into(), domain: DomainKind::Rotational, ratio, eta, hf: HelixHand::from_rad(a * PI / 180.0), ht: HelixHand::from_rad(b * PI / 180.0), hdeg: Some((a, b)), mesh: true, share: 1.0 }
    }
    #[must_use] pub fn link(id: &str, from: &str, to: &str, d: DomainKind) -> Self {
        Self { id: id.into(), from: from.into(), to: to.into(), domain: d, ratio: 1.0, eta: 1.0, hf: HelixHand::Straight, ht: HelixHand::Straight, hdeg: None, mesh: false, share: 1.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphFault { pub code: &'static str, pub node: String, pub message: String, pub hint: String }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PowerSummary {
    pub nodes: usize, pub bonds: usize, pub meshes: usize, pub ratio_total: Option<f64>,
    pub eta_total: Option<f64>, pub loops_checked: usize, pub split_loops: usize, pub eq_err: f64, pub faults: Vec<GraphFault>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PowerGraph { pub nodes: Vec<PowerNode>, pub bonds: Vec<PowerBond>, pub summary: PowerSummary }

impl PowerGraph {
    #[must_use] pub fn from_parts(nodes: Vec<PowerNode>, bonds: Vec<PowerBond>) -> Self {
        let mut g = Self { nodes, bonds, summary: PowerSummary::default() };
        g.analyze();
        g
    }
    #[must_use] pub fn from_evaluated(root: &EvaluatedPart) -> Self {
        let (mut ns, mut bs, mut seen) = (Vec::new(), Vec::new(), BTreeMap::new());
        collect(root, &mut ns, &mut bs, &mut seen);
        let mut g = Self::from_parts(ns, bs);
        if g.bonds.is_empty() { extract_spec(root, &mut g); g.analyze(); }
        g
    }
    #[must_use] pub fn is_empty(&self) -> bool { self.nodes.is_empty() && self.bonds.is_empty() }
    pub fn analyze(&mut self) {
        let mut f = Vec::new();
        check_helix(&self.bonds, &mut f);
        for b in self.bonds.iter().filter(|b| !b.eta.is_finite() || b.eta <= 0.0 || b.eta > 1.0) {
            err(&mut f, "PG-ETA", &b.id, format!("{}->{} eta {:.4}", b.from, b.to, b.eta), if b.eta <= 0.0 { "self-locking or invalid eta" } else { "eta > 1.0" });
        }
        let (ratio_total, loops_checked, split_loops) = check_loops(&self.nodes, &self.bonds, &mut f);
        let eq_err = check_equil(&self.nodes, &self.bonds, &mut f);
        let ms = self.bonds.iter().filter(|b| b.mesh).count();
        self.summary = PowerSummary { nodes: self.nodes.len(), bonds: self.bonds.len(), meshes: ms, ratio_total, eta_total: total_eta(&self.bonds), loops_checked, split_loops, eq_err, faults: f };
    }
    #[must_use] pub fn summary_json(&self) -> String {
        let s = &self.summary;
        let fj = s.faults.iter().map(|f| format!("{{\"code\":{},\"node\":{},\"message\":{},\"hint\":{}}}", jq(f.code), jq(&f.node), jq(&f.message), jq(&f.hint))).collect::<Vec<_>>().join(",");
        format!("{{\"schema\":{},\"nodes\":{},\"bonds\":{},\"meshes\":{},\"ratio_total\":{},\"eta_total\":{},\"loops_checked\":{},\"split_loops\":{},\"equilibrium_error\":{:.6},\"faults\":[{fj}]}}",
            jq(POWERGRAPH_SCHEMA), s.nodes, s.bonds, s.meshes, on(s.ratio_total), on(s.eta_total), s.loops_checked, s.split_loops, s.eq_err)
    }
    #[must_use] pub fn to_json(&self) -> String {
        let dm = DomainKind::ALL.iter().map(|d| { let (n, e, c) = d.meta(); format!("{}:{{\"equalized\":{},\"conserved\":{}}}", jq(n), jq(e), jq(c)) }).collect::<Vec<_>>().join(",");
        let ns = self.nodes.iter().map(|n| format!("{{\"id\":{},\"bg_kind\":{},\"role\":{}}}", jq(&n.id), jq(n.kind.as_str()), jq(&n.role))).collect::<Vec<_>>().join(",");
        let bs = self.bonds.iter().map(|b| format!("{{\"id\":{},\"from\":{},\"to\":{},\"ratio\":{:.6},\"eta\":{:.6},\"helix_from\":{},\"helix_to\":{},\"mesh\":{}}}",
            jq(&b.id), jq(&b.from), jq(&b.to), b.ratio, b.eta, jq(b.hf.as_str()), jq(b.ht.as_str()), b.mesh)).collect::<Vec<_>>().join(",");
        format!("{{\"schema\":{},\"extends\":{},\"domains\":{{{dm}}},\"nodes\":[{ns}],\"bonds\":[{bs}],\"summary\":{}}}", jq(POWERGRAPH_SCHEMA), jq(KINEMATIC_SCHEMA), self.summary_json())
    }
}

fn err(out: &mut Vec<GraphFault>, code: &'static str, node: &str, message: String, hint: &str) {
    out.push(GraphFault { code, node: node.into(), message, hint: hint.into() });
}
fn check_helix(bonds: &[PowerBond], out: &mut Vec<GraphFault>) {
    let mut sp: BTreeMap<(&str, &str), Vec<&PowerBond>> = BTreeMap::new();
    for b in bonds.iter().filter(|b| b.mesh && (b.hf != HelixHand::Straight || b.ht != HelixHand::Straight)) {
        sp.entry((&b.from, &b.to)).or_default().push(b);
        let opp = matches!((b.hf, b.ht), (HelixHand::Left, HelixHand::Right) | (HelixHand::Right, HelixHand::Left));
        if !opp { err(out, "PG-HELIX", &b.id, format!("{}->{} same hand ({}/{})", b.from, b.to, b.hf.as_str(), b.ht.as_str()), "negate one helix angle"); }
        else if let Some((a, c)) = b.hdeg && (a + c).abs() > 0.25 { err(out, "PG-HELIX", &b.id, format!("{}->{} angle mismatch ({a:.2}/{c:.2})", b.from, b.to), "match helix magnitudes"); }
    }
    for ((f, t), g) in sp {
        let h0 = g.first().map(|b| b.hf);
        if g.len() >= 2 && g.iter().all(|b| Some(b.hf) == h0) {
            err(out, "PG-HELIX", g.first().map_or("", |b| &b.id), format!("split {f}->{t} shares {} hand", h0.unwrap_or(HelixHand::Straight).as_str()), "use opposite hands across split branches");
        }
    }
}
fn check_loops(nodes: &[PowerNode], bonds: &[PowerBond], out: &mut Vec<GraphFault>) -> (Option<f64>, usize, usize) {
    let idx: BTreeMap<&str, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let (mut adj, mut pairs) = (vec![Vec::new(); nodes.len()], BTreeMap::new());
    for b in bonds {
        if !b.ratio.is_finite() || b.ratio.abs() <= 1e-12 { err(out, "PG-RATIO", &b.id, format!("{}->{} zero ratio", b.from, b.to), "use non-zero ratio"); continue; }
        let (Some(&a), Some(&c)) = (idx.get(b.from.as_str()), idx.get(b.to.as_str())) else { continue };
        if a == c { err(out, "PG-LOCK", &b.id, format!("self-loop {}", b.from), "use distinct shafts"); continue; }
        if let Some(s) = adj.get_mut(a) { s.push((c, 1.0 / b.ratio)); }
        if let Some(s) = adj.get_mut(c) { s.push((a, b.ratio)); }
        *pairs.entry((a.min(c), a.max(c))).or_insert(0_usize) += 1;
    }
    let split = pairs.values().filter(|&&c| c > 1).count();
    let start = nodes.iter().position(|n| n.role == "input").unwrap_or(0);
    let mut spd = vec![None; nodes.len()];
    if let Some(s) = spd.get_mut(start) { *s = Some(1.0); }
    let mut q = VecDeque::from([start]);
    while let Some(u) = q.pop_front() {
        let Some(wu) = spd.get(u).copied().flatten() else { continue };
        for &(v, k) in adj.get(u).into_iter().flatten() { if let Some(s) = spd.get_mut(v) && s.is_none() { *s = Some(wu * k); q.push_back(v); } }
    }
    let (mut chk, mut seen) = (0_usize, BTreeMap::new());
    for b in bonds {
        let (Some(&a), Some(&c)) = (idx.get(b.from.as_str()), idx.get(b.to.as_str())) else { continue };
        let (Some(wa), Some(wc)) = (spd.get(a).copied().flatten(), spd.get(c).copied().flatten()) else { continue };
        if a == c || wc.abs() <= 1e-12 { continue; }
        if seen.insert((a.min(c), a.max(c)), ()).is_some() { chk = chk.saturating_add(1); }
        let act = wa / wc;
        if (act - b.ratio).abs() / b.ratio.abs().max(act.abs()).max(1e-12) > 1e-4 {
            err(out, "PG-LOOP", &b.id, format!("loop ratio {}->{}: {:.4} vs {:.4}", b.from, b.to, b.ratio, act), "parallel branches must share one ratio");
        }
    }
    let end = nodes.iter().rposition(|n| n.role == "output").or_else(|| spd.iter().rposition(Option::is_some));
    let ratio = match (spd.get(start).copied().flatten(), end.and_then(|e| spd.get(e).copied().flatten())) { (Some(wi), Some(wo)) if wo.abs() > 1e-12 && end != Some(start) => Some((wi / wo).abs()), _ => None };
    (ratio, chk, split)
}
fn total_eta(bonds: &[PowerBond]) -> Option<f64> {
    let mut g: BTreeMap<(&str, &str), Vec<&PowerBond>> = BTreeMap::new();
    for b in bonds { g.entry((&b.from, &b.to)).or_default().push(b); }
    if g.is_empty() { return None; }
    let e = g.values().fold(1.0_f64, |acc, v| {
        let sw: f64 = v.iter().map(|b| b.share.max(0.0)).sum();
        acc * if sw > 1e-12 { v.iter().map(|b| b.eta * b.share.max(0.0)).sum::<f64>() / sw } else { v.iter().map(|b| b.eta).sum::<f64>() / f64::from(u32::try_from(v.len()).unwrap_or(1)) }
    });
    e.is_finite().then_some(e)
}
fn check_equil(nodes: &[PowerNode], bonds: &[PowerBond], out: &mut Vec<GraphFault>) -> f64 {
    let (mut mx, map): (f64, BTreeMap<&str, &PowerNode>) = (0.0, nodes.iter().map(|n| (n.id.as_str(), n)).collect());
    for n in nodes.iter().filter(|n| n.kind == BondKind::Junction1) {
        if let (Some(p), Some(w)) = (n.p_w, n.w) && w.abs() > 1e-9 && p.abs() > 1e-9 {
            let (exp, act) = (p / w, n.t_nm.unwrap_or(p / w));
            let rel = (act - exp).abs() / exp.abs().max(1e-9);
            mx = mx.max(rel);
            if rel > 1e-2 { err(out, "PG-EQUIL", &n.id, format!("{} T={act:.2} vs P/w={exp:.2}", n.id), "verify P = T * omega"); }
        }
    }
    for b in bonds {
        if let (Some(a), Some(c)) = (map.get(b.from.as_str()), map.get(b.to.as_str())) && let (Some(pa), Some(pc)) = (a.p_w, c.p_w) && pa > 1e-6 && pc > pa * 1.01 && b.eta <= 1.0 {
            mx = mx.max((pc - pa) / pa);
            err(out, "PG-EQUIL", &b.id, format!("power rises {}->{}", b.from, b.to), "passive stage cannot gain power");
        }
    }
    mx
}
fn vnum(v: &Ev) -> Option<f64> {
    match v { Ev::Qty(q) | Ev::Fitted { size: q, .. } => Some(q.base), Ev::Int(i) => i32::try_from(*i).ok().map(f64::from), Ev::Rational { num, den } if *den > 0 => Some(f64::from(i32::try_from(*num).ok()?) / f64::from(u32::try_from(*den).ok()?)), _ => None }
}
fn qb(p: &EvaluatedPart, ks: &[&str]) -> Option<f64> { ks.iter().find_map(|k| p.fields.get(*k).and_then(vnum)) }
fn child<'a>(r: &'a EvaluatedPart, n: &str) -> Option<&'a EvaluatedPart> { r.children.get(n.split('.').next().unwrap_or(n)) }
fn put(ns: &mut Vec<PowerNode>, seen: &mut BTreeMap<String, ()>, id: &str, k: BondKind, d: DomainKind) { if seen.insert(id.into(), ()).is_none() { ns.push(PowerNode::new(id, k, d)); } }
fn dom_of(p: &EvaluatedPart) -> Option<DomainKind> {
    [("torque", DomainKind::Rotational), ("omega", DomainKind::Rotational), ("pressure", DomainKind::Fluid), ("voltage", DomainKind::Electrical), ("heat_rate", DomainKind::Thermal), ("force", DomainKind::Axial)]
        .into_iter().find_map(|(k, d)| p.fields.contains_key(k).then_some(d))
}
fn collect(p: &EvaluatedPart, ns: &mut Vec<PowerNode>, bs: &mut Vec<PowerBond>, seen: &mut BTreeMap<String, ()>) {
    let mut ds = Vec::new();
    for ch in p.children.values() { if let Some(d) = dom_of(ch) && !ds.contains(&d) { ds.push(d); } }
    if (qb(p, &["teeth", "z"]).is_some() && qb(p, &["module", "m", "m_n"]).is_some()) || ds.len() >= 2 {
        let mut n = PowerNode::new(&p.path, if ds.len() >= 2 { BondKind::Gyrator } else { BondKind::Transformer }, ds.first().copied().unwrap_or(DomainKind::Rotational));
        if ds.len() >= 2 { n.domains = ds; }
        if seen.insert(n.id.clone(), ()).is_none() { ns.push(n); }
    }
    for (i, j) in p.joins.iter().enumerate() {
        if matches!(j.options.get("mesh"), Some(Ev::Bool(true))) && let (Some(t), Some(hp)) = (j.targets.first().and_then(|s| child(p, s)), j.hosts.first().and_then(|s| child(p, s))) {
            let ext = !matches!(j.options.get("internal"), Some(Ev::Bool(true)));
            let r = if ext { -1.0 } else { 1.0 } * qb(t, &["teeth", "z"]).unwrap_or(1.0) / qb(hp, &["teeth", "z"]).unwrap_or(1.0).max(1e-12);
            let eta = j.options.get("eta").or_else(|| j.options.get("efficiency")).and_then(vnum).unwrap_or(0.98);
            put(ns, seen, &hp.path, BondKind::Transformer, DomainKind::Rotational); put(ns, seen, &t.path, BondKind::Transformer, DomainKind::Rotational);
            bs.push(PowerBond::mesh(&format!("{}.mesh_{i}", p.path), &hp.path, &t.path, r, eta, qb(hp, &["helix", "beta", "slant"]).unwrap_or(0.0) * 180.0 / PI, qb(t, &["helix", "beta", "slant"]).unwrap_or(0.0) * 180.0 / PI));
        } else if j.kind == JoinKind::Chain && let (Some(a), Some(c)) = (j.targets.first().and_then(|s| child(p, s)), j.targets.get(1).and_then(|s| child(p, s))) && let (Some(da), Some(dc)) = (dom_of(a), dom_of(c)) && da == dc {
            put(ns, seen, &a.path, BondKind::Junction1, da); put(ns, seen, &c.path, BondKind::Junction1, dc);
            bs.push(PowerBond::link(&format!("{}.port_{i}", p.path), &a.path, &c.path, da));
        }
    }
    for ch in p.children.values() { collect(ch, ns, bs, seen); }
}
fn find_spec(r: &EvaluatedPart) -> Option<&EvaluatedPart> {
    if r.fields.contains_key("ratio_1") || r.fields.contains_key("beta_left") { Some(r) } else { r.children.values().find_map(find_spec) }
}
fn extract_spec(root: &EvaluatedPart, g: &mut PowerGraph) {
    let Some(sp) = find_spec(root) else { return };
    for (id, role, pk, sk, tk) in [("shaft_i", "input", "power_i", "speed_i", "torque_i"), ("shaft_ii", "mid", "power_ii", "speed_ii", "torque_ii"), ("shaft_iii", "output", "power_iii", "speed_iii", "torque_iii")] {
        let mut s = PowerNode::new(id, BondKind::Junction1, DomainKind::Rotational);
        s.role = role.into(); s.p_w = qb(sp, &[pk]); s.w = qb(sp, &[sk]); s.t_nm = qb(sp, &[tk]);
        g.nodes.push(s);
    }
    let r1 = qb(sp, &["ratio_1"]).unwrap_or_else(|| qb(sp, &["z2"]).unwrap_or(1.0) / qb(sp, &["z1"]).unwrap_or(1.0).max(1e-12));
    if let (Some(bl), Some(br)) = (qb(sp, &["beta_left"]), qb(sp, &["beta_right"])) {
        let (dl, dr) = (bl * 180.0 / PI, br * 180.0 / PI);
        let (mut l, mut r) = (PowerBond::mesh("s1_l", "shaft_i", "shaft_ii", -r1, 0.98, dl, -dl), PowerBond::mesh("s1_r", "shaft_i", "shaft_ii", -r1, 0.98, dr, -dr));
        l.share = 0.5; r.share = 0.5; g.bonds.extend([l, r]);
    } else { g.bonds.push(PowerBond::mesh("s1", "shaft_i", "shaft_ii", -r1, 0.98, 0.0, 0.0)); }
    if let Some(r2) = qb(sp, &["ratio_2"]) { g.bonds.push(PowerBond::mesh("s2", "shaft_ii", "shaft_iii", -r2, 0.98, 0.0, 0.0)); }
}
fn on(v: Option<f64>) -> String { match v { Some(x) if x.is_finite() => format!("{x:.6}"), _ => "null".into() } }
fn jq(s: &str) -> String {
    let mut o = String::with_capacity(s.len().saturating_add(2)); o.push('"');
    for c in s.chars() { match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), '\n' => o.push_str("\\n"), '\r' => o.push_str("\\r"), '\t' => o.push_str("\\t"), c if c.is_control() => { let _w = write!(&mut o, "\\u{:04x}", u32::from(c)); } c => o.push(c) } }
    o.push('"'); o
}

#[cfg(test)]
mod tests {
    use super::{BondKind, DomainKind, PowerBond, PowerGraph, PowerNode};
    fn sh(id: &str, r: &str) -> PowerNode { let mut n = PowerNode::new(id, BondKind::Junction1, DomainKind::Rotational); n.role = r.into(); n }
    fn sp(id: &str, r: f64, a: f64, b: f64) -> PowerBond { let mut x = PowerBond::mesh(id, "s1", "s2", r, 0.98, a, b); x.share = 0.5; x }
    #[test]
    fn split_coaxial_bevel_worm_and_faults() {
        let g = PowerGraph::from_parts(vec![sh("s1", "input"), sh("s2", "mid"), sh("s3", "output")], vec![sp("l", -4.5, -37.6, 37.6), sp("r", -4.5, 37.6, -37.6), PowerBond::mesh("ls", "s2", "s3", -2.24, 0.98, 0.0, 0.0)]);
        assert!(g.summary.faults.is_empty() && g.summary.split_loops == 1 && (g.summary.ratio_total.unwrap_or(0.0) - 10.08).abs() < 1e-3 && (g.summary.eta_total.unwrap_or(0.0) - 0.9604).abs() < 1e-4);
        assert!(PowerGraph::from_parts(vec![sh("s1", "input"), sh("s2", "output")], vec![sp("l", -4.5, -15.0, 15.0), sp("r", -4.2, 15.0, -15.0)]).summary.faults.iter().any(|f| f.code == "PG-LOOP"));
        assert!(PowerGraph::from_parts(vec![sh("s1", "input"), sh("s2", "output")], vec![PowerBond::mesh("h", "s1", "s2", -3.0, 0.98, 15.0, 15.0)]).summary.faults.iter().any(|f| f.code == "PG-HELIX"));
        assert!(PowerGraph::from_parts(vec![sh("s1", "input"), sh("s2", "output")], vec![sp("l", -4.5, 25.0, -25.0), sp("r", -4.5, 25.0, -25.0)]).summary.faults.iter().any(|f| f.code == "PG-HELIX"));
        assert!(PowerGraph::from_parts(vec![sh("i", "input"), sh("m", "mid"), sh("o", "output")], vec![PowerBond::mesh("1", "i", "m", -3.0, 0.97, 0.0, 0.0), PowerBond::mesh("2", "m", "o", -4.0, 0.97, 0.0, 0.0)]).summary.faults.is_empty());
        assert!(PowerGraph::from_parts(vec![sh("p", "input"), sh("g", "output")], vec![PowerBond::mesh("b", "p", "g", -2.5, 0.96, 0.0, 0.0)]).summary.faults.is_empty());
        assert!(PowerGraph::from_parts(vec![sh("w", "input"), sh("h", "output")], vec![PowerBond::mesh("w", "w", "h", -20.0, 0.8, 0.0, 0.0)]).summary.faults.is_empty());
        assert!(PowerGraph::from_parts(vec![sh("w", "input"), sh("h", "output")], vec![PowerBond::mesh("w", "w", "h", -40.0, 0.0, 0.0, 0.0)]).summary.faults.iter().any(|f| f.code == "PG-ETA"));
        let j = g.to_json();
        assert_eq!(j, g.to_json());
        for s in ["\"schema\":\"arc.powergraph.0.1.0\"", "\"extends\":\"arc.kinematic.0.1.0\"", "\"equalized\":\"omega\"", "\"conserved\":\"torque\""] { assert!(j.contains(s), "{s}"); }
    }
}
