use std::collections::BTreeMap;

use crate::mid::air::{GrantSet, SemVer};

use crate::front::resolve::error::PkgError;
use crate::front::resolve::manifest::{DepSource, DepSpec, PackageManifest, WorkspaceManifest};
use crate::front::resolve::resolver::resolve_graph;

pub(crate) fn dep_ws(name: &str, path: &str) -> DepSpec {
    DepSpec {
        name: name.to_owned(),
        source: DepSource::WorkspacePath(path.to_owned()),
    }
}

pub(crate) fn dep_reg(name: &str, major: u32, minor: u32, patch: u32) -> DepSpec {
    DepSpec {
        name: name.to_owned(),
        source: DepSource::Registry {
            version_req: SemVer::new(major, minor, patch),
        },
    }
}

fn dep_git(name: &str, url: &str, rev: &str) -> DepSpec {
    DepSpec {
        name: name.to_owned(),
        source: DepSource::Git {
            url: url.to_owned(),
            rev: rev.to_owned(),
        },
    }
}

pub(crate) fn ok_or_record<T, E: std::fmt::Display>(res: Result<T, E>) -> Option<T> {
    match res {
        Ok(value) => Some(value),
        Err(err) => {
            assert_eq!(err.to_string(), "");
            None
        }
    }
}

pub(crate) fn propulsion_workspace() -> WorkspaceManifest {
    let mut approved_grants = BTreeMap::new();
    let _g1 = approved_grants.insert(String::from("pkg/cadaver"), GrantSet::NATIVE_FFI);
    let _g2 = approved_grants.insert(String::from("pkg/gpu_field"), GrantSet::GPU_COMPUTE);
    WorkspaceManifest {
        members: vec![
            String::from("propulsion"),
            String::from("turbopump"),
            String::from("avionics"),
        ],
        approved_grants,
    }
}

pub(crate) fn propulsion_manifests() -> Vec<PackageManifest> {
    vec![
        PackageManifest {
            name: String::from("propulsion"),
            version: SemVer::new(0, 1, 0),
            deps: vec![
                dep_ws("turbopump", "apps/turbopump"),
                dep_ws("avionics", "apps/avionics"),
                dep_reg("pkg/iso", 1, 1, 0),
            ],
            grants: GrantSet::NONE,
            is_standard_truth: false,
        },
        PackageManifest {
            name: String::from("turbopump"),
            version: SemVer::new(0, 1, 0),
            deps: vec![
                dep_reg("pkg/iso", 1, 2, 0),
                dep_reg("pkg/tcvn", 0, 1, 0),
                dep_ws("pkg/cadaver", "pkg/cadaver"),
            ],
            grants: GrantSet::NONE,
            is_standard_truth: false,
        },
        PackageManifest {
            name: String::from("avionics"),
            version: SemVer::new(0, 1, 0),
            deps: vec![
                dep_reg("pkg/iso", 1, 3, 0),
                dep_reg("pkg/tcvn", 0, 1, 0),
                dep_ws("pkg/gpu_field", "pkg/gpu_field"),
            ],
            grants: GrantSet::NONE,
            is_standard_truth: false,
        },
        PackageManifest {
            name: String::from("pkg/iso"),
            version: SemVer::new(1, 1, 0),
            deps: vec![],
            grants: GrantSet::NONE,
            is_standard_truth: true,
        },
        PackageManifest {
            name: String::from("pkg/iso"),
            version: SemVer::new(1, 2, 0),
            deps: vec![],
            grants: GrantSet::NONE,
            is_standard_truth: true,
        },
        PackageManifest {
            name: String::from("pkg/iso"),
            version: SemVer::new(1, 3, 0),
            deps: vec![],
            grants: GrantSet::NONE,
            is_standard_truth: true,
        },
        PackageManifest {
            name: String::from("pkg/iso"),
            version: SemVer::new(1, 4, 0),
            deps: vec![],
            grants: GrantSet::NONE,
            is_standard_truth: true,
        },
        PackageManifest {
            name: String::from("pkg/tcvn"),
            version: SemVer::new(0, 1, 0),
            deps: vec![dep_reg("pkg/iso", 1, 1, 0)],
            grants: GrantSet::NONE,
            is_standard_truth: true,
        },
        PackageManifest {
            name: String::from("pkg/cadaver"),
            version: SemVer::new(0, 1, 0),
            deps: vec![],
            grants: GrantSet::NATIVE_FFI,
            is_standard_truth: false,
        },
        PackageManifest {
            name: String::from("pkg/gpu_field"),
            version: SemVer::new(0, 1, 0),
            deps: vec![],
            grants: GrantSet::GPU_COMPUTE,
            is_standard_truth: false,
        },
    ]
}

