use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::mid::air::{GrantSet, SemVer};

use crate::front::resolve::error::PkgError;
use crate::front::resolve::manifest::{DepSource, PackageManifest, WorkspaceManifest};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedPackage {
    pub manifest: PackageManifest,
    pub source: DepSource,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedGraph {
    pub packages: Vec<ResolvedPackage>,
    pub topo_order: Vec<String>,
}

impl ResolvedGraph {
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&ResolvedPackage> {
        self.packages.iter().find(|p| p.manifest.name == name)
    }
}

#[derive(Clone)]
struct Constraint<'a> {
    required_by: &'a str,
    source: &'a DepSource,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VisitState {
    Visiting,
    Visited,
}

pub fn resolve_graph(
    workspace: &WorkspaceManifest,
    manifests: &[PackageManifest],
) -> Result<ResolvedGraph, PkgError> {
    if workspace.members.is_empty() {
        return Err(PkgError::EmptyWorkspace);
    }

    let mut members = Vec::with_capacity(workspace.members.len());
    let mut member_set = BTreeSet::new();
    for member in &workspace.members {
        if !member_set.insert(member.as_str()) {
            return Err(PkgError::DuplicateMember {
                package: member.clone(),
            });
        }
        members.push(member.as_str());
    }
    members.sort_unstable();

    let catalog = build_catalog(manifests)?;

    let mut selected: BTreeMap<&str, usize> = BTreeMap::new();
    let mut sources: BTreeMap<&str, DepSource> = BTreeMap::new();

    for &member in &members {
        let versions = catalog
            .get(member)
            .ok_or_else(|| PkgError::MissingPackage {
                package: member.to_owned(),
                required_by: None,
            })?;
        let idx = match versions.as_slice() {
            [only] => *only,
            multiple => {
                return Err(PkgError::AmbiguousMember {
                    package: member.to_owned(),
                    count: multiple.len(),
                });
            }
        };
        let _prev_sel = selected.insert(member, idx);
        let _prev_src = sources.insert(member, DepSource::WorkspacePath(member.to_owned()));
    }

    loop {
        let mut reachable: BTreeSet<&str> = BTreeSet::new();
        let mut constraints: BTreeMap<&str, Vec<Constraint<'_>>> = BTreeMap::new();
        let mut queue: VecDeque<&str> = members.iter().copied().collect();

        while let Some(pkg_name) = queue.pop_front() {
            if !reachable.insert(pkg_name) {
                continue;
            }
            let manifest_idx = selected
                .get(pkg_name)
                .copied()
                .ok_or_else(|| PkgError::MissingPackage {
                    package: pkg_name.to_owned(),
                    required_by: None,
                })?;
            let manifest = manifests.get(manifest_idx).ok_or_else(|| {
                PkgError::MissingPackage {
                    package: pkg_name.to_owned(),
                    required_by: None,
                }
            })?;
            for dep in &manifest.deps {
                constraints
                    .entry(dep.name.as_str())
                    .or_default()
                    .push(Constraint {
                        required_by: manifest.name.as_str(),
                        source: &dep.source,
                    });
                if selected.contains_key(dep.name.as_str()) && !reachable.contains(dep.name.as_str())
                {
                    queue.push_back(dep.name.as_str());
                }
            }
        }

        let mut changed = false;
        for (dep_name, req_list) in &constraints {
            let versions = catalog
                .get(dep_name)
                .ok_or_else(|| PkgError::MissingPackage {
                    package: (*dep_name).to_owned(),
                    required_by: req_list.first().map(|c| c.required_by.to_owned()),
                })?;

            let chosen_source = select_source(dep_name, req_list, &member_set)?;
            let is_truth = versions
                .iter()
                .any(|idx| manifests.get(*idx).is_some_and(|m| m.is_standard_truth));

            let mut chosen_idx =
                choose_mvs_version(dep_name, versions, manifests, req_list, is_truth)?;

            if !member_set.contains(dep_name) {
                if let Some(prev) = selected.get(dep_name).copied()
                    && let Some(prev_manifest) = manifests.get(prev)
                    && let Some(chosen_manifest) = manifests.get(chosen_idx)
                    && prev_manifest.version > chosen_manifest.version
                    && req_list.iter().all(|c| match c.source {
                        DepSource::Registry { version_req } => {
                            prev_manifest.version.compatible_with(*version_req)
                        }
                        DepSource::WorkspacePath(_) | DepSource::Git { .. } => true,
                    })
                {
                    chosen_idx = prev;
                }
                match selected.get(dep_name).copied() {
                    Some(prev) if prev == chosen_idx => {}
                    _ => {
                        let _p = selected.insert(dep_name, chosen_idx);
                        changed = true;
                    }
                }
                let _s = sources.insert(dep_name, chosen_source);
            }
        }

        if !changed {
            let topo_refs = detect_cycles_and_topo(&members, &selected, manifests)?;

            let mut sorted_names = topo_refs.clone();
            sorted_names.sort_unstable();

            let mut packages = Vec::with_capacity(sorted_names.len());
            for name in sorted_names {
                let idx = selected.get(name).copied().ok_or_else(|| {
                    PkgError::MissingPackage {
                        package: name.to_owned(),
                        required_by: None,
                    }
                })?;
                let manifest = manifests.get(idx).ok_or_else(|| PkgError::MissingPackage {
                    package: name.to_owned(),
                    required_by: None,
                })?;
                enforce_grants(workspace, manifest)?;
                let source = sources
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| DepSource::WorkspacePath(name.to_owned()));
                packages.push(ResolvedPackage {
                    manifest: manifest.clone(),
                    source,
                });
            }

            let topo_order = topo_refs.into_iter().map(str::to_owned).collect();
            return Ok(ResolvedGraph {
                packages,
                topo_order,
            });
        }
    }
}

