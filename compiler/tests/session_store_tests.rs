use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use arc_compiler::session::{CacheKeyBuilder, DiskStore, MemStore, ObjectStore, StoreError, StoreKey};

fn unique_temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    std::env::temp_dir().join(format!("arc-session-store-test-{label}-{pid}-{nanos}"))
}

#[test]
fn cache_key_builder_is_domain_and_presence_tagged() {
    let digest = StoreKey::hash_bytes(b"turbopump-impeller-0.1.0");

    let mut a = CacheKeyBuilder::new("arc.test.0.1.0");
    a.put_str("ab").put_str("c");
    let mut b = CacheKeyBuilder::new("arc.test.0.1.0");
    b.put_str("a").put_str("bc");
    assert_ne!(a.finish(), b.finish());

    let mut with_none = CacheKeyBuilder::new("arc.test.0.1.0");
    with_none.put_opt_digest(None);
    let mut with_zero = CacheKeyBuilder::new("arc.test.0.1.0");
    with_zero.put_opt_digest(Some(&StoreKey::from_bytes([0u8; 32])));
    assert_ne!(with_none.finish(), with_zero.finish());

    let mut with_some = CacheKeyBuilder::new("arc.test.0.1.0");
    with_some.put_opt_digest(Some(&digest));
    let mut with_raw = CacheKeyBuilder::new("arc.test.0.1.0");
    with_raw.put_digest(&digest);
    assert_ne!(with_some.finish(), with_raw.finish());

    let mut bytes_key = CacheKeyBuilder::new("arc.test.0.1.0");
    bytes_key.put_bytes(b"123").put_u64(42);
    let mut str_key = CacheKeyBuilder::new("arc.test.0.1.0");
    str_key.put_str("123").put_u64(42);
    assert_ne!(bytes_key.finish(), str_key.finish());

    let mut other_domain = CacheKeyBuilder::new("arc.other.0.1.0");
    other_domain.put_str("123").put_u64(42);
    let mut same_domain = CacheKeyBuilder::new("arc.test.0.1.0");
    same_domain.put_str("123").put_u64(42);
    assert_ne!(other_domain.finish(), same_domain.finish());
}

#[test]
fn store_key_hex_roundtrip_is_full_256_bits() {
    let key = StoreKey::hash_bytes(b"cryo-lox-housing-wall");
    let hex = key.to_hex();
    assert_eq!(hex.len(), 64);
    assert_eq!(StoreKey::from_hex(&hex).ok(), Some(key));
    assert!(matches!(
        StoreKey::from_hex("deadbeef"),
        Err(StoreError::InvalidHex)
    ));
}

#[test]
fn mem_store_lru_prune_keeps_recently_read_entries() {
    let mut store = MemStore::new();
    let k1 = StoreKey::hash_bytes(b"k1");
    let k2 = StoreKey::hash_bytes(b"k2");
    let k3 = StoreKey::hash_bytes(b"k3");

    assert!(store.put(&k1, &[1u8; 40]).is_ok());
    assert!(store.put(&k2, &[2u8; 40]).is_ok());
    assert!(store.put(&k3, &[3u8; 40]).is_ok());

    assert_eq!(store.get(&k1).ok().flatten().map(|v| v.len()), Some(40));

    let report = store.prune_to_budget(80);
    assert!(matches!(report, Ok(r) if r.evicted_entries == 1 && r.remaining_bytes == 80));
    assert_eq!(store.contains(&k1).ok(), Some(true));
    assert_eq!(store.contains(&k2).ok(), Some(false));
    assert_eq!(store.contains(&k3).ok(), Some(true));
}

#[test]
fn disk_store_roundtrip_integrity_and_prune() {
    let root = unique_temp_dir("disk");
    let mut store = match DiskStore::at_root(root.clone()) {
        Ok(s) => s,
        Err(err) => {
            assert_eq!(format!("{err}"), "");
            return;
        }
    };

    let k1 = StoreKey::hash_bytes(b"impeller-mesh-coarse");
    let k2 = StoreKey::hash_bytes(b"impeller-mesh-fine");
    let k3 = StoreKey::hash_bytes(b"pcb-gerber-6layer");
    let payload = b"nominal-step-blob-payload".to_vec();

    assert!(store.put(&k1, &payload).is_ok());
    assert!(store.put(&k2, &payload).is_ok());
    assert!(store.put(&k3, &payload).is_ok());
    assert_eq!(store.get(&k1).ok().flatten(), Some(payload.clone()));

    let single_size = 32u64.saturating_add(u64::try_from(payload.len()).unwrap_or(0));
    let budget = single_size.saturating_mul(2);
    let report = store.prune_to_budget(budget);
    assert!(matches!(report, Ok(r) if r.evicted_entries == 1 && r.remaining_bytes <= budget));
    assert_eq!(store.contains(&k1).ok(), Some(true));
    assert_eq!(store.contains(&k2).ok(), Some(false));
    assert_eq!(store.contains(&k3).ok(), Some(true));

    let shard = root.join(k1.shard_prefix()).join(k1.to_hex());
    let mut tampered = fs::read(&shard).unwrap_or_default();
    if let Some(last) = tampered.last_mut() {
        *last ^= 0xff;
    }
    assert!(fs::write(&shard, &tampered).is_ok());
    assert!(matches!(
        store.get(&k1),
        Err(StoreError::CorruptObject { .. })
    ));

    let _cleanup = fs::remove_dir_all(&root);
}