#[test]
fn cycle_detection_reports_exact_chain() {
    let ws = WorkspaceManifest {
        members: vec![String::from("propulsion")],
        approved_grants: BTreeMap::new(),
    };
    let manifests = vec![
        PackageManifest {
            name: String::from("propulsion"),
            version: SemVer::new(0, 1, 0),
            deps: vec![dep_ws("turbopump", "apps/turbopump")],
            grants: GrantSet::NONE,
            is_standard_truth: false,
        },
        PackageManifest {
            name: String::from("turbopump"),
            version: SemVer::new(0, 1, 0),
            deps: vec![dep_ws("cryo_valve", "apps/cryo_valve")],
            grants: GrantSet::NONE,
            is_standard_truth: false,
        },
        PackageManifest {
            name: String::from("cryo_valve"),
            version: SemVer::new(0, 1, 0),
            deps: vec![dep_ws("turbopump", "apps/turbopump")],
            grants: GrantSet::NONE,
            is_standard_truth: false,
        },
    ];

    let err = resolve_graph(&ws, &manifests);
    assert_eq!(
        err,
        Err(PkgError::DependencyCycle {
            cycle: vec![
                String::from("turbopump"),
                String::from("cryo_valve"),
                String::from("turbopump"),
            ],
        })
    );
}

#[test]
fn standard_truth_rejects_conflicting_major_versions() {
    let ws = propulsion_workspace();
    let mut manifests = propulsion_manifests();
    manifests.push(PackageManifest {
        name: String::from("pkg/iso"),
        version: SemVer::new(2, 0, 0),
        deps: vec![],
        grants: GrantSet::NONE,
        is_standard_truth: true,
    });
    for m in &mut manifests {
        if m.name == "avionics" {
            m.deps = vec![dep_reg("pkg/iso", 2, 0, 0)];
        }
    }

    let err = resolve_graph(&ws, &manifests);
    assert_eq!(
        err,
        Err(PkgError::StandardTruthConflict {
            package: String::from("pkg/iso"),
            first: SemVer::new(1, 1, 0),
            second: SemVer::new(2, 0, 0),
        })
    );
}

#[test]
fn unapproved_transitive_grants_are_rejected() {
    let mut ws = propulsion_workspace();
    let _removed = ws.approved_grants.remove("pkg/cadaver");
    let manifests = propulsion_manifests();

    let err = resolve_graph(&ws, &manifests);
    assert_eq!(
        err,
        Err(PkgError::UnapprovedGrant {
            package: String::from("pkg/cadaver"),
            missing: GrantSet::NATIVE_FFI,
        })
    );

    let mut ws_fs = propulsion_workspace();
    let mut manifests_fs = propulsion_manifests();
    let _g = ws_fs
        .approved_grants
        .insert(String::from("propulsion"), GrantSet::FS_READ);
    manifests_fs.push(PackageManifest {
        name: String::from("pkg/step_loader"),
        version: SemVer::new(0, 1, 0),
        deps: vec![],
        grants: GrantSet::FS_READ,
        is_standard_truth: false,
    });
    for m in &mut manifests_fs {
        if m.name == "turbopump" {
            m.deps.push(dep_ws("pkg/step_loader", "pkg/step_loader"));
        }
    }
    let fs_err = resolve_graph(&ws_fs, &manifests_fs);
    assert_eq!(
        fs_err,
        Err(PkgError::UnapprovedGrant {
            package: String::from("pkg/step_loader"),
            missing: GrantSet::FS_READ,
        })
    );
}

#[test]
fn conflicting_git_sources_are_rejected() {
    let ws = WorkspaceManifest {
        members: vec![String::from("turbopump"), String::from("avionics")],
        approved_grants: BTreeMap::new(),
    };
    let manifests = vec![
        PackageManifest {
            name: String::from("turbopump"),
            version: SemVer::new(0, 1, 0),
            deps: vec![dep_git(
                "pkg/materials",
                "https://git.archee.dev/materials.git",
                "aaaa1111",
            )],
            grants: GrantSet::NONE,
            is_standard_truth: false,
        },
        PackageManifest {
            name: String::from("avionics"),
            version: SemVer::new(0, 1, 0),
            deps: vec![dep_git(
                "pkg/materials",
                "https://git.archee.dev/materials.git",
                "bbbb2222",
            )],
            grants: GrantSet::NONE,
            is_standard_truth: false,
        },
        PackageManifest {
            name: String::from("pkg/materials"),
            version: SemVer::new(0, 1, 0),
            deps: vec![],
            grants: GrantSet::NONE,
            is_standard_truth: true,
        },
    ];

    let err = resolve_graph(&ws, &manifests);
    assert!(matches!(
        err,
        Err(PkgError::ConflictingSource { ref package, .. }) if package == "pkg/materials"
    ));
}