fn build_catalog(manifests: &[PackageManifest]) -> Result<BTreeMap<&str, Vec<usize>>, PkgError> {
    let mut catalog: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (idx, manifest) in manifests.iter().enumerate() {
        let bucket = catalog.entry(manifest.name.as_str()).or_default();
        for existing_idx in bucket.iter() {
            if let Some(existing) = manifests.get(*existing_idx)
                && existing.version == manifest.version
            {
                return Err(PkgError::DuplicateManifest {
                    package: manifest.name.clone(),
                    version: manifest.version,
                });
            }
        }
        bucket.push(idx);
    }

    for indices in catalog.values_mut() {
        indices.sort_by(|a, b| {
            let va = manifests.get(*a).map(|m| m.version);
            let vb = manifests.get(*b).map(|m| m.version);
            va.cmp(&vb)
        });
    }
    Ok(catalog)
}

fn select_source(
    package: &str,
    constraints: &[Constraint<'_>],
    members: &BTreeSet<&str>,
) -> Result<DepSource, PkgError> {
    if members.contains(package) {
        return Ok(DepSource::WorkspacePath(package.to_owned()));
    }
    let mut git_source: Option<&DepSource> = None;
    let mut ws_source: Option<&DepSource> = None;
    let mut max_reg: Option<SemVer> = None;

    for c in constraints {
        match c.source {
            DepSource::Git { .. } => {
                if let Some(prev) = git_source
                    && prev != c.source
                {
                    return Err(PkgError::ConflictingSource {
                        package: package.to_owned(),
                        first: prev.encode_canonical(),
                        second: c.source.encode_canonical(),
                    });
                }
                git_source = Some(c.source);
            }
            DepSource::WorkspacePath(_) => {
                if let Some(prev) = ws_source
                    && prev != c.source
                {
                    return Err(PkgError::ConflictingSource {
                        package: package.to_owned(),
                        first: prev.encode_canonical(),
                        second: c.source.encode_canonical(),
                    });
                }
                ws_source = Some(c.source);
            }
            DepSource::Registry { version_req } => {
                max_reg = Some(match max_reg {
                    Some(prev) if prev >= *version_req => prev,
                    _ => *version_req,
                });
            }
        }
    }

    if let Some(src) = git_source {
        if let Some(ws) = ws_source {
            return Err(PkgError::ConflictingSource {
                package: package.to_owned(),
                first: ws.encode_canonical(),
                second: src.encode_canonical(),
            });
        }
        return Ok(src.clone());
    }
    if let Some(src) = ws_source {
        return Ok(src.clone());
    }
    match max_reg {
        Some(version_req) => Ok(DepSource::Registry { version_req }),
        None => Ok(DepSource::WorkspacePath(package.to_owned())),
    }
}

fn check_registry_pair(
    package: &str,
    is_truth: bool,
    required_by: &str,
    a: SemVer,
    b: SemVer,
) -> Result<(), PkgError> {
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    if is_truth && lo.major != hi.major {
        return Err(PkgError::StandardTruthConflict {
            package: package.to_owned(),
            first: lo,
            second: hi,
        });
    }
    if !lo.compatible_with(hi) && !hi.compatible_with(lo) {
        return Err(PkgError::IncompatibleVersion {
            package: package.to_owned(),
            required_by: required_by.to_owned(),
            first: lo,
            second: hi,
        });
    }
    Ok(())
}

fn choose_mvs_version(
    package: &str,
    versions: &[usize],
    manifests: &[PackageManifest],
    constraints: &[Constraint<'_>],
    is_truth: bool,
) -> Result<usize, PkgError> {
    let mut reg_reqs = Vec::new();
    for c in constraints {
        if let DepSource::Registry { version_req } = *c.source {
            reg_reqs.push((c.required_by, version_req));
        }
    }

    if reg_reqs.is_empty() {
        return versions
            .first()
            .copied()
            .ok_or_else(|| PkgError::MissingPackage {
                package: package.to_owned(),
                required_by: constraints.first().map(|c| c.required_by.to_owned()),
            });
    }

    reg_reqs.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(b.0)));

    if let Some((first_parent, first_ver)) = reg_reqs.first().copied() {
        for &(_, other_ver) in reg_reqs.iter().skip(1) {
            check_registry_pair(package, is_truth, first_parent, first_ver, other_ver)?;
        }
    }

    for idx in versions {
        let Some(candidate) = manifests.get(*idx) else {
            continue;
        };
        if reg_reqs
            .iter()
            .all(|(_, req)| candidate.version.compatible_with(*req))
        {
            return Ok(*idx);
        }
    }

    let (required_by, required) = reg_reqs
        .first()
        .copied()
        .unwrap_or(("", SemVer::new(0, 0, 0)));
    if is_truth
        && let Some(first_idx) = versions.first()
        && let Some(first_cand) = manifests.get(*first_idx)
        && first_cand.version.major != required.major
    {
        let (lo, hi) = if first_cand.version <= required {
            (first_cand.version, required)
        } else {
            (required, first_cand.version)
        };
        return Err(PkgError::StandardTruthConflict {
            package: package.to_owned(),
            first: lo,
            second: hi,
        });
    }

    Err(PkgError::NoCompatibleVersion {
        package: package.to_owned(),
        required_by: required_by.to_owned(),
        required,
    })
}

