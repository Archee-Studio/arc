use core::fmt;
use arc_physics::{DirichletNode, FlowSource, NetworkBranch};
use arc_units::Dims;
use crate::error::SimError;
use crate::solver_backends::{parse_eigen_wire, parse_flow_wire};
use crate::solver_ir::{
    CandidateSolution, EllipticSystem, ProblemForm, ProblemIr, ProblemPayload, SOLVER_WIRE_FORMAT,
    fin, fin1, norm_f, spec, to_hex, we,
};

fn esc(s: &str) -> String { s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r") }
fn unesc(s: &str) -> Result<String, SimError> {
    let (mut o, mut it) = (String::with_capacity(s.len()), s.chars());
    while let Some(ch) = it.next() {
        if ch != '\\' { o.push(ch); continue; }
        match it.next() {
            Some('\\') => o.push('\\'), Some('n') => o.push('\n'), Some('r') => o.push('\r'),
            Some(x) => return Err(we(format!("esc '\\{x}'"))), None => return Err(we("esc")),
        }
    }
    Ok(o)
}
fn from_hex_nib(c: u8) -> Result<u8, SimError> {
    match c {
        b'0'..=b'9' => Ok(c - b'0'), b'a'..=b'f' => Ok(c - b'a' + 10), b'A'..=b'F' => Ok(c - b'A' + 10),
        _ => Err(we("hex")),
    }
}
fn from_hex(s: &str) -> Result<Vec<u8>, SimError> {
    let (pairs, rem) = s.as_bytes().as_chunks::<2>();
    if !rem.is_empty() { return Err(we("hex_len")); }
    let mut out = Vec::with_capacity(pairs.len());
    for &[h, l] in pairs {
        out.push((from_hex_nib(h)? << 4) | from_hex_nib(l)?);
    }
    Ok(out)
}
fn parse_digest(s: &str) -> Result<[u8; 32], SimError> {
    from_hex(s)?.try_into().map_err(|_e| we("digest_len"))
}
pub(crate) fn csv<T: fmt::Display>(xs: &[T]) -> String {
    xs.iter().map(ToString::to_string).collect::<Vec<_>>().join(",")
}
fn pf(s: &str) -> Result<f64, SimError> {
    let v = s.parse::<f64>().map_err(|e| we(e.to_string()))?;
    fin1(v, "num")?;
    Ok(v)
}
fn pu(s: &str) -> Result<usize, SimError> { s.parse::<usize>().map_err(|e| we(e.to_string())) }
pub(crate) fn parse_csv_f64(v: &str) -> Result<Vec<f64>, SimError> {
    if v.is_empty() { Ok(Vec::new()) } else { v.split(',').map(pf).collect() }
}
pub(crate) fn parse_csv_usize(v: &str) -> Result<Vec<usize>, SimError> {
    if v.is_empty() { Ok(Vec::new()) } else { v.split(',').map(pu).collect() }
}
fn parse_dims_csv(v: &str) -> Result<Vec<Dims>, SimError> {
    if v.is_empty() { return Ok(Vec::new()); }
    v.split(';').map(|g| {
        let mut exps = [0_i16; 8];
        let parts: Vec<&str> = g.split(',').collect();
        if parts.len() != 8 { return Err(we("dims")); }
        for (dst, src) in exps.iter_mut().zip(parts) {
            *dst = src.parse::<i16>().map_err(|e| we(e.to_string()))?;
        }
        Ok(Dims(exps))
    }).collect()
}
fn parse_dims_field(v: &str) -> Result<Dims, SimError> {
    let mut xs = parse_dims_csv(v)?;
    xs.pop().ok_or_else(|| we("dims"))
}
fn parse_branches(v: &str) -> Result<Vec<NetworkBranch>, SimError> {
    if v.is_empty() { return Ok(Vec::new()); }
    v.split(',').map(|item| {
        let mut it = item.split(':');
        let (Some(n0), Some(n1), Some(g), None) = (it.next(), it.next(), it.next(), it.next()) else {
            return Err(we("branch"));
        };
        Ok(NetworkBranch { n0: pu(n0)?, n1: pu(n1)?, conductance: pf(g)? })
    }).collect()
}
fn parse_node_vals(v: &str) -> Result<Vec<(usize, f64)>, SimError> {
    if v.is_empty() { return Ok(Vec::new()); }
    v.split(',').map(|item| {
        let (node, val) = item.split_once(':').ok_or_else(|| we("pair"))?;
        Ok((pu(node)?, pf(val)?))
    }).collect()
}

pub fn encode_problem_wire(p: &ProblemIr) -> Result<String, SimError> {
    let tol = norm_f(p.tolerance, "tolerance")?;
    if tol <= 0.0 { return Err(spec("tolerance", "non_positive")); }
    let dims = p.dim_tags.iter().map(|d| csv(&d.0)).collect::<Vec<_>>().join(";");
    let h = format!(
        "wire={SOLVER_WIRE_FORMAT}\ndigest={}\nform={}\nname={}\ntolerance={tol}\nmax_iterations={}\ndim_tags={dims}\n",
        to_hex(&p.digest()), p.form.as_str(), esc(&p.name), p.max_iterations
    );
    let b = match &p.payload {
        ProblemPayload::Elliptic(s) => {
            s.check()?;
            format!(
                "payload_kind=elliptic\nn={}\nrow_ptr={}\ncol_idx={}\nvalues={}\nrhs={}\n",
                s.n, csv(&s.row_ptr), csv(&s.col_idx), csv(&s.values), csv(&s.rhs)
            )
        }
        ProblemPayload::ConservationFlow(s) => s.encode_wire()?,
        ProblemPayload::Eigen(s) => s.encode_wire()?,
        ProblemPayload::Opaque { format, bytes } => {
            format!("payload_kind=opaque\nformat={}\nbytes_hex={}\n", esc(format), to_hex(bytes))
        }
    };
    Ok(h + &b)
}

pub fn decode_problem_wire(wire: &str) -> Result<ProblemIr, SimError> {
    let (mut seen_wire, mut digest, mut form, mut name, mut tol, mut max_it, mut dims, mut kind) =
        (false, None, None, None, None, None, None, None);
    let (mut n, mut rp, mut ci, mut vals, mut rhs, mut md, mut cd, mut nm) =
        (None, None, None, None, None, None, None, None);
    let (mut nn, mut pe, mut pfl, mut br, mut fx, mut fs, mut fmt_s, mut bhex) =
        (None, None, None, None, None, None, None, None);
    for l in wire.lines().filter(|l| !l.trim().is_empty()) {
        let (k, v) = l.split_once('=').ok_or_else(|| we("line"))?;
        let dup = match k {
            "wire" if v == SOLVER_WIRE_FORMAT => { let d = seen_wire; seen_wire = true; d }
            "wire" => return Err(we("wire")),
            "digest" => digest.replace(parse_digest(v)?).is_some(),
            "form" => form.replace(ProblemForm::parse(v)?).is_some(),
            "name" => name.replace(unesc(v)?).is_some(),
            "tolerance" => { let t = pf(v)?; if t <= 0.0 { return Err(we("tolerance")); } tol.replace(t).is_some() }
            "max_iterations" => max_it.replace(pu(v)?).is_some(),
            "dim_tags" => dims.replace(parse_dims_csv(v)?).is_some(),
            "payload_kind" => kind.replace(v).is_some(),
            "n" => n.replace(pu(v)?).is_some(),
            "row_ptr" => rp.replace(v).is_some(),
            "col_idx" => ci.replace(v).is_some(),
            "values" => vals.replace(v).is_some(),
            "rhs" => rhs.replace(v).is_some(),
            "m_diag" => md.replace(v).is_some(),
            "constrained_dofs" => cd.replace(v).is_some(),
            "n_modes" => nm.replace(pu(v)?).is_some(),
            "n_nodes" => nn.replace(pu(v)?).is_some(),
            "port_effort" => pe.replace(parse_dims_field(v)?).is_some(),
            "port_flow" => pfl.replace(parse_dims_field(v)?).is_some(),
            "branches" => br.replace(parse_branches(v)?).is_some(),
            "fixed_nodes" => fx.replace(parse_node_vals(v)?.into_iter().map(|(node, effort)| DirichletNode { node, effort }).collect()).is_some(),
            "flow_sources" => fs.replace(parse_node_vals(v)?.into_iter().map(|(node, flow)| FlowSource { node, flow }).collect()).is_some(),
            "format" => fmt_s.replace(unesc(v)?).is_some(),
            "bytes_hex" => bhex.replace(from_hex(v)?).is_some(),
            x => return Err(we(format!("key '{x}'"))),
        };
        if dup { return Err(we(format!("dup '{k}'"))); }
    }
    if !seen_wire { return Err(we("missing wire")); }
    let payload = match kind.ok_or_else(|| we("payload_kind"))? {
        "elliptic" => {
            let s = EllipticSystem {
                n: n.ok_or_else(|| we("n"))?,
                row_ptr: parse_csv_usize(rp.ok_or_else(|| we("row_ptr"))?)?,
                col_idx: parse_csv_usize(ci.ok_or_else(|| we("col_idx"))?)?,
                values: parse_csv_f64(vals.ok_or_else(|| we("values"))?)?,
                rhs: parse_csv_f64(rhs.ok_or_else(|| we("rhs"))?)?,
            };
            s.check()?;
            ProblemPayload::Elliptic(s)
        }
        "conservation_flow" => ProblemPayload::ConservationFlow(parse_flow_wire(nn, pe, pfl, br, fx, fs)?),
        "eigen" => ProblemPayload::Eigen(parse_eigen_wire(n, rp, ci, vals, md, cd, nm)?),
        "opaque" => ProblemPayload::Opaque { format: fmt_s.ok_or_else(|| we("format"))?, bytes: bhex.ok_or_else(|| we("bytes_hex"))? },
        _ => return Err(we("payload_kind")),
    };
    let p = ProblemIr {
        form: form.ok_or_else(|| we("form"))?, name: name.ok_or_else(|| we("name"))?,
        tolerance: tol.ok_or_else(|| we("tolerance"))?, max_iterations: max_it.ok_or_else(|| we("max_iterations"))?,
        dim_tags: dims.ok_or_else(|| we("dim_tags"))?, payload,
    };
    if p.digest() != digest.ok_or_else(|| we("digest"))? { return Err(we("digest_mismatch")); }
    Ok(p)
}

pub fn encode_candidate_wire(c: &CandidateSolution) -> Result<String, SimError> {
    fin(&c.values, "values")?;
    let (r, e) = (norm_f(c.reported_residual, "residual")?, norm_f(c.conservation_error, "conservation")?);
    if r < 0.0 || e < 0.0 { return Err(we("negative")); }
    Ok(format!(
        "wire={SOLVER_WIRE_FORMAT}\nsolver_kind={}\nvalues={}\nreported_residual={r}\nconservation_error={e}\ntrusted={}\n",
        esc(&c.solver_kind), csv(&c.values), c.trusted
    ))
}

pub fn encode_candidate_wire_with_digest(c: &CandidateSolution, problem_digest: &[u8; 32]) -> Result<String, SimError> {
    Ok(encode_candidate_wire(c)? + &format!("problem_digest={}\n", to_hex(problem_digest)))
}

fn decode_candidate_raw(wire: &str) -> Result<(CandidateSolution, Option<[u8; 32]>), SimError> {
    let (mut seen_wire, mut kind, mut vals, mut res, mut cons, mut tr, mut p_dig) =
        (false, None, None, None, None, None, None);
    for l in wire.lines().filter(|l| !l.trim().is_empty()) {
        let (k, v) = l.split_once('=').ok_or_else(|| we("line"))?;
        let dup = match k {
            "wire" if v == SOLVER_WIRE_FORMAT => { let d = seen_wire; seen_wire = true; d }
            "wire" => return Err(we("wire")),
            "solver_kind" => kind.replace(unesc(v)?).is_some(),
            "values" => vals.replace(parse_csv_f64(v)?).is_some(),
            "reported_residual" => { let r = pf(v)?; if r < 0.0 { return Err(we("neg_res")); } res.replace(r).is_some() }
            "conservation_error" => { let e = pf(v)?; if e < 0.0 { return Err(we("neg_cons")); } cons.replace(e).is_some() }
            "trusted" => tr.replace(match v { "true" => true, "false" => false, _ => return Err(we("bool")) }).is_some(),
            "problem_digest" => p_dig.replace(parse_digest(v)?).is_some(),
            x => return Err(we(format!("key '{x}'"))),
        };
        if dup { return Err(we(format!("dup '{k}'"))); }
    }
    if !seen_wire { return Err(we("missing wire")); }
    Ok((CandidateSolution {
        solver_kind: kind.ok_or_else(|| we("kind"))?, values: vals.ok_or_else(|| we("vals"))?,
        reported_residual: res.ok_or_else(|| we("res"))?, conservation_error: cons.ok_or_else(|| we("cons"))?,
        trusted: tr.ok_or_else(|| we("trusted"))?,
    }, p_dig))
}

pub fn decode_candidate_wire(wire: &str) -> Result<CandidateSolution, SimError> {
    decode_candidate_raw(wire).map(|(c, _)| c)
}

pub fn decode_candidate_wire_bound(wire: &str, expected: &[u8; 32]) -> Result<CandidateSolution, SimError> {
    let (c, d) = decode_candidate_raw(wire)?;
    if d.as_ref() != Some(expected) { return Err(we("problem_digest_mismatch")); }
    Ok(c)
}

pub(crate) fn decode_candidate_wire_opt_bound(wire: &str, expected: &[u8; 32]) -> Result<CandidateSolution, SimError> {
    let (c, d) = decode_candidate_raw(wire)?;
    if let Some(got) = d && &got != expected { return Err(we("problem_digest_mismatch")); }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use arc_units::Dims;
    use super::{
        decode_candidate_wire, decode_candidate_wire_bound, decode_problem_wire,
        encode_candidate_wire, encode_candidate_wire_with_digest, encode_problem_wire,
    };
    use crate::error::SimError;
    use crate::solver_ir::{CandidateSolution, EllipticSystem, ProblemForm, ProblemIr, ProblemPayload, SOLVER_WIRE_FORMAT};
    fn ok(c: bool, m: &str) -> Result<(), String> { if c { Ok(()) } else { Err(m.into()) } }
    fn es(e: SimError) -> String { e.to_string() }
    fn spd() -> ProblemIr {
        ProblemIr {
            form: ProblemForm::Elliptic, name: "p1d".into(), tolerance: 1e-10, max_iterations: 64,
            dim_tags: vec![Dims::FORCE, Dims::LENGTH],
            payload: ProblemPayload::Elliptic(EllipticSystem {
                n: 3, row_ptr: vec![0, 2, 5, 7], col_idx: vec![0, 1, 0, 1, 2, 1, 2],
                values: vec![4.0, -1.0, -1.0, 4.0, -1.0, -1.0, 4.0], rhs: vec![3.0, 2.0, 3.0],
            }),
        }
    }
    #[test]
    fn wire_roundtrip_and_guards() -> Result<(), String> {
        let p = spd(); let pw = encode_problem_wire(&p).map_err(es)?;
        ok(pw.contains(SOLVER_WIRE_FORMAT) && pw.contains("payload_kind=elliptic"), "pw")?;
        ok(decode_problem_wire(&pw).map_err(es)? == p, "problem rt")?;
        let c = CandidateSolution { solver_kind: "ext.cuda\nv1".into(), values: vec![1.0, -2.5, 0.0], reported_residual: 1e-12, conservation_error: 2e-13, trusted: false };
        let cw = encode_candidate_wire_with_digest(&c, &p.digest()).map_err(es)?;
        let d = decode_candidate_wire(&encode_candidate_wire(&c).map_err(es)?).map_err(es)?;
        let db = decode_candidate_wire_bound(&cw, &p.digest()).map_err(es)?;
        let mut p2 = p.clone(); p2.tolerance = 1e-8;
        ok(d == c && db == c && p.digest() == spd().digest() && p.digest() != p2.digest(), "rt")?;
        ok(decode_candidate_wire("solver_kind=a\nvalues=1\nreported_residual=0\nconservation_error=0\ntrusted=false\n").is_err(), "missing wire")?;
        ok(decode_candidate_wire(&format!("wire={SOLVER_WIRE_FORMAT}\nsolver_kind=a\nvalues=1\nreported_residual=-1\nconservation_error=0\ntrusted=false\n")).is_err(), "neg res")?;
        ok(decode_candidate_wire(&format!("wire={SOLVER_WIRE_FORMAT}\nsolver_kind=a\nvalues=1\nreported_residual=0\nconservation_error=-1\ntrusted=false\n")).is_err(), "neg cons")?;
        ok(decode_candidate_wire_bound(&cw, &p2.digest()).is_err(), "wrong digest")
    }
}
