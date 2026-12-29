use std::collections::BTreeMap;

use crate::mid::air::SemVer;
use arc_sys::fs::{Fs, MemFs};

use crate::front::resolve::error::PkgError;
use crate::front::resolve::lock::{
    LOCK_FORMAT_VERSION, build_lock, decode_lock, encode_lock, vendor_packages, verify_lock,
};
use crate::front::resolve::resolver::resolve_graph;
use crate::front::resolve::tests::{ok_or_record, propulsion_manifests, propulsion_workspace};

fn propulsion_fs() -> Option<(MemFs, BTreeMap<String, String>)> {
    let entries = vec![
        (
            String::from("apps/propulsion/package.arcl"),
            b"package propulsion 0.1.0\n".to_vec(),
        ),
        (
            String::from("apps/propulsion/src/assembly.arc"),
            b"stage lox_turbopump_assembly\n".to_vec(),
        ),
        (
            String::from("apps/turbopump/package.arcl"),
            b"package turbopump 0.1.0\n".to_vec(),
        ),
        (
            String::from("apps/turbopump/src/impeller.arc"),
            b"rotor inconel_718 blades=12 rpm=36000\n".to_vec(),
        ),
        (
            String::from("apps/avionics/package.arcl"),
            b"package avionics 0.1.0\n".to_vec(),
        ),
        (
            String::from("apps/avionics/src/flight_pcb.arc"),
            b"board fcu_6layer bus=28v\n".to_vec(),
        ),
        (
            String::from("registry/pkg/iso/1.3.0/package.arcl"),
            b"package pkg/iso 1.3.0 standard_truth=true\n".to_vec(),
        ),
        (
            String::from("registry/pkg/iso/1.3.0/src/iso286.arc"),
            b"tolerance_grade h7_g6\n".to_vec(),
        ),
        (
            String::from("registry/pkg/tcvn/0.1.0/package.arcl"),
            b"package pkg/tcvn 0.1.0 standard_truth=true\n".to_vec(),
        ),
        (
            String::from("registry/pkg/tcvn/0.1.0/src/drawing.arc"),
            b"projection third_angle tcvn_8_20\n".to_vec(),
        ),
        (
            String::from("pkg/cadaver/package.arcl"),
            b"package pkg/cadaver 0.1.0 grants=NativeFfi\n".to_vec(),
        ),
        (
            String::from("pkg/cadaver/src/bridge.arc"),
            b"abi opencascade_7_8\n".to_vec(),
        ),
        (
            String::from("pkg/gpu_field/package.arcl"),
            b"package pkg/gpu_field 0.1.0 grants=GpuCompute\n".to_vec(),
        ),
        (
            String::from("pkg/gpu_field/src/sdf.arc"),
            b"kernel voxel_sdf_eval\n".to_vec(),
        ),
    ];
    let fs = ok_or_record(MemFs::from_entries(entries))?;
    let mut roots = BTreeMap::new();
    let _r1 = roots.insert(String::from("propulsion"), String::from("apps/propulsion"));
    let _r2 = roots.insert(String::from("turbopump"), String::from("apps/turbopump"));
    let _r3 = roots.insert(String::from("avionics"), String::from("apps/avionics"));
    let _r4 = roots.insert(String::from("pkg/iso"), String::from("registry/pkg/iso/1.3.0"));
    let _r5 = roots.insert(String::from("pkg/tcvn"), String::from("registry/pkg/tcvn/0.1.0"));
    let _r6 = roots.insert(String::from("pkg/cadaver"), String::from("pkg/cadaver"));
    let _r7 = roots.insert(String::from("pkg/gpu_field"), String::from("pkg/gpu_field"));
    Some((fs, roots))
}