fn detect_cycles_and_topo<'a>(
    members: &[&'a str],
    selected: &BTreeMap<&'a str, usize>,
    manifests: &'a [PackageManifest],
) -> Result<Vec<&'a str>, PkgError> {
    let mut state: BTreeMap<&'a str, VisitState> = BTreeMap::new();
    let mut stack: Vec<&'a str> = Vec::new();
    let mut topo: Vec<&'a str> = Vec::new();

    for &member in members {
        if !state.contains_key(member) {
            visit_dfs(member, selected, manifests, &mut state, &mut stack, &mut topo)?;
        }
    }
    Ok(topo)
}

fn visit_dfs<'a>(
    name: &'a str,
    selected: &BTreeMap<&'a str, usize>,
    manifests: &'a [PackageManifest],
    state: &mut BTreeMap<&'a str, VisitState>,
    stack: &mut Vec<&'a str>,
    topo: &mut Vec<&'a str>,
) -> Result<(), PkgError> {
    let _prev = state.insert(name, VisitState::Visiting);
    stack.push(name);

    let idx = selected.get(name).copied().ok_or_else(|| PkgError::MissingPackage {
        package: name.to_owned(),
        required_by: None,
    })?;
    let manifest = manifests.get(idx).ok_or_else(|| PkgError::MissingPackage {
        package: name.to_owned(),
        required_by: None,
    })?;

    let mut dep_names: Vec<&str> = manifest.deps.iter().map(|d| d.name.as_str()).collect();
    dep_names.sort_unstable();

    for dep_name in dep_names {
        match state.get(dep_name).copied() {
            Some(VisitState::Visiting) => {
                if let Some(pos) = stack.iter().position(|n| *n == dep_name) {
                    let mut cycle: Vec<String> = stack
                        .get(pos..)
                        .map(|slice| slice.iter().copied().map(str::to_owned).collect())
                        .unwrap_or_default();
                    cycle.push(dep_name.to_owned());
                    return Err(PkgError::DependencyCycle { cycle });
                }
            }
            Some(VisitState::Visited) => {}
            None => {
                visit_dfs(dep_name, selected, manifests, state, stack, topo)?;
            }
        }
    }

    if stack.pop().is_none() {
        return Err(PkgError::MissingPackage {
            package: name.to_owned(),
            required_by: None,
        });
    }
    let _done = state.insert(name, VisitState::Visited);
    topo.push(name);
    Ok(())
}

fn enforce_grants(workspace: &WorkspaceManifest, manifest: &PackageManifest) -> Result<(), PkgError> {
    if manifest.grants.has_unknown_bits() {
        return Err(PkgError::UnknownGrantBits {
            package: manifest.name.clone(),
            bits: manifest.grants.0,
        });
    }
    let approved = workspace
        .approved_grants
        .get(&manifest.name)
        .copied()
        .unwrap_or(GrantSet::NONE);
    let missing = manifest.grants.missing_from(approved);
    if !missing.is_empty() {
        return Err(PkgError::UnapprovedGrant {
            package: manifest.name.clone(),
            missing,
        });
    }
    Ok(())
}