#[test]
fn mvs_fixed_point_handles_transitive_bump() {
    let ws = WorkspaceManifest {
        members: vec![String::from("propulsion")],
        approved_grants: BTreeMap::new(),
    };
    let manifests = vec![
        PackageManifest {
            name: String::from("propulsion"),
            version: SemVer::new(0, 1, 0),
            deps: vec![dep_reg("pkg/nozzle", 1, 0, 0), dep_reg("pkg/ipc", 1, 2, 0)],
            grants: GrantSet::NONE,
            is_standard_truth: false,
        },
        PackageManifest {
            name: String::from("pkg/nozzle"),
            version: SemVer::new(1, 0, 0),
            deps: vec![dep_reg("pkg/ipc", 1, 0, 0)],
            grants: GrantSet::NONE,
            is_standard_truth: false,
        },
        PackageManifest {
            name: String::from("pkg/ipc"),
            version: SemVer::new(1, 0, 0),
            deps: vec![],
            grants: GrantSet::NONE,
            is_standard_truth: true,
        },
        PackageManifest {
            name: String::from("pkg/ipc"),
            version: SemVer::new(1, 2, 0),
            deps: vec![dep_reg("pkg/materials", 1, 1, 0)],
            grants: GrantSet::NONE,
            is_standard_truth: true,
        },
        PackageManifest {
            name: String::from("pkg/materials"),
            version: SemVer::new(1, 0, 0),
            deps: vec![],
            grants: GrantSet::NONE,
            is_standard_truth: true,
        },
        PackageManifest {
            name: String::from("pkg/materials"),
            version: SemVer::new(1, 1, 0),
            deps: vec![],
            grants: GrantSet::NONE,
            is_standard_truth: true,
        },
        PackageManifest {
            name: String::from("pkg/materials"),
            version: SemVer::new(1, 5, 0),
            deps: vec![],
            grants: GrantSet::NONE,
            is_standard_truth: true,
        },
    ];

    let Some(resolved) = ok_or_record(resolve_graph(&ws, &manifests)) else {
        return;
    };
    assert_eq!(
        resolved.get("pkg/ipc").map(|p| p.manifest.version),
        Some(SemVer::new(1, 2, 0))
    );
    assert_eq!(
        resolved.get("pkg/materials").map(|p| p.manifest.version),
        Some(SemVer::new(1, 1, 0))
    );
}

#[test]
fn mvs_terminates_when_upgrade_drops_forcing_dependency() {
    let ws = WorkspaceManifest {
        members: vec![String::from("app")],
        approved_grants: BTreeMap::new(),
    };
    let manifests = vec![
        PackageManifest {
            name: String::from("app"),
            version: SemVer::new(0, 1, 0),
            deps: vec![dep_reg("pkg/core", 1, 0, 0)],
            grants: GrantSet::NONE,
            is_standard_truth: false,
        },
        PackageManifest {
            name: String::from("pkg/core"),
            version: SemVer::new(1, 0, 0),
            deps: vec![dep_reg("pkg/helper", 1, 0, 0)],
            grants: GrantSet::NONE,
            is_standard_truth: false,
        },
        PackageManifest {
            name: String::from("pkg/core"),
            version: SemVer::new(1, 1, 0),
            deps: vec![],
            grants: GrantSet::NONE,
            is_standard_truth: false,
        },
        PackageManifest {
            name: String::from("pkg/helper"),
            version: SemVer::new(1, 0, 0),
            deps: vec![dep_reg("pkg/core", 1, 1, 0)],
            grants: GrantSet::NONE,
            is_standard_truth: false,
        },
    ];

    let Some(resolved) = ok_or_record(resolve_graph(&ws, &manifests)) else {
        return;
    };
    assert_eq!(
        resolved.get("pkg/core").map(|p| p.manifest.version),
        Some(SemVer::new(1, 1, 0))
    );
    assert!(resolved.get("pkg/helper").is_none());
}
