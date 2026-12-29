use crate::air::PortDomain;

use crate::emit::format::{format_canonical_f64, format_dims};
use crate::emit::types::{Compiled, PackageSummary};
use arc_sys::format::{Carries, File, Format, Made, Work, unmarked};

fn domain_name(domain: PortDomain) -> &'static str {
    match domain {
        PortDomain::Mechanical => "Mechanical",
        PortDomain::Fluid => "Fluid",
        PortDomain::Thermal => "Thermal",
        PortDomain::Electrical => "Electrical",
        PortDomain::Signal => "Signal",
    }
}

fn render_dossier_md(input: &Compiled) -> String {
    let mut out = String::with_capacity(2048);
    out.push_str(&format!("# Engineering Dossier: {}\n\n", input.design_name));
    out.push_str("- Format: `arc.dossier.0.1.0`\n");
    out.push_str(&format!("- World Digest: `{}`\n", input.linked.world_digest));
    out.push_str(&format!("- Packages: `{}`\n", input.linked.metrics.packages));
    out.push_str(&format!(
        "- Conservation Nets: `{}`\n\n",
        input.linked.metrics.conservation_nets
    ));

    let mut pkgs: Vec<&PackageSummary> = input.packages.iter().collect();
    pkgs.sort_by(|a, b| a.name.cmp(&b.name));
    out.push_str("## Packages\n\n");
    if pkgs.is_empty() {
        out.push_str("_No package metadata supplied._\n\n");
    } else {
        out.push_str("| Package | Version | Seal ID | Body ID |\n");
        out.push_str("| --- | --- | --- | --- |\n");
        for pkg in pkgs {
            out.push_str(&format!(
                "| `{}` | `{}` | `{}` | `{}` |\n",
                pkg.name, pkg.version, pkg.seal_id, pkg.body_id
            ));
        }
        out.push('\n');
    }

    out.push_str("## Conservation Nets\n\n");
    if input.linked.conservation_nets.is_empty() {
        out.push_str("_No conservation nets._\n\n");
    } else {
        out.push_str("| Net | Domain | Effort Dims | Flow Dims | Endpoints | Tolerance |\n");
        out.push_str("| --- | --- | --- | --- | --- | --- |\n");
        for net in &input.linked.conservation_nets {
            let mut endpoints = Vec::with_capacity(net.endpoints.len());
            for ep in &net.endpoints {
                endpoints.push(format!("{}.{}", ep.package, ep.port));
            }
            let tol_status = if net.tolerance_constraints.is_empty() {
                "unspecified"
            } else if net.tolerance_constraints.iter().all(|tc| tc.overlaps) {
                "overlap"
            } else {
                "disjoint"
            };
            out.push_str(&format!(
                "| `{}` | {} | `{}` | `{}` | `{}` | {} |\n",
                net.net_id,
                domain_name(net.domain),
                format_dims(net.effort_dims),
                format_dims(net.flow_dims),
                endpoints.join(", "),
                tol_status
            ));
        }
        out.push('\n');
    }

    out.push_str("## Resolved Layers\n\n");
    if input.linked.resolved_layers.is_empty() {
        out.push_str("_No resolved layers._\n\n");
    } else {
        out.push_str("| Service | Layer | Source | Digest |\n");
        out.push_str("| --- | --- | --- | --- |\n");
        for layer in &input.linked.resolved_layers {
            let src = layer.source_package.as_deref().unwrap_or("workspace");
            out.push_str(&format!(
                "| `{}` | `{}` | `{}` | `{}` |\n",
                layer.service, layer.layer, src, layer.digest
            ));
        }
        out.push('\n');
    }

    let m = &input.linked.metrics;
    out.push_str("## ICF Deduplication\n\n");
    out.push_str(&format!(
        "- Total Body Instances: `{}`\n",
        m.total_body_instances
    ));
    out.push_str(&format!(
        "- Unique Folded Bodies: `{}`\n",
        m.unique_folded_bodies
    ));
    out.push_str(&format!(
        "- Folded Duplicates Saved: `{}`\n",
        m.folded_duplicates
    ));
    out.push_str("\n## Parts\n\n");
    if input.parts.is_empty() {
        let why = input.missing.as_deref().unwrap_or("the design has no solid part");
        out.push_str(&format!("_No parts list: {why}._\n"));
    } else {
        out.push_str("| No | Name | Qty | Material |\n");
        out.push_str("| --- | --- | --- | --- |\n");
        for line in &input.parts {
            out.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                line.number, line.name, line.qty, line.material
            ));
        }
    }
    out.push('\n');

    out.push_str("## Solved Values\n\n");
    if input.solved_params.is_empty() {
        out.push_str("_No solved parameters._\n");
    } else {
        let mut params: Vec<_> = input.solved_params.iter().collect();
        params.sort_by(|a, b| a.name.cmp(&b.name));
        out.push_str("| Name | Value | Unit | Dims |\n");
        out.push_str("| --- | --- | --- | --- |\n");
        for p in params {
            out.push_str(&format!(
                "| `{}` | `{}` | `{}` | `{}` |\n",
                p.name,
                format_canonical_f64(p.value),
                p.unit,
                format_dims(p.dims)
            ));
        }
    }

    out
}

fn write(work: &Work<'_>) -> Result<Made, String> {
    let input = work.shelf.need::<Compiled>()?;
    Ok(File::new("doc/dossier.md", render_dossier_md(&input)).into())
}

pub(crate) const FORMAT: Format = Format {
    name: "dossier",
    endings: &["md"],
    settings: &[],
    carries: Carries::Table,
    without: "shapes",
    known: unmarked,
    write: Some(write),
    read: None,
};
