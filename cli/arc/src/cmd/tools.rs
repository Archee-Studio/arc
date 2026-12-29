use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, BufRead, Write as _};

use arc_compiler::air::SemVer;
use arc_compiler::session::{DiskStore, HostConfig, ObjectStore, StoreKey, default_cache_root, workspace_key_hex};
use crate::lsp::LspServer;
use crate::mcp::McpServer;
use arc_compiler::resolve::{
    DepSource, PackageManifest, WorkspaceManifest, build_lock, decode_lock, encode_lock,
    resolve_graph, verify_lock,
};
use arc_compiler::syntax::{Expr, ItemKind, parse};
use arc_sys::fs::Fs;

use crate::args::GlobalOpts;
use crate::error::DriveError;
use crate::files::{collect_arcl_files, is_manifest_file, join_path, pkg_name_from_path, read_utf8};
use crate::cmd::skill::{cmd_skill, skill_page};
use crate::guide::guide_topic;
use crate::render::{CliOutput, OutputFormat, json_escape};

type ScannedWorkspace = (WorkspaceManifest, Vec<PackageManifest>, BTreeMap<String, String>);

fn scan_pkg_manifests(fs: &dyn Fs, root: &str) -> Result<ScannedWorkspace, DriveError> {
    let files = collect_arcl_files(fs, &[root.to_owned()])?;
    let mut manifests = Vec::new();
    let mut pkg_roots = BTreeMap::new();
    let mut members = Vec::new();

    for file in files {
        if is_manifest_file(&file, "package.arcl") {
            let dir = match file.rsplit_once('/') {
                Some(("", _)) => "/",
                Some((d, _)) => d,
                None => ".",
            };
            let pkg_name = pkg_name_from_path(dir);
            let source = read_utf8(fs, &file)?;
            let parsed = parse(&source);
            let mut name = pkg_name.clone();
            let mut ver = SemVer::new(0, 1, 0);
            let mut dep_names = Vec::new();
            for item in &parsed.file.items {
                if let ItemKind::Package(m) = &item.kind {
                    for field in &m.fields {
                        match (field.key.as_str(), &field.value) {
                            ("name", Expr::Str { value, .. }) if !value.is_empty() => {
                                name.clone_from(value);
                            }
                            ("version", Expr::Str { value, .. }) => {
                                if let Some(v) = parse_semver_str(value) {
                                    ver = v;
                                }
                            }
                            ("deps", Expr::List { items, .. }) => {
                                for it in items {
                                    if let Expr::Str { value, .. } = it
                                        && !value.is_empty()
                                    {
                                        dep_names.push(value.clone());
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            let deps = dep_names
                .into_iter()
                .map(|d| arc_compiler::resolve::DepSpec {
                    source: DepSource::WorkspacePath(d.clone()),
                    name: d,
                })
                .collect();
            members.push(name.clone());
            let _prev = pkg_roots.insert(name.clone(), dir.to_owned());
            manifests.push(PackageManifest {
                name,
                version: ver,
                deps,
                grants: arc_compiler::air::GrantSet::NONE,
                is_standard_truth: false,
            });
        }
    }

    members.sort();
    members.dedup();
    Ok((
        WorkspaceManifest {
            members,
            approved_grants: BTreeMap::new(),
        },
        manifests,
        pkg_roots,
    ))
}

fn parse_semver_str(raw: &str) -> Option<SemVer> {
    let mut parts = raw.split('.');
    let maj = parts.next()?.parse::<u32>().ok()?;
    let min = parts.next()?.parse::<u32>().ok()?;
    let pat = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer::new(maj, min, pat))
}

pub fn cmd_pkg(
    fs: &mut dyn Fs,
    action: &str,
    target: Option<&str>,
    path: Option<&str>,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    if !matches!(action, "info" | "why" | "lock") {
        return Err(DriveError::Usage(format!(
            "unknown `pkg` subcommand `{action}` (expected lock|why|info)"
        )));
    }
    if action == "why" && target.is_none() {
        return Err(DriveError::Usage("`arc pkg why` requires a package name".to_owned()));
    }
    let root = path.unwrap_or(".");
    let (ws, manifests, pkg_roots) = scan_pkg_manifests(fs, root)?;
    match action {
        "info" => {
            if global.format == OutputFormat::Json {
                let items: Vec<String> = manifests
                    .iter()
                    .map(|m| {
                        format!(
                            "{{\"name\":{},\"version\":{},\"deps\":{}}}",
                            json_escape(&m.name),
                            json_escape(&m.version.to_string()),
                            m.deps.len()
                        )
                    })
                    .collect();
                return Ok(CliOutput::ok(format!(
                    "{{\"ok\":true,\"packages\":[{}]}}\n",
                    items.join(",")
                )));
            }
            let mut out = format!("packages in `{root}`: {}\n", manifests.len());
            for m in manifests {
                let _w = writeln!(&mut out, "  {} {} ({} deps)", m.name, m.version, m.deps.len());
            }
            Ok(CliOutput::ok(out))
        }
        "why" => {
            let needle = target.ok_or_else(|| DriveError::Usage("`arc pkg why` requires a package name".to_owned()))?;
            let mut users = Vec::new();
            for m in &manifests {
                if m.deps.iter().any(|d| d.name == needle) {
                    users.push(m.name.clone());
                }
            }
            if global.format == OutputFormat::Json {
                let list: Vec<String> = users.iter().map(|u| json_escape(u)).collect();
                return Ok(CliOutput::ok(format!(
                    "{{\"ok\":true,\"target\":{},\"required_by\":[{}]}}\n",
                    json_escape(needle),
                    list.join(",")
                )));
            }
            let mut out = format!("why `{needle}`:\n");
            if users.is_empty() {
                out.push_str("  (no workspace package declares this dependency)\n");
            } else {
                for u in users {
                    let _w = writeln!(&mut out, "  {u} -> {needle}");
                }
            }
            Ok(CliOutput::ok(out))
        }
        "lock" => {
            let filtered: Vec<PackageManifest> = manifests
                .into_iter()
                .map(|mut m| {
                    m.deps.retain(|d| pkg_roots.contains_key(&d.name));
                    m
                })
                .collect();
            let resolved = resolve_graph(&ws, &filtered)?;
            let lock = build_lock(&resolved, fs, &pkg_roots)?;
            let lock_path = join_path(root, "arc.lock");
            if global.locked || global.frozen {
                let existing = read_utf8(fs, &lock_path)?;
                let decoded = decode_lock(&existing)?;
                verify_lock(&decoded, fs, &pkg_roots)?;
            } else {
                let encoded = encode_lock(&lock);
                fs.write_atomic(&lock_path, encoded.as_bytes())?;
            }
            let digest_hex = lock.lock_digest.to_string();
            if global.format == OutputFormat::Json {
                return Ok(CliOutput::ok(format!(
                    "{{\"ok\":true,\"lock\":{},\"packages\":{},\"digest\":{}}}\n",
                    json_escape(&lock_path),
                    lock.packages.len(),
                    json_escape(&digest_hex)
                )));
            }
            Ok(CliOutput::ok(format!(
                "locked {} package(s) -> {lock_path} (digest {digest_hex})\n",
                lock.packages.len()
            )))
        }
        other => Err(DriveError::Usage(format!("unknown `pkg` subcommand `{other}` (expected lock|why|info)"))),
    }
}

pub fn cmd_cache(
    action: &str,
    max_gb: Option<f64>,
    dry_run: bool,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    if !matches!(action, "stat" | "prune") {
        return Err(DriveError::Usage(format!(
            "unknown `cache` subcommand `{action}` (expected stat|prune)"
        )));
    }
    if action == "prune" {
        let gb = max_gb.unwrap_or(10.0);
        if !gb.is_finite() || gb < 0.0 {
            return Err(DriveError::Usage("--max-gb must be finite and >= 0".to_owned()));
        }
    }
    let cfg = HostConfig::for_workspace(".")?;
    let ws_hex = workspace_key_hex(&cfg.workspace_root);
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_owned());
    let cache_root = default_cache_root(&home, &cfg.workspace_root);
    let key = StoreKey::hash_bytes(ws_hex.as_bytes());
    let mut store = DiskStore::for_workspace(&key)?;
    let total_bytes = store.total_bytes()?;

    match action {
        "stat" => {
            if global.format == OutputFormat::Json {
                return Ok(CliOutput::ok(format!(
                    "{{\"ok\":true,\"root\":{},\"bytes\":{total_bytes}}}\n",
                    json_escape(&cache_root)
                )));
            }
            Ok(CliOutput::ok(format!(
                "cache root: {cache_root}\nworkspace bytes: {total_bytes}\n"
            )))
        }
        "prune" => {
            let gb = max_gb.unwrap_or(10.0);
            if !gb.is_finite() || gb < 0.0 {
                return Err(DriveError::Usage("--max-gb must be finite and >= 0".to_owned()));
            }
            let budget_bytes = u64_from_gb(gb);
            if dry_run {
                let reclaim = total_bytes.saturating_sub(budget_bytes);
                if global.format == OutputFormat::Json {
                    return Ok(CliOutput::ok(format!(
                        "{{\"ok\":true,\"dry_run\":true,\"budget_bytes\":{budget_bytes},\"would_evict_bytes\":{reclaim}}}\n"
                    )));
                }
                return Ok(CliOutput::ok(format!(
                    "dry-run prune: budget={budget_bytes} bytes, current={total_bytes} bytes, would evict={reclaim} bytes\n"
                )));
            }
            let report = store.prune_to_budget(budget_bytes)?;
            if global.format == OutputFormat::Json {
                return Ok(CliOutput::ok(format!(
                    "{{\"ok\":true,\"evicted_entries\":{},\"evicted_bytes\":{},\"remaining_bytes\":{}}}\n",
                    report.evicted_entries, report.evicted_bytes, report.remaining_bytes
                )));
            }
            Ok(CliOutput::ok(format!(
                "pruned {} entry/entries ({} bytes), remaining={} bytes\n",
                report.evicted_entries, report.evicted_bytes, report.remaining_bytes
            )))
        }
        other => Err(DriveError::Usage(format!("unknown `cache` subcommand `{other}` (expected stat|prune)"))),
    }
}

fn u64_from_gb(gb: f64) -> u64 {
    let bytes = (gb * 1_073_741_824.0).clamp(0.0, 1.0e15);
    let rounded = format!("{bytes:.0}");
    rounded.parse::<u64>().unwrap_or(10_737_418_240)
}

pub fn cmd_lsp() -> Result<CliOutput, DriveError> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    let root = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let mut server = LspServer::new(root);
    server
        .serve(&mut reader, &mut writer)
        .map_err(|err| DriveError::Io(format!("lsp stdio error: {err}")))?;
    Ok(CliOutput::ok(String::new()))
}

pub fn cmd_mcp() -> Result<CliOutput, DriveError> {
    let server = McpServer::with_builtins()
        .map_err(|err| DriveError::Io(format!("mcp init error: {err}")))?;
    let mut writer = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line.map_err(|err| DriveError::Io(format!("mcp read error: {err}")))?;
        let Some(reply) = Some(line.trim()).filter(|raw| !raw.is_empty()).and_then(|raw| server.handle_json(raw)) else {
            continue;
        };
        writeln!(writer, "{reply}")
            .and_then(|()| writer.flush())
            .map_err(|err| DriveError::Io(format!("mcp write error: {err}")))?;
    }
    Ok(CliOutput::ok(String::new()))
}

pub fn cmd_guide(topic: Option<&str>, global: &GlobalOpts) -> Result<CliOutput, DriveError> {
    let text = match guide_topic(topic) {
        Ok(text) => text,
        Err(err) if skill_page(topic).is_none() => return Err(err),
        Err(_) => return cmd_skill(topic, global),
    };
    if global.format == OutputFormat::Json {
        Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"topic\":{},\"text\":{}}}\n",
            json_escape(topic.unwrap_or("list")),
            json_escape(text)
        )))
    } else {
        Ok(CliOutput::ok(text.to_owned()))
    }
}
