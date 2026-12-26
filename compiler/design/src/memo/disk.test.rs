use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use super::{
    CacheMode, DEFAULT_CAP_BYTES, DiskCache, part_semantic_sha256, resolve_dir, semantic_sha256,
};
use crate::memo::CachedPart;
use crate::model::{Check, Design};
use crate::{Library, PartMemo, design_with_memo};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn fresh_temp_dir(label: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "arc-memo-disk-{label}-{}-{seq}",
        std::process::id()
    ));
    let _ignored = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn solve_part(source: &str) -> Design {
    let lib = Library::load("sample.arcl", &|_| Some(source.to_owned())).expect("load lib");
    let mut memo = PartMemo::new();
    let (design, _) = design_with_memo(&lib, None, &mut memo).expect("solve design");
    design
}

fn sample_cached(source: &str) -> CachedPart {
    let design = solve_part(source);
    CachedPart {
        prefix: design.root.path.clone(),
        file_name: "sample.arcl".to_owned(),
        file_id: 0,
        base_line: 3,
        base_offset: 12,
        node: design.root,
        checks: vec![Check {
            path: "bracket".to_owned(),
            label: Some("width".to_owned()),
            test: "width > 10 mm".to_owned(),
            detail: "40 mm > 10 mm".to_owned(),
            say: None,
            pass: true,
            file: "sample.arcl".to_owned(),
            line: 5,
            rests: Vec::new(),
            tried: None,
        }],
        overlaps: Vec::new(),
        bases: Vec::new(),
        meets: Vec::new(),
        reads: Vec::new(),
        check_base: 0,
    }
}

#[test]
fn semantic_hash_ignores_comments_and_formatting_whitespace() {
    let original = "arc 0.1.0\npart bracket(width = 40 mm, thickness = 6 mm) {\n  body = box { x = width, y = 20 mm, z = thickness }\n  check width > thickness\n}\n";
    let comment_edit = "arc 0.1.0\n// header comment\npart bracket(\n    width   =   40mm, // inline note\n    thickness = 6.0 mm\n) {\n  // body comment\n  body = box { x = width, y = 20mm, z = thickness }\n  check width > thickness // still same\n}\n";
    let semantic_edit = "arc 0.1.0\npart bracket(width = 45 mm, thickness = 6 mm) {\n  body = box { x = width, y = 20 mm, z = thickness }\n  check width > thickness\n}\n";

    assert_eq!(semantic_sha256(original), semantic_sha256(comment_edit));
    assert_ne!(semantic_sha256(original), semantic_sha256(semantic_edit));
    assert_eq!(semantic_sha256(original).len(), 64);
}

#[test]
fn disk_cache_round_trips_and_hits_100_percent_on_comment_only_edits() {
    let dir = fresh_temp_dir("hit-rate");
    let variants = [
        "arc 0.1.0\npart p0(w = 30 mm) {\n  check w > 10 mm\n}\n",
        "arc 0.1.0\npart p1(w = 40 mm) {\n  check w > 10 mm\n}\n",
        "arc 0.1.0\npart p2(w = 50 mm) {\n  check w > 10 mm\n}\n",
    ];
    let commented_variants = [
        "arc 0.1.0\n// edited doc\npart p0(w   =   30mm) {\n  // check note\n  check w > 10mm\n}\n",
        "arc 0.1.0\n// another comment\npart p1(  w = 40.0 mm  ) {\n  check w > 10 mm // ok\n}\n",
        "// top\narc 0.1.0\npart p2(w=50mm) {\n\n  check w > 10 mm\n}\n",
    ];

    let cold = DiskCache::new(dir.clone(), DEFAULT_CAP_BYTES);
    for src in variants {
        let key = part_semantic_sha256(src, "light", CacheMode::Light);
        assert!(cold.get(&key).is_none());
        let entry = sample_cached(src);
        cold.put(&key, &entry).expect("put entry");
    }
    assert_eq!(cold.stats().misses, 3);
    assert_eq!(cold.stats().hits, 0);
    assert_eq!(cold.len(), 3);

    let left_parts = fs::read_dir(&dir)
        .expect("read dir")
        .filter_map(Result::ok)
        .any(|e| e.path().extension().is_some_and(|ext| ext == "part"));
    assert!(!left_parts, "atomic rename must leave no .part temp files");

    let warm = DiskCache::new(dir.clone(), DEFAULT_CAP_BYTES);
    for src in commented_variants {
        let key = part_semantic_sha256(src, "light", CacheMode::Light);
        let hit = warm
            .get(&key)
            .expect("comment-only edit must hit warm cache");
        assert_eq!(hit.checks.len(), 1);
        assert!(hit.checks[0].pass);
    }
    assert!((warm.stats().hit_rate() - 1.0).abs() < f64::EPSILON);
    assert_eq!(warm.stats().hits, 3);
    assert_eq!(warm.stats().misses, 0);

    let _ignored = fs::remove_dir_all(&dir);
}

