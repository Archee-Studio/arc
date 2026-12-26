#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use super::cert::{
    ClashEntry, MarginEntry, ProofSummary, SCHEMA_VERSION, VerificationCertificate, sha256_hex,
};

pub const LEAN4_NAMESPACE: &str = "ArcheeProof";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExactRat {
    pub numer: i128,
    pub denom: u128,
}

fn mul_u128_wide(a: u128, b: u128) -> (u128, u128) {
    const M: u128 = 0xffff_ffff_ffff_ffff;
    let (a0, a1, b0, b1) = (a & M, a >> 64, b & M, b >> 64);
    let (p0, p1, p2, p3) = (a0 * b0, a0 * b1, a1 * b0, a1 * b1);
    let mid = (p0 >> 64) + (p1 & M) + (p2 & M);
    (
        p3 + (p1 >> 64) + (p2 >> 64) + (mid >> 64),
        (p0 & M) | ((mid & M) << 64),
    )
}

impl ExactRat {
    #[must_use]
    pub fn zero() -> Self {
        Self { numer: 0, denom: 1 }
    }

    #[must_use]
    pub fn try_from_f64(value: f64) -> Option<Self> {
        if !value.is_finite() {
            return None;
        }
        if value.abs() <= 0.0 {
            return Some(Self::zero());
        }
        let raw = format!("{value}");
        let (neg, body) = raw
            .strip_prefix('-')
            .map_or((false, raw.as_str()), |r| (true, r));
        let (mant, exp): (&str, i32) = body.find(['e', 'E']).map_or(Some((body, 0_i32)), |i| {
            Some((body.get(..i)?, body.get(i + 1..)?.parse::<i32>().ok()?))
        })?;
        let (ip, fp) = mant.find('.').map_or(Some((mant, "")), |i| {
            Some((mant.get(..i)?, mant.get(i + 1..)?))
        })?;
        let s: String = ip.chars().chain(fp.chars()).collect();
        if !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mut digits = s.trim_start_matches('0').to_owned();
        let mut sc = exp.checked_sub(i32::try_from(fp.len()).ok()?)?;
        while digits.ends_with('0') && sc < 0 {
            digits.pop();
            sc += 1;
        }
        if digits.is_empty() {
            return Some(Self::zero());
        }
        let mag = digits.parse::<u128>().ok()?;
        let (abs_n, denom) = if sc >= 0 {
            (
                mag.checked_mul(10_u128.checked_pow(u32::try_from(sc).ok()?)?)?,
                1,
            )
        } else {
            (mag, 10_u128.checked_pow(sc.unsigned_abs())?)
        };
        let pos = i128::try_from(abs_n).ok()?;
        Some(Self {
            numer: if neg { pos.checked_neg()? } else { pos },
            denom,
        })
    }

    #[must_use]
    pub fn is_negative(&self) -> bool {
        self.numer < 0
    }

    #[must_use]
    pub fn cmp_exact(&self, other: &Self) -> Ordering {
        if self.denom == other.denom {
            return self.numer.cmp(&other.numer);
        }
        let (sa, sb) = (self.numer.cmp(&0), other.numer.cmp(&0));
        if sa != sb {
            return sa.cmp(&sb);
        }
        let l = mul_u128_wide(self.numer.unsigned_abs(), other.denom);
        let r = mul_u128_wide(other.numer.unsigned_abs(), self.denom);
        if sa.is_lt() { r.cmp(&l) } else { l.cmp(&r) }
    }

    #[must_use]
    pub fn to_decimal_string(&self) -> String {
        if self.numer == 0 {
            return "0".to_owned();
        }
        let mut out = if self.numer < 0 {
            "-".to_owned()
        } else {
            String::new()
        };
        let mut n = self.denom;
        let mut zeros = 0usize;
        let mut is_pow10 = n > 0;
        while is_pow10 && n > 1 {
            if n.is_multiple_of(10) {
                n /= 10;
                zeros += 1;
            } else {
                is_pow10 = false;
            }
        }
        if is_pow10 {
            let d = self.numer.unsigned_abs().to_string();
            if zeros == 0 {
                out.push_str(&d);
            } else if d.len() <= zeros {
                out.push_str("0.");
                out.extend(std::iter::repeat_n('0', zeros - d.len()));
                out.push_str(&d);
            } else {
                let m = d.len() - zeros;
                out.push_str(d.get(..m).unwrap_or(""));
                out.push('.');
                out.push_str(d.get(m..).unwrap_or(""));
            }
            return out;
        }
        let (num, den) = (self.numer.unsigned_abs(), self.denom.max(1));
        let mut rem = num % den;
        put(&mut out, format_args!("{}", num / den));
        if rem != 0 {
            out.push('.');
        }
        for _ in 0..18 {
            if rem == 0 {
                break;
            }
            rem = rem.saturating_mul(10);
            put(&mut out, format_args!("{}", rem / den));
            rem %= den;
        }
        out
    }

