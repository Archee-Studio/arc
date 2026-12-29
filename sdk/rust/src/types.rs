use std::collections::BTreeMap;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckOutput {
    pub seal_id: String,
    pub body_id: String,
    pub parts: usize,
    pub ports: usize,
    pub air_bytes: usize,
    pub lint_warnings: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalOutput {
    pub topo_id: String,
    pub part_name: String,
    pub fields: BTreeMap<String, String>,
    pub invariants_passed: usize,
    pub invariants_total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FmtOutput {
    pub formatted: String,
    pub changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintFindingOutput {
    pub rule_code: String,
    pub severity: String,
    pub message: String,
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintOutput {
    pub ok: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub findings: Vec<LintFindingOutput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapOutput {
    pub module_docs: Vec<String>,
    pub parts: Vec<String>,
    pub ports: Vec<String>,
    pub assumptions: Vec<String>,
    pub norm_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewriteOutput {
    pub rewritten: String,
    pub edit_count: usize,
    pub old_green_hash: u64,
    pub new_green_hash: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormRefOutput {
    pub body: String,
    pub code: String,
    pub edition: Option<String>,
    pub clause: Option<String>,
    pub canonical_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmittedArtifact {
    pub view: String,
    pub path: String,
    pub bytes_len: usize,
    pub blake3_hex: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmitOutput {
    pub world_digest: String,
    pub artifacts: Vec<EmittedArtifact>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkOutput {
    pub world_digest: String,
    pub package_count: usize,
    pub port_count: usize,
    pub conservation_net_count: usize,
    pub hot_bytes_read: usize,
    pub total_input_bytes: usize,
}