#[test]
fn disk_cache_rejects_corrupt_entries_and_evicts_oldest_when_over_cap() {
    let dir = fresh_temp_dir("evict");
    let src = "arc 0.1.0\npart plate(w = 25 mm) {\n  check w > 5 mm\n}\n";
    let entry = sample_cached(src);
    let cache = DiskCache::new(dir.clone(), 0);

    let corrupt_key = semantic_sha256(src);
    fs::write(dir.join(format!("{corrupt_key}.cbor")), b"\xff\xfe\xfd")
        .expect("write corrupt entry");
    assert!(cache.get(&corrupt_key).is_none());
    assert!(!dir.join(format!("{corrupt_key}.cbor")).exists());

    let k1 = part_semantic_sha256(src, "1", CacheMode::Light);
    let k2 = part_semantic_sha256(src, "2", CacheMode::Light);
    let k3 = part_semantic_sha256(src, "3", CacheMode::Light);
    let big = DiskCache::new(dir.clone(), DEFAULT_CAP_BYTES);
    big.put(&k1, &entry).expect("put k1");
    let size = big.total_bytes();
    big.put(&k2, &entry).expect("put k2");
    big.put(&k3, &entry).expect("put k3");

    let old_time = SystemTime::UNIX_EPOCH + Duration::from_secs(10);
    let mid_time = SystemTime::UNIX_EPOCH + Duration::from_secs(20);
    let new_time = SystemTime::UNIX_EPOCH + Duration::from_secs(30);
    fs::File::options()
        .write(true)
        .open(dir.join(format!("{k1}.cbor")))
        .expect("open k1")
        .set_modified(old_time)
        .expect("set mtime k1");
    fs::File::options()
        .write(true)
        .open(dir.join(format!("{k2}.cbor")))
        .expect("open k2")
        .set_modified(mid_time)
        .expect("set mtime k2");
    fs::File::options()
        .write(true)
        .open(dir.join(format!("{k3}.cbor")))
        .expect("open k3")
        .set_modified(new_time)
        .expect("set mtime k3");

    let capped = DiskCache::new(dir.clone(), size.saturating_mul(2) + 1);
    let removed = capped.evict_if_over_cap();
    assert_eq!(removed, 1);
    assert!(!dir.join(format!("{k1}.cbor")).exists());
    assert!(dir.join(format!("{k2}.cbor")).exists());
    assert!(dir.join(format!("{k3}.cbor")).exists());

    assert!(resolve_dir(Some(PathBuf::from("off"))).is_none());
    let custom = dir.join("custom");
    assert_eq!(resolve_dir(Some(custom.clone())), Some(custom));

    let _ignored = fs::remove_dir_all(&dir);
}

#[test]
fn part_memo_default_capacity_exceeds_ten_thousand_parts() {
    const { assert!(crate::memo::MAX_ENTRIES >= 32_768) };
    let mut memo = PartMemo::new();
    let sample = sample_cached("arc 0.1.0\npart p {\n  in w = 20 mm\n  check w > 5 mm\n}\n");
    for idx in 0_u64..10_500 {
        let mut bytes = [0_u8; 32];
        bytes[..8].copy_from_slice(&idx.to_le_bytes());
        memo.put_part(crate::memo::Key(bytes), sample.clone());
    }
    assert_eq!(memo.len(), 10_500);
    let first = crate::memo::Key([0_u8; 32]);
    assert!(memo.get_part(first).is_some());
    assert_eq!(memo.stats().hits, 1);
    assert_eq!(memo.stats().misses, 0);
}