    #[must_use]
    pub fn to_f64_lossy(&self) -> f64 {
        self.to_decimal_string().parse().unwrap_or(0.0)
    }

    #[must_use]
    pub fn to_lean4_rat(&self) -> String {
        if self.denom == 1 {
            format!("({} : Rat)", self.numer)
        } else {
            format!("(({} : Rat) / ({} : Rat))", self.numer, self.denom)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lean4BoundKind {
    IntervalBound,
    SafetyFactor,
    ToleranceStack,
    KinematicWorkspace,
}

impl Lean4BoundKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::IntervalBound => "interval_bound",
            Self::SafetyFactor => "safety_factor",
            Self::ToleranceStack => "tolerance_stack",
            Self::KinematicWorkspace => "kinematic_workspace",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lean4Status {
    Proved,
    Refuted,
    Undecided,
    Unsupported,
}

impl Lean4Status {
    #[must_use]
    pub const fn is_proved(self) -> bool {
        matches!(self, Self::Proved)
    }
    #[must_use]
    pub const fn is_refuted(self) -> bool {
        matches!(self, Self::Refuted)
    }
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Proved => "Proved",
            Self::Refuted => "Refuted",
            Self::Undecided => "Undecided",
            Self::Unsupported => "Unsupported",
        }
    }
    const fn ctor(self) -> &'static str {
        match self {
            Self::Proved => "Verdict.proved",
            Self::Refuted => "Verdict.refuted",
            Self::Undecided => "Verdict.undecided",
            Self::Unsupported => "Verdict.unsupported",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lean4BoundSpec {
    pub name: String,
    pub kind: Lean4BoundKind,
    pub lo: f64,
    pub hi: f64,
    pub target_lo: Option<f64>,
    pub target_hi: Option<f64>,
    pub margin: Option<f64>,
    pub witness: BTreeMap<String, f64>,
    pub unit: Option<String>,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lean4Theorem {
    pub id: String,
    pub source_path: String,
    pub kind: Lean4BoundKind,
    pub status: Lean4Status,
    pub tactic: String,
    pub statement: String,
    pub witness_note: Option<String>,
    pub lean_code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lean4Cert {
    pub module_name: String,
    pub namespace: String,
    pub schema_version: String,
    pub certificate_sha256: String,
    pub theorems: Vec<Lean4Theorem>,
    pub proved_count: usize,
    pub refuted_count: usize,
    pub unproved_count: usize,
    pub lean_source: String,
    pub markdown_summary: String,
    pub typst_summary: String,
}

fn put(out: &mut String, args: fmt::Arguments<'_>) {
    fmt::Write::write_fmt(out, args).unwrap_or(());
}
fn putln(out: &mut String, args: fmt::Arguments<'_>) {
    put(out, args);
    out.push('\n');
}

fn unique_ident(raw: &str, used: &mut BTreeMap<String, usize>) -> String {
    let mut base = String::new();
    let mut sep = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            base.push(ch.to_ascii_lowercase());
            sep = false;
        } else if !sep && !base.is_empty() {
            base.push('_');
            sep = true;
        }
    }
    while base.ends_with('_') {
        base.pop();
    }
    if base.is_empty() {
        base.push_str("obl");
    }
    if base.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        base.insert_str(0, "t_");
    }
    let n = used.entry(base.clone()).or_insert(0);
    *n += 1;
    if *n == 1 {
        base
    } else {
        format!("{base}_{}", *n)
    }
}

fn esc(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

fn kv_f64(detail: &str, key: &str) -> Option<f64> {
    let mark = format!("{key}=");
    let rest = detail.get(detail.find(&mark)? + mark.len()..)?;
    let end = rest
        .find(|c: char| c.is_whitespace() || c == ',' || c == ')')
        .unwrap_or(rest.len());
    rest.get(..end)?
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

fn status_thm(
    id: String,
    src: String,
    kind: Lean4BoundKind,
    st: Lean4Status,
    note: &str,
) -> Lean4Theorem {
    let c = st.ctor();
    let lean_code = format!(
        "def {id}_note : String := \"{}\"\ndef {id}_status : Verdict := {c}\ntheorem {id}_status_eq : {id}_status = {c} := rfl\n",
        esc(note)
    );
    Lean4Theorem {
        id,
        source_path: src,
        kind,
        status: st,
        tactic: "rfl".to_owned(),
        statement: format!("{c} ({note})"),
        witness_note: Some(note.to_owned()),
        lean_code,
    }
}

fn margin_thm(
    id: String,
    src: String,
    kind: Lean4BoundKind,
    m: &ExactRat,
    boxes: Option<usize>,
) -> Lean4Theorem {
    let r = m.to_lean4_rat();
    let stmt = format!("(0 : Rat) ≤ {id}_margin");
    let mut code = format!("def {id}_margin : Rat := {r}\n");
    if let Some(b) = boxes {
        putln(&mut code, format_args!("def {id}_boxes : Nat := {b}"));
    }
    putln(
        &mut code,
        format_args!(
            "theorem {id} : {stmt} := by\n  dsimp [{id}_margin]\n  have h : (0 : Rat) ≤ {r} := by norm_num\n  linarith\ndef {id}_status : Verdict := Verdict.proved"
        ),
    );
    Lean4Theorem {
        id,
        source_path: src,
        kind,
        status: Lean4Status::Proved,
        tactic: "linarith".to_owned(),
        statement: stmt,
        witness_note: None,
        lean_code: code,
    }
}

fn envelope_thm(
    id: String,
    spec: &Lean4BoundSpec,
    lo: &ExactRat,
    hi: &ExactRat,
    t_lo: Option<&ExactRat>,
    t_hi: Option<&ExactRat>,
) -> Lean4Theorem {
    let tag = if spec.kind == Lean4BoundKind::ToleranceStack {
        "target"
    } else {
        "env"
    };
    let mut code = format!(
        "def {id}_lo : Rat := {}\ndef {id}_hi : Rat := {}\n",
        lo.to_lean4_rat(),
        hi.to_lean4_rat()
    );
    let mut defs = vec![format!("{id}_lo"), format!("{id}_hi")];
    let mut parts = Vec::new();
    if let Some(t) = t_lo {
        let nm = format!("{id}_{tag}_lo");
        putln(
            &mut code,
            format_args!("def {nm} : Rat := {}", t.to_lean4_rat()),
        );
        defs.push(nm.clone());
        parts.push(format!("{nm} ≤ {id}_lo"));
    }
    parts.push(format!("{id}_lo ≤ {id}_hi"));
    if let Some(t) = t_hi {
        let nm = format!("{id}_{tag}_hi");
        putln(
            &mut code,
            format_args!("def {nm} : Rat := {}", t.to_lean4_rat()),
        );
        defs.push(nm.clone());
        parts.push(format!("{id}_hi ≤ {nm}"));
    }
    let stmt = parts.join(" ∧ ");
    putln(
        &mut code,
        format_args!(
            "theorem {id} : {stmt} := by\n  dsimp [{}]\n  norm_num\ndef {id}_status : Verdict := Verdict.proved",
            defs.join(", ")
        ),
    );
    Lean4Theorem {
        id,
        source_path: spec.name.clone(),
        kind: spec.kind,
        status: Lean4Status::Proved,
        tactic: "norm_num".to_owned(),
        statement: stmt,
        witness_note: None,
        lean_code: code,
    }
}

fn refuted_thm(
    id: String,
    src: String,
    kind: Lean4BoundKind,
    obs: &ExactRat,
    bnd: &ExactRat,
    note: &str,
) -> Lean4Theorem {
    let (or, br) = (obs.to_lean4_rat(), bnd.to_lean4_rat());
    let mut code = format!(
        "def {id}_witness : CounterexampleWitness :=\n  {{ label := \"{}\", observed := {or}, bound := {br} }}\naxiom {id}_counterexample_axiom : CounterexampleWitness\ndef {id}_note : String := \"{}\"\n",
        esc(&src),
        esc(note)
    );
    let (stmt, tactic) = match obs.cmp_exact(bnd) {
        Ordering::Less => {
            let s = format!("¬ ({or} ≥ {br})");
            putln(
                &mut code,
                format_args!("theorem {id}_refuted : {s} := by norm_num"),
            );
            (s, "norm_num")
        }
        Ordering::Greater => {
            let s = format!("¬ ({or} ≤ {br})");
            putln(
                &mut code,
                format_args!("theorem {id}_refuted : {s} := by norm_num"),
            );
            (s, "norm_num")
        }
        Ordering::Equal => (format!("{id}_status = Verdict.refuted"), "rfl"),
    };
    putln(
        &mut code,
        format_args!(
            "def {id}_status : Verdict := Verdict.refuted\ntheorem {id}_status_eq : {id}_status = Verdict.refuted := rfl"
        ),
    );
    Lean4Theorem {
        id,
        source_path: src,
        kind,
        status: Lean4Status::Refuted,
        tactic: tactic.to_owned(),
        statement: stmt,
        witness_note: Some(note.to_owned()),
        lean_code: code,
    }
}

fn mk_rat_opt(v: Option<f64>) -> Result<Option<ExactRat>, &'static str> {
    v.map_or(Ok(None), |x| {
        ExactRat::try_from_f64(x)
            .map(Some)
            .ok_or("non-finite target")
    })
}

fn eval_spec(id: String, s: &Lean4BoundSpec) -> Lean4Theorem {
    let fail = |msg: &str| {
        status_thm(
            id.clone(),
            s.name.clone(),
            s.kind,
            Lean4Status::Unsupported,
            msg,
        )
    };
    let (Some(lo), Some(hi)) = (ExactRat::try_from_f64(s.lo), ExactRat::try_from_f64(s.hi)) else {
        return fail("non-finite bound");
    };
    let (Ok(t_lo), Ok(t_hi), Ok(margin)) = (
        mk_rat_opt(s.target_lo),
        mk_rat_opt(s.target_hi),
        mk_rat_opt(s.margin),
    ) else {
        return fail("non-finite target");
    };
    let w = if s.witness.is_empty() {
        s.detail.clone()
    } else {
        s.witness
            .iter()
            .map(|(k, v)| {
                format!(
                    "{k}={}",
                    ExactRat::try_from_f64(*v)
                        .map_or_else(|| "nan".to_owned(), |r| r.to_decimal_string())
                )
            })
            .collect::<Vec<_>>()
            .join(",")
    };
    let z = ExactRat::zero();
    if lo.cmp_exact(&hi).is_gt() {
        return refuted_thm(
            id,
            s.name.clone(),
            s.kind,
            &hi,
            &lo,
            &format!("inverted: {w}"),
        );
    }
    if let Some(m) = &margin
        && m.is_negative()
    {
        return refuted_thm(id, s.name.clone(), s.kind, m, &z, &format!("margin<0: {w}"));
    }
    if s.kind == Lean4BoundKind::SafetyFactor && margin.is_none() && lo.is_negative() {
        return refuted_thm(
            id,
            s.name.clone(),
            s.kind,
            &lo,
            &z,
            &format!("safety<0: {w}"),
        );
    }
    if let Some(t) = &t_lo
        && lo.cmp_exact(t).is_lt()
    {
        return refuted_thm(
            id,
            s.name.clone(),
            s.kind,
            &lo,
            t,
            &format!("lo<target: {w}"),
        );
    }
    if let Some(t) = &t_hi
        && hi.cmp_exact(t).is_gt()
    {
        return refuted_thm(
            id,
            s.name.clone(),
            s.kind,
            &hi,
            t,
            &format!("hi>target: {w}"),
        );
    }
    if s.kind == Lean4BoundKind::SafetyFactor {
        return margin_thm(
            id,
            s.name.clone(),
            s.kind,
            margin.as_ref().unwrap_or(&lo),
            None,
        );
    }
    envelope_thm(id, s, &lo, &hi, t_lo.as_ref(), t_hi.as_ref())
}

fn thm_from_proof(id: String, p: &ProofSummary) -> Lean4Theorem {
    let k = Lean4BoundKind::IntervalBound;
    match p.status.as_str() {
        "proved" => {
            if let Some(m) = p.min_margin {
                let Some(rm) = ExactRat::try_from_f64(m) else {
                    return status_thm(
                        id,
                        p.path.clone(),
                        k,
                        Lean4Status::Unsupported,
                        "non-finite min_margin",
                    );
                };
                if rm.is_negative() {
                    return refuted_thm(
                        id,
                        p.path.clone(),
                        Lean4BoundKind::SafetyFactor,
                        &rm,
                        &ExactRat::zero(),
                        &p.detail,
                    );
                }
                return margin_thm(id, p.path.clone(), k, &rm, Some(p.boxes_checked));
            }
            if p.boxes_checked > 0 {
                let stmt = format!("1 ≤ {id}_boxes");
                let lean_code = format!(
                    "def {id}_boxes : Nat := {}\ntheorem {id} : {stmt} := by decide\ndef {id}_status : Verdict := Verdict.proved\n",
                    p.boxes_checked
                );
                return Lean4Theorem {
                    id,
                    source_path: p.path.clone(),
                    kind: k,
                    status: Lean4Status::Proved,
                    tactic: "decide".to_owned(),
                    statement: stmt,
                    witness_note: None,
                    lean_code,
                };
            }
            status_thm(
                id,
                p.path.clone(),
                k,
                Lean4Status::Undecided,
                "missing margin and boxes",
            )
        }
        "counterexample" => {
            let obs = kv_f64(&p.detail, "observed")
                .and_then(ExactRat::try_from_f64)
                .unwrap_or_else(ExactRat::zero);
            let bnd = kv_f64(&p.detail, "bound")
                .and_then(ExactRat::try_from_f64)
                .unwrap_or_else(ExactRat::zero);
            refuted_thm(id, p.path.clone(), k, &obs, &bnd, &p.detail)
        }
        "undecided" => status_thm(id, p.path.clone(), k, Lean4Status::Undecided, &p.detail),
        _ => status_thm(id, p.path.clone(), k, Lean4Status::Unsupported, &p.detail),
    }
}

fn thm_from_margin(id: String, e: &MarginEntry) -> Lean4Theorem {
    eval_spec(
        id,
        &Lean4BoundSpec {
            name: format!("margin.{}", e.path),
            kind: Lean4BoundKind::SafetyFactor,
            lo: e.delta,
            hi: e.delta,
            target_lo: Some(0.0),
            target_hi: None,
            margin: Some(e.delta),
            witness: BTreeMap::new(),
            unit: None,
            detail: e.detail.clone(),
        },
    )
}

fn thm_from_clash(id: String, c: &ClashEntry) -> Lean4Theorem {
    let d = c
        .depth_mm
        .and_then(ExactRat::try_from_f64)
        .unwrap_or_else(ExactRat::zero);
    refuted_thm(
        id,
        format!("clash.{}_{}", c.a, c.b),
        Lean4BoundKind::KinematicWorkspace,
        &d,
        &ExactRat::zero(),
        &format!("clash {} vs {} depth={}", c.a, c.b, d.to_decimal_string()),
    )
}

fn finalize(
    mod_name: &str,
    schema: &str,
    model_sha: &str,
    src_hash: Option<&str>,
    passed: usize,
    total: usize,
    theorems: Vec<Lean4Theorem>,
) -> Lean4Cert {
    let proved_count = theorems.iter().filter(|t| t.status.is_proved()).count();
    let refuted_count = theorems.iter().filter(|t| t.status.is_refuted()).count();
    let unproved_count = theorems.len().saturating_sub(proved_count + refuted_count);
    let cert_sha = src_hash.map_or_else(
        || {
            let body = theorems
                .iter()
                .map(|t| t.lean_code.as_str())
                .collect::<Vec<&str>>()
                .join("\n");
            sha256_hex(
                format!(
                    "{mod_name}|{schema}|{proved_count}|{refuted_count}|{unproved_count}|{body}"
                )
                .as_bytes(),
            )
        },
        str::to_owned,
    );
    let overall = if refuted_count > 0 || passed < total {
        "Verdict.refuted"
    } else if unproved_count > 0 {
        "Verdict.undecided"
    } else {
        "Verdict.proved"
    };
    let mut lean_source = format!(
        "import Mathlib.Tactic\n\nnamespace {LEAN4_NAMESPACE}\n\ndef moduleName : String := \"{}\"\ndef certificateSchemaVersion : String := \"{}\"\ndef modelSha256 : String := \"{}\"\ndef certificateSha256 : String := \"{}\"\n\ninductive Verdict where\n  | proved | refuted | undecided | unsupported\n  deriving DecidableEq, Repr\n\nstructure CounterexampleWitness where\n  label : String\n  observed : Rat\n  bound : Rat\n\n",
        esc(mod_name),
        esc(schema),
        esc(model_sha),
        esc(&cert_sha)
    );
    let mut markdown_summary = format!(
        "# Lean 4 Proof Certificate: {mod_name}\n\n- Namespace: `{LEAN4_NAMESPACE}`\n- SHA-256: `{cert_sha}`\n\n| Theorem | Kind | Status | Tactic |\n| --- | --- | --- | --- |\n"
    );
    let mut typst_summary = format!(
        "= Lean 4 Proof Certificate: {mod_name}\n\n- Namespace: `{LEAN4_NAMESPACE}`\n- SHA-256: `{cert_sha}`\n\n#table(\n  columns: 4,\n  [Theorem], [Kind], [Status], [Tactic],\n"
    );
    for t in &theorems {
        lean_source.push_str(&t.lean_code);
        lean_source.push('\n');
        putln(
            &mut markdown_summary,
            format_args!(
                "| `{}` | `{}` | {} | `{}` |",
                t.id.replace('|', "\\|"),
                t.kind.label(),
                t.status.label(),
                t.tactic
            ),
        );
        putln(
            &mut typst_summary,
            format_args!(
                "  [{}], [{}], [{}], [{}],",
                t.id,
                t.kind.label(),
                t.status.label(),
                t.tactic
            ),
        );
    }
    putln(
        &mut lean_source,
        format_args!(
            "def checksPassed : Nat := {passed}\ndef checksTotal : Nat := {total}\ndef certificateVerdict : Verdict := {overall}\ntheorem certificateVerdict_eq : certificateVerdict = {overall} := rfl\n\nend {LEAN4_NAMESPACE}"
        ),
    );
    typst_summary.push_str(")\n");
    Lean4Cert {
        module_name: mod_name.to_owned(),
        namespace: LEAN4_NAMESPACE.to_owned(),
        schema_version: schema.to_owned(),
        certificate_sha256: cert_sha,
        theorems,
        proved_count,
        refuted_count,
        unproved_count,
        lean_source,
        markdown_summary,
        typst_summary,
    }
}

#[must_use]
pub fn export_lean4_bounds(module_name: &str, items: &[Lean4BoundSpec]) -> Lean4Cert {
    let mut used = BTreeMap::new();
    let theorems: Vec<Lean4Theorem> = items
        .iter()
        .map(|s| eval_spec(unique_ident(&s.name, &mut used), s))
        .collect();
    let passed = theorems.iter().filter(|t| t.status.is_proved()).count();
    let total = theorems.len();
    finalize(
        module_name,
        SCHEMA_VERSION,
        &sha256_hex(module_name.as_bytes()),
        None,
        passed,
        total,
        theorems,
    )
}

#[must_use]
pub fn export_lean4_certificate(cert: &VerificationCertificate) -> Lean4Cert {
    let mut used = BTreeMap::new();
    let mut theorems = Vec::new();
    for p in &cert.interval_proofs {
        theorems.push(thm_from_proof(unique_ident(&p.path, &mut used), p));
    }
    for m in &cert.headroom_top {
        theorems.push(thm_from_margin(
            unique_ident(&format!("margin_{}_{}", m.rank, m.path), &mut used),
            m,
        ));
    }
    for c in &cert.clashes {
        theorems.push(thm_from_clash(
            unique_ident(&format!("clash_{}_{}", c.a, c.b), &mut used),
            c,
        ));
    }
    let mod_name = format!(
        "archee_cert_{}",
        cert.model_sha256.get(..12).unwrap_or("model")
    );
    finalize(
        &mod_name,
        &cert.schema_version,
        &cert.model_sha256,
        Some(&cert.certificate_sha256),
        cert.checks_passed,
        cert.checks_total,
        theorems,
    )
}

#[cfg(test)]
#[path = "lean4.test.rs"]
mod tests;
