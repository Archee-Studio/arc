use core::fmt::{self, Write};

use serde::{Deserialize, Serialize};

const UNMATCHED: u32 = u32::MAX;
const INF_DIST: u32 = u32::MAX;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BltError {
    Validation(String),
    Format,
}

impl fmt::Display for BltError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Validation(msg) => f.write_str(msg),
            Self::Format => f.write_str("xml formatting error"),
        }
    }
}

impl From<fmt::Error> for BltError {
    fn from(_err: fmt::Error) -> Self {
        Self::Format
    }
}

impl std::error::Error for BltError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Causality {
    Parameter,
    CalculatedParameter,
    Input,
    Output,
    Local,
    Independent,
}

impl Causality {
    fn fmi_str(self) -> &'static str {
        match self {
            Self::Parameter => "parameter",
            Self::CalculatedParameter => "calculatedParameter",
            Self::Input => "input",
            Self::Output => "output",
            Self::Local => "local",
            Self::Independent => "independent",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Variability {
    Constant,
    Fixed,
    Tunable,
    Discrete,
    Continuous,
}
impl Variability {
    fn fmi_str(self) -> &'static str {
        match self {
            Self::Constant => "constant",
            Self::Fixed => "fixed",
            Self::Tunable => "tunable",
            Self::Discrete => "discrete",
            Self::Continuous => "continuous",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VarSpec {
    pub name: String,
    pub causality: Causality,
    pub variability: Variability,
    pub unit: Option<String>,
    pub start: Option<f64>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EqSpec {
    pub name: String,
    pub vars: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EqSystem {
    pub vars: Vec<VarSpec>,
    pub eqs: Vec<EqSpec>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StructuralStatus {
    Regular,
    UnderConstrained,
    OverConstrained,
    Singular,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum BltBlock {
    ScalarEq {
        eq: usize,
        var: usize,
    },
    AlgebraicLoop {
        eqs: Vec<usize>,
        vars: Vec<usize>,
        tearing_candidates: Vec<usize>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BltResult {
    pub status: StructuralStatus,
    pub num_eqs: usize,
    pub num_vars: usize,
    pub matched_count: usize,
    pub eq_to_var: Vec<Option<usize>>,
    pub var_to_eq: Vec<Option<usize>>,
    pub unmatched_eqs: Vec<usize>,
    pub unmatched_vars: Vec<usize>,
    pub blocks: Vec<BltBlock>,
}

fn g(s: &[u32], i: usize) -> u32 {
    s.get(i).copied().unwrap_or(UNMATCHED)
}

fn set_u32(s: &mut [u32], i: usize, val: u32) {
    if let Some(slot) = s.get_mut(i) {
        *slot = val;
    }
}

fn set_u8(s: &mut [u8], i: usize, val: u8) {
    if let Some(slot) = s.get_mut(i) {
        *slot = val;
    }
}

fn min_u32(s: &mut [u32], i: usize, val: u32) {
    if let Some(slot) = s.get_mut(i) {
        *slot = (*slot).min(val);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CsrBipartite {
    pub num_eqs: usize,
    pub num_vars: usize,
    pub row_offsets: Vec<u32>,
    pub col_vars: Vec<u32>,
}

#[inline]
fn idx(v: u32) -> usize {
    usize::try_from(v).unwrap_or(usize::MAX)
}

#[inline]
fn id(v: usize) -> Option<u32> {
    u32::try_from(v).ok()
}

impl CsrBipartite {
    pub fn from_system(system: &EqSystem) -> Result<Self, BltError> {
        let num_eqs = system.eqs.len();
        let num_vars = system.vars.len();
        let max_n = idx(u32::MAX - 1);
        if num_eqs > max_n || num_vars > max_n {
            return Err(BltError::Validation(
                "system exceeds u32 index limit".to_owned(),
            ));
        }
        let mut row_offsets = Vec::with_capacity(num_eqs + 1);
        let mut col_vars = Vec::new();
        let mut row = Vec::new();
        row_offsets.push(0);
        for (eq_idx, eq) in system.eqs.iter().enumerate() {
            row.clear();
            for &var_idx in &eq.vars {
                if var_idx >= num_vars {
                    return Err(BltError::Validation(format!(
                        "equation {eq_idx} references out-of-range variable {var_idx}"
                    )));
                }
                let vid = u32::try_from(var_idx)
                    .map_err(|err| BltError::Validation(format!("var index overflow: {err}")))?;
                row.push(vid);
            }
            row.sort_unstable();
            row.dedup();
            col_vars.extend_from_slice(&row);
            let off = u32::try_from(col_vars.len())
                .map_err(|err| BltError::Validation(format!("edge count overflow: {err}")))?;
            row_offsets.push(off);
        }
        Ok(Self {
            num_eqs,
            num_vars,
            row_offsets,
            col_vars,
        })
    }

    fn validate(&self) -> Result<(), BltError> {
        if self.row_offsets.len() != self.num_eqs + 1 {
            return Err(BltError::Validation("bad row_offsets length".to_owned()));
        }
        let last = self.row_offsets.last().copied().unwrap_or(0);
        if idx(last) != self.col_vars.len() {
            return Err(BltError::Validation("row_offsets end mismatch".to_owned()));
        }
        Ok(())
    }

    #[inline]
    fn row_range(&self, eq: usize) -> Option<(usize, usize)> {
        let s = idx(self.row_offsets.get(eq).copied()?);
        let e = idx(self.row_offsets.get(eq + 1).copied()?);
        (s <= e && e <= self.col_vars.len()).then_some((s, e))
    }

    #[inline]
    fn col(&self, pos: usize) -> Option<u32> {
        self.col_vars.get(pos).copied()
    }
}

struct HkWorkspace {
    pair_eq: Vec<u32>,
    pair_var: Vec<u32>,
    dist: Vec<u32>,
    queue: Vec<u32>,
    cur_edge: Vec<u32>,
    stack_eq: Vec<u32>,
    stack_var: Vec<u32>,
}

impl HkWorkspace {
    fn new(num_eqs: usize, num_vars: usize) -> Self {
        Self {
            pair_eq: vec![UNMATCHED; num_eqs],
            pair_var: vec![UNMATCHED; num_vars],
            dist: vec![INF_DIST; num_eqs],
            queue: Vec::with_capacity(num_eqs),
            cur_edge: vec![0; num_eqs],
            stack_eq: Vec::with_capacity(num_eqs),
            stack_var: Vec::with_capacity(num_eqs),
        }
    }

    fn bfs(&mut self, csr: &CsrBipartite) -> u32 {
        self.queue.clear();
        let mut found = INF_DIST;
        for eq in 0..csr.num_eqs {
            let free = g(&self.pair_eq, eq) == UNMATCHED;
            set_u32(&mut self.dist, eq, if free { 0 } else { INF_DIST });
            if free && let Some(eid) = id(eq) {
                self.queue.push(eid);
            }
        }
        let mut head = 0usize;
        while let Some(&eq_u32) = self.queue.get(head) {
            head += 1;
            let eq = idx(eq_u32);
            let de = g(&self.dist, eq);
            if de >= found {
                continue;
            }
            let Some((start, end)) = csr.row_range(eq) else {
                continue;
            };
            for pos in start..end {
                let Some(v) = csr.col(pos) else { continue };
                let ne = g(&self.pair_var, idx(v));
                if ne == UNMATCHED {
                    found = de + 1;
                } else if g(&self.dist, idx(ne)) == INF_DIST {
                    set_u32(&mut self.dist, idx(ne), de + 1);
                    self.queue.push(ne);
                }
            }
        }
        found
    }

    fn try_augment(&mut self, csr: &CsrBipartite, start_eq: u32) -> bool {
        self.stack_eq.clear();
        self.stack_var.clear();
        self.stack_eq.push(start_eq);
        while let Some(&eq_u32) = self.stack_eq.last() {
            let eq = idx(eq_u32);
            let de = g(&self.dist, eq);
            let end = csr.row_range(eq).map_or(0, |(_, e)| e);
            let pos = self.cur_edge.get(eq).copied().map_or(end, idx);
            if pos >= end {
                set_u32(&mut self.dist, eq, INF_DIST);
                self.stack_eq.pop();
                self.stack_var.pop();
                continue;
            }
            if let Some(np) = id(pos + 1) {
                set_u32(&mut self.cur_edge, eq, np);
            }
            let Some(v) = csr.col(pos) else { continue };
            let next_eq = g(&self.pair_var, idx(v));
            if next_eq == UNMATCHED {
                self.stack_var.push(v);
                self.commit_path();
                return true;
            }
            if g(&self.dist, idx(next_eq)) == de + 1 {
                self.stack_var.push(v);
                self.stack_eq.push(next_eq);
            }
        }
        false
    }

    fn commit_path(&mut self) {
        for i in 0..self.stack_eq.len() {
            let (Some(&pe), Some(&pv)) = (self.stack_eq.get(i), self.stack_var.get(i)) else {
                continue;
            };
            set_u32(&mut self.pair_eq, idx(pe), pv);
            set_u32(&mut self.pair_var, idx(pv), pe);
        }
    }

    fn solve(&mut self, csr: &CsrBipartite) -> usize {
        let mut matched = 0usize;
        while self.bfs(csr) != INF_DIST {
            let n = csr.num_eqs.min(self.cur_edge.len());
            if let (Some(dst), Some(src)) = (self.cur_edge.get_mut(..n), csr.row_offsets.get(..n)) {
                dst.copy_from_slice(src);
            }
            for eq in 0..csr.num_eqs {
                if g(&self.pair_eq, eq) == UNMATCHED
                    && let Some(eid) = id(eq)
                    && self.try_augment(csr, eid)
                {
                    matched += 1;
                }
            }
        }
        matched
    }
}

struct TarjanState {
    index: Vec<u32>,
    low: Vec<u32>,
    on_stack: Vec<u8>,
    t_stack: Vec<u32>,
    d_node: Vec<u32>,
    d_pos: Vec<u32>,
    next_index: u32,
}

impl TarjanState {
    fn new(n: usize) -> Self {
        Self {
            index: vec![UNMATCHED; n],
            low: vec![UNMATCHED; n],
            on_stack: vec![0; n],
            t_stack: Vec::with_capacity(n),
            d_node: Vec::with_capacity(n),
            d_pos: Vec::with_capacity(n),
            next_index: 0,
        }
    }

    fn visit_root(
        &mut self,
        root: u32,
        csr: &CsrBipartite,
        pair_eq: &[u32],
        pair_var: &[u32],
        sccs: &mut Vec<Vec<usize>>,
    ) {
        self.push_node(root, csr);
        while let Some(&u_u32) = self.d_node.last() {
            let u = idx(u_u32);
            let end = csr.row_range(u).map_or(0, |(_, e)| e);
            let pos = self.d_pos.last().copied().map_or(end, idx);
            if pos < end {
                if let Some(p) = self.d_pos.last_mut()
                    && let Some(np) = id(pos + 1)
                {
                    *p = np;
                }
                self.step_edge(u, pos, csr, pair_eq, pair_var);
            } else {
                self.finish_node(u_u32, sccs);
            }
        }
    }

    fn push_node(&mut self, node: u32, csr: &CsrBipartite) {
        let u = idx(node);
        let cur = self.next_index;
        self.next_index += 1;
        set_u32(&mut self.index, u, cur);
        set_u32(&mut self.low, u, cur);
        set_u8(&mut self.on_stack, u, 1);
        self.t_stack.push(node);
        self.d_node.push(node);
        self.d_pos
            .push(csr.row_offsets.get(u).copied().unwrap_or(0));
    }

    fn step_edge(
        &mut self,
        u: usize,
        pos: usize,
        csr: &CsrBipartite,
        pair_eq: &[u32],
        pair_var: &[u32],
    ) {
        let Some(v) = csr.col(pos) else { return };
        if v == g(pair_eq, u) {
            return;
        }
        let dep_u32 = g(pair_var, idx(v));
        if dep_u32 == UNMATCHED {
            return;
        }
        let dep = idx(dep_u32);
        let dep_idx = g(&self.index, dep);
        if dep_idx == UNMATCHED {
            self.push_node(dep_u32, csr);
        } else if self.on_stack.get(dep).copied().unwrap_or(0) == 1 {
            min_u32(&mut self.low, u, dep_idx);
        }
    }

    fn finish_node(&mut self, u_u32: u32, sccs: &mut Vec<Vec<usize>>) {
        self.d_node.pop();
        self.d_pos.pop();
        let u = idx(u_u32);
        let lu = g(&self.low, u);
        if let Some(&pu) = self.d_node.last() {
            min_u32(&mut self.low, idx(pu), lu);
        }
        if lu == g(&self.index, u) {
            let mut comp = Vec::new();
            while let Some(w_u32) = self.t_stack.pop() {
                set_u8(&mut self.on_stack, idx(w_u32), 0);
                comp.push(idx(w_u32));
                if w_u32 == u_u32 {
                    break;
                }
            }
            sccs.push(comp);
        }
    }
}

fn find_tearing_candidates(csr: &CsrBipartite, eqs: &[usize], vars: &[usize]) -> Vec<usize> {
    let mut degrees = Vec::with_capacity(vars.len());
    for &var in vars {
        let Some(vid) = id(var) else { continue };
        let count = eqs
            .iter()
            .filter(|&&eq| {
                csr.row_range(eq)
                    .is_some_and(|(s, e)| (s..e).any(|i| csr.col(i) == Some(vid)))
            })
            .count();
        degrees.push((count, var));
    }
    degrees.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    degrees.into_iter().map(|(_, v)| v).collect()
}

fn build_blocks(csr: &CsrBipartite, pair_eq: &[u32], sccs: Vec<Vec<usize>>) -> Vec<BltBlock> {
    let mut blocks = Vec::with_capacity(sccs.len());
    for mut eqs in sccs {
        if let (1, Some(&eq)) = (eqs.len(), eqs.first()) {
            let v = g(pair_eq, eq);
            if v != UNMATCHED {
                blocks.push(BltBlock::ScalarEq { eq, var: idx(v) });
            }
        } else {
            eqs.sort_unstable();
            let mut vars: Vec<usize> = eqs
                .iter()
                .filter_map(|&e| {
                    let v = g(pair_eq, e);
                    (v != UNMATCHED).then_some(idx(v))
                })
                .collect();
            vars.sort_unstable();
            let tearing_candidates = find_tearing_candidates(csr, &eqs, &vars);
            blocks.push(BltBlock::AlgebraicLoop {
                eqs,
                vars,
                tearing_candidates,
            });
        }
    }
    blocks
}

pub fn analyze_csr(csr: &CsrBipartite) -> Result<BltResult, BltError> {
    csr.validate()?;
    let mut hk = HkWorkspace::new(csr.num_eqs, csr.num_vars);
    let matched_count = hk.solve(csr);
    let mut tarjan = TarjanState::new(csr.num_eqs);
    let mut sccs = Vec::new();
    for eq in 0..csr.num_eqs {
        if g(&hk.pair_eq, eq) != UNMATCHED
            && g(&tarjan.index, eq) == UNMATCHED
            && let Some(eid) = id(eq)
        {
            tarjan.visit_root(eid, csr, &hk.pair_eq, &hk.pair_var, &mut sccs);
        }
    }
    let blocks = build_blocks(csr, &hk.pair_eq, sccs);
    let eq_to_var: Vec<Option<usize>> = hk
        .pair_eq
        .iter()
        .map(|&v| (v != UNMATCHED).then_some(idx(v)))
        .collect();
    let var_to_eq: Vec<Option<usize>> = hk
        .pair_var
        .iter()
        .map(|&e| (e != UNMATCHED).then_some(idx(e)))
        .collect();
    let unmatched_eqs: Vec<usize> = eq_to_var
        .iter()
        .enumerate()
        .filter_map(|(i, v)| v.is_none().then_some(i))
        .collect();
    let unmatched_vars: Vec<usize> = var_to_eq
        .iter()
        .enumerate()
        .filter_map(|(i, e)| e.is_none().then_some(i))
        .collect();
    let status = match (unmatched_eqs.is_empty(), unmatched_vars.is_empty()) {
        (true, true) => StructuralStatus::Regular,
        (true, false) => StructuralStatus::UnderConstrained,
        (false, true) => StructuralStatus::OverConstrained,
        (false, false) => StructuralStatus::Singular,
    };
    Ok(BltResult {
        status,
        num_eqs: csr.num_eqs,
        num_vars: csr.num_vars,
        matched_count,
        eq_to_var,
        var_to_eq,
        unmatched_eqs,
        unmatched_vars,
        blocks,
    })
}

pub fn analyze_system(system: &EqSystem) -> Result<BltResult, BltError> {
    let csr = CsrBipartite::from_system(system)?;
    analyze_csr(&csr)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fmi2ModelInfo {
    pub model_name: String,
    pub guid: String,
    pub description: Option<String>,
    pub generation_tool: String,
    pub number_of_event_indicators: u32,
    pub default_start_time: Option<f64>,
    pub default_stop_time: Option<f64>,
    pub default_step_size: Option<f64>,
}

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn sanitize_model_id(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() {
        return "arc_model".to_owned();
    }
    if out.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        out.insert(0, '_');
    }
    out
}

fn write_fmi2_var(out: &mut String, vr: usize, var: &VarSpec) -> Result<(), BltError> {
    write!(
        out,
        "    <ScalarVariable name=\"{}\" valueReference=\"{vr}\" causality=\"{}\" variability=\"{}\"",
        escape_xml(&var.name),
        var.causality.fmi_str(),
        var.variability.fmi_str()
    )?;
    if let Some(d) = &var.description {
        write!(out, " description=\"{}\"", escape_xml(d))?;
    }
    if var.start.is_some()
        && matches!(var.causality, Causality::Local | Causality::Output)
        && matches!(
            var.variability,
            Variability::Continuous | Variability::Discrete
        )
    {
        write!(out, " initial=\"approx\"")?;
    }
    write!(out, ">\n      <Real")?;
    if let Some(u) = &var.unit
        && !u.is_empty()
    {
        write!(out, " unit=\"{}\"", escape_xml(u))?;
    }
    if let Some(s) = var.start {
        if !s.is_finite() {
            return Err(BltError::Validation(format!(
                "var '{}' start not finite",
                var.name
            )));
        }
        write!(out, " start=\"{s}\"")?;
    }
    writeln!(out, "/>\n    </ScalarVariable>")?;
    Ok(())
}

pub fn export_fmi2_xml(system: &EqSystem, info: &Fmi2ModelInfo) -> Result<String, BltError> {
    if info.model_name.trim().is_empty() || info.guid.trim().is_empty() {
        return Err(BltError::Validation(
            "model_name and guid required".to_owned(),
        ));
    }
    let mid = sanitize_model_id(&info.model_name);
    let mut out = String::with_capacity(512 + system.vars.len() * 140);
    write!(
        out,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<fmiModelDescription fmiVersion=\"2.0\" modelName=\"{}\" guid=\"{}\" generationTool=\"{}\" variableNamingConvention=\"structured\" numberOfEventIndicators=\"{}\"",
        escape_xml(&info.model_name),
        escape_xml(&info.guid),
        escape_xml(&info.generation_tool),
        info.number_of_event_indicators
    )?;
    if let Some(d) = &info.description {
        write!(out, " description=\"{}\"", escape_xml(d))?;
    }
    writeln!(
        out,
        ">\n  <CoSimulation modelIdentifier=\"{mid}\" canHandleVariableCommunicationStepSize=\"true\"/>"
    )?;
    let mut units = Vec::new();
    for var in &system.vars {
        if let Some(u) = &var.unit
            && !u.is_empty()
            && !units.iter().any(|x: &String| x == u)
        {
            units.push(u.clone());
        }
    }
    if !units.is_empty() {
        writeln!(out, "  <UnitDefinitions>")?;
        for u in units {
            writeln!(out, "    <Unit name=\"{}\"/>", escape_xml(&u))?;
        }
        writeln!(out, "  </UnitDefinitions>")?;
    }
    if info.default_start_time.is_some()
        || info.default_stop_time.is_some()
        || info.default_step_size.is_some()
    {
        write!(out, "  <DefaultExperiment")?;
        if let Some(t) = info.default_start_time {
            write!(out, " startTime=\"{t}\"")?;
        }
        if let Some(t) = info.default_stop_time {
            write!(out, " stopTime=\"{t}\"")?;
        }
        if let Some(t) = info.default_step_size {
            write!(out, " stepSize=\"{t}\"")?;
        }
        writeln!(out, "/>")?;
    }
    writeln!(out, "  <ModelVariables>")?;
    let mut outputs = Vec::new();
    for (i, var) in system.vars.iter().enumerate() {
        write_fmi2_var(&mut out, i, var)?;
        if var.causality == Causality::Output {
            outputs.push(i + 1);
        }
    }
    writeln!(out, "  </ModelVariables>\n  <ModelStructure>")?;
    if !outputs.is_empty() {
        writeln!(out, "    <Outputs>")?;
        for i1 in outputs {
            writeln!(out, "      <Unknown index=\"{i1}\"/>")?;
        }
        writeln!(out, "    </Outputs>")?;
    }
    writeln!(out, "  </ModelStructure>\n</fmiModelDescription>")?;
    Ok(out)
}

#[cfg(test)]
#[path = "blt.test.rs"]
mod tests;