#[test]
fn clean_mvs_resolve_lock_roundtrip_and_verify() {
    let ws = propulsion_workspace();
    let manifests = propulsion_manifests();
    let Some(resolved) = ok_or_record(resolve_graph(&ws, &manifests)) else {
        return;
    };

    assert_eq!(resolved.packages.len(), 7);
    let iso = resolved.get("pkg/iso");
    assert_eq!(iso.map(|p| p.manifest.version), Some(SemVer::new(1, 3, 0)));

    let mut reversed = manifests;
    reversed.reverse();
    let Some(resolved_rev) = ok_or_record(resolve_graph(&ws, &reversed)) else {
        return;
    };
    assert_eq!(resolved, resolved_rev);

    let Some((fs, roots)) = propulsion_fs() else {
        return;
    };
    let Some(lock) = ok_or_record(build_lock(&resolved, &fs, &roots)) else {
        return;
    };
    assert_eq!(lock.format_version, LOCK_FORMAT_VERSION);
    assert_eq!(lock.packages.len(), 7);

    let encoded = encode_lock(&lock);
    assert!(encoded.starts_with("arc-lock 0.1.0\n"));
    let Some(decoded) = ok_or_record(decode_lock(&encoded)) else {
        return;
    };
    assert_eq!(decoded, lock);

    let verify_res = verify_lock(&decoded, &fs, &roots);
    assert_eq!(verify_res, Ok(()));
}

#[test]
fn tamper_detection_catches_single_byte_file_and_lock_edits() {
    let ws = propulsion_workspace();
    let manifests = propulsion_manifests();
    let Some(resolved) = ok_or_record(resolve_graph(&ws, &manifests)) else {
        return;
    };
    let Some((mut fs, roots)) = propulsion_fs() else {
        return;
    };
    let Some(lock) = ok_or_record(build_lock(&resolved, &fs, &roots)) else {
        return;
    };

    let tampered_bytes = b"rotor inconel_718 blades=12 rpm=36001\n";
    let write_res = fs.write_atomic("apps/turbopump/src/impeller.arc", tampered_bytes);
    assert_eq!(write_res, Ok(()));

    let verify_err = verify_lock(&lock, &fs, &roots);
    assert!(matches!(
        verify_err,
        Err(PkgError::PackageDigestMismatch { ref package, .. }) if package == "turbopump"
    ));

    let encoded = encode_lock(&lock);
    let mut chars: Vec<char> = encoded.chars().collect();
    if let Some(pos) = encoded.find("package ")
        && let Some(slot) = chars.get_mut(pos)
    {
        *slot = 'q';
    }
    let corrupted: String = chars.into_iter().collect();
    assert!(decode_lock(&corrupted).is_err());

    let digest_corrupted = encoded.replacen("0", "1", 1);
    if digest_corrupted != encoded {
        assert!(decode_lock(&digest_corrupted).is_err());
    }
}

#[test]
fn offline_vendoring_produces_verifiable_vendor_tree() {
    let ws = propulsion_workspace();
    let manifests = propulsion_manifests();
    let Some(resolved) = ok_or_record(resolve_graph(&ws, &manifests)) else {
        return;
    };
    let Some((mut fs, roots)) = propulsion_fs() else {
        return;
    };
    let Some(lock) = ok_or_record(build_lock(&resolved, &fs, &roots)) else {
        return;
    };

    let Some(report) = ok_or_record(vendor_packages(&lock, &mut fs, &roots, "vendor")) else {
        return;
    };
    assert_eq!(report.package_count, 7);
    assert_eq!(report.file_count, 14);
    assert_eq!(report.lock_path, "vendor/Arc.lock");

    let Some(vendored_lock_bytes) = ok_or_record(fs.read("vendor/Arc.lock")) else {
        return;
    };
    let Some(vendored_lock_str) = ok_or_record(String::from_utf8(vendored_lock_bytes)) else {
        return;
    };
    let Some(parsed_lock) = ok_or_record(decode_lock(&vendored_lock_str)) else {
        return;
    };

    let mut vendor_roots = BTreeMap::new();
    for pkg in &parsed_lock.packages {
        let _r = vendor_roots.insert(pkg.name.clone(), format!("vendor/{}", pkg.name));
    }
    assert_eq!(verify_lock(&parsed_lock, &fs, &vendor_roots), Ok(()));
}
