use super::{
    Aabb3, CsgArena, CsgNode, GeometrySnapshot, SNAPSHOT_MAGIC, SnapshotError, crc32_slice8,
    decode_snapshot, diff_prefix_cache, encode_snapshot, mat4_identity, mat4_mul, mat4_scale,
    mat4_translation, merkle_hash, merkle_hash_all, optimize_csg,
};

fn build_plate_with_holes(in_bounds: u32, out_of_bounds: u32) -> (CsgArena, super::CsgId) {
    let mut arena = CsgArena::new();
    let plate = arena.leaf(1, Aabb3::new([0.0, 0.0, 0.0], [100.0, 100.0, 10.0]));
    let mut cur = plate;
    for i in 0..in_bounds {
        let fx = f64::from((i % 8) * 10 + 5);
        let fy = f64::from((i / 8) * 10 + 5);
        let hole = arena.leaf(
            100 + i,
            Aabb3::new([fx - 1.5, fy - 1.5, -1.0], [fx + 1.5, fy + 1.5, 11.0]),
        );
        cur = arena.difference(cur, vec![hole]);
    }
    for j in 0..out_of_bounds {
        let fx = 200.0 + f64::from(j) * 10.0;
        let hole = arena.leaf(
            500 + j,
            Aabb3::new([fx, 200.0, 0.0], [fx + 2.0, 202.0, 10.0]),
        );
        cur = arena.difference(cur, vec![hole]);
    }
    (arena, cur)
}

#[test]
fn fifty_hole_chain_collapses_depth_and_prunes_disjoint() {
    let (arena, root) = build_plate_with_holes(40, 10);
    let (opt, new_root, stats) = optimize_csg(&arena, root);

    assert_eq!(stats.original_nodes, 101);
    assert_eq!(stats.max_depth_before, 51);
    assert!(
        stats.max_depth_after <= 8,
        "got depth {}",
        stats.max_depth_after
    );
    assert_eq!(stats.pruned_ops, 10);
    assert_eq!(stats.fused_transforms, 0);
    assert_eq!(opt.len(), stats.optimized_nodes);
    assert!(matches!(
        opt.get(new_root),
        Some(CsgNode::Difference { .. })
    ));
    assert_eq!(opt.node_aabb(new_root), arena.node_aabb(root));

    let (_opt2, _root2, stats2) = optimize_csg(&opt, new_root);
    assert_eq!(stats2.pruned_ops, 0);
    assert_eq!(stats2.max_depth_after, stats.max_depth_after);
}

#[test]
fn transform_fusion_and_identity_elimination() {
    let mut arena = CsgArena::new();
    let unit = arena.leaf(7, Aabb3::new([0.0, 0.0, 0.0], [2.0, 3.0, 4.0]));
    let m1 = mat4_translation(10.0, -5.0, 2.0);
    let m2 = mat4_scale(2.0, 3.0, 0.5);
    let t1 = arena.transform(m1, unit);
    let t2 = arena.transform(m2, t1);
    let id_wrap = arena.transform(mat4_identity(), t2);

    let (opt, new_root, stats) = optimize_csg(&arena, id_wrap);
    assert_eq!(stats.fused_transforms, 2);
    let expected = mat4_mul(&m2, &m1);
    match opt.get(new_root) {
        Some(CsgNode::Transform { mat4, child }) => {
            for (&a, &b) in mat4.iter().zip(expected.iter()) {
                assert!((a - b).abs() < 1e-12);
            }
            assert!(matches!(
                opt.get(*child),
                Some(CsgNode::Leaf { tag: 7, .. })
            ));
        }
        other => panic!("expected fused transform, got {other:?}"),
    }
    let expected_bb = Aabb3::new([20.0, -15.0, 1.0], [24.0, -6.0, 3.0]);
    let actual_bb = opt.node_aabb(new_root);
    for (&a, &b) in actual_bb.min.iter().zip(expected_bb.min.iter()) {
        assert!((a - b).abs() < 1e-12);
    }
    for (&a, &b) in actual_bb.max.iter().zip(expected_bb.max.iter()) {
        assert!((a - b).abs() < 1e-12);
    }
}

#[test]
fn inverse_transforms_cancel_to_identity() {
    let mut arena = CsgArena::new();
    let unit = arena.leaf(9, Aabb3::new([-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]));
    let fwd = mat4_translation(5.0, -3.0, 8.0);
    let inv = mat4_translation(-5.0, 3.0, -8.0);
    let t1 = arena.transform(fwd, unit);
    let t2 = arena.transform(inv, t1);

    let (opt, new_root, stats) = optimize_csg(&arena, t2);
    assert_eq!(stats.fused_transforms, 1);
    assert!(matches!(
        opt.get(new_root),
        Some(CsgNode::Leaf { tag: 9, .. })
    ));
}

#[test]
fn disjoint_intersect_and_empty_pruning() {
    let mut arena = CsgArena::new();
    let a = arena.leaf(1, Aabb3::new([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]));
    let b = arena.leaf(2, Aabb3::new([5.0, 5.0, 5.0], [6.0, 6.0, 6.0]));
    let empty = arena.empty();
    let inter = arena.intersect(vec![a, b]);
    let uni = arena.union(vec![empty, inter, a]);
    let diff = arena.difference(uni, vec![b, empty]);

    let (opt, new_root, stats) = optimize_csg(&arena, diff);
    assert!(stats.pruned_ops >= 4);
    assert!(matches!(
        opt.get(new_root),
        Some(CsgNode::Leaf { tag: 1, .. })
    ));
}

#[test]
fn arvo_aabb_rotation_matches_corners() {
    let angle = std::f64::consts::FRAC_PI_4;
    let (s, c) = angle.sin_cos();
    let rot_z = [
        c, -s, 0.0, 3.0, s, c, 0.0, -2.0, 0.0, 0.0, 1.0, 5.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let bb = Aabb3::new([0.0, 0.0, 0.0], [2.0, 1.0, 4.0]);
    let transformed = bb.transform_affine(&rot_z);
    let mut corner_min = [f64::INFINITY; 3];
    let mut corner_max = [f64::NEG_INFINITY; 3];
    for ix in [0.0, 2.0] {
        for iy in [0.0, 1.0] {
            for iz in [0.0, 4.0] {
                let px = c * ix - s * iy + 3.0;
                let py = s * ix + c * iy - 2.0;
                let pz = iz + 5.0;
                let p = [px, py, pz];
                for ((lo, hi), &v) in corner_min
                    .iter_mut()
                    .zip(corner_max.iter_mut())
                    .zip(p.iter())
                {
                    *lo = lo.min(v);
                    *hi = hi.max(v);
                }
            }
        }
    }
    for (&a, &b) in transformed.min.iter().zip(corner_min.iter()) {
        assert!((a - b).abs() < 1e-12);
    }
    for (&a, &b) in transformed.max.iter().zip(corner_max.iter()) {
        assert!((a - b).abs() < 1e-12);
    }
    assert!(transformed.contains(&Aabb3::new([3.0, -1.5, 6.0], [3.5, -1.0, 8.0])));
}

#[test]
fn merkle_commutativity_and_sign_zero_canonicalization() {
    let mut arena_a = CsgArena::new();
    let a1 = arena_a.leaf(1, Aabb3::new([-0.0, 1.0, 2.0], [3.0, 4.0, 5.0]));
    let b1 = arena_a.leaf(2, Aabb3::new([10.0, 1.0, 2.0], [12.0, 4.0, 5.0]));
    let u_ab = arena_a.union(vec![a1, b1]);
    let i_ab = arena_a.intersect(vec![a1, b1]);

    let mut arena_b = CsgArena::new();
    let a2 = arena_b.leaf(1, Aabb3::new([0.0, 1.0, 2.0], [3.0, 4.0, 5.0]));
    let b2 = arena_b.leaf(2, Aabb3::new([10.0, 1.0, 2.0], [12.0, 4.0, 5.0]));
    let u_ba = arena_b.union(vec![b2, a2]);
    let i_ba = arena_b.intersect(vec![b2, a2]);

    assert_eq!(merkle_hash(&arena_a, u_ab), merkle_hash(&arena_b, u_ba));
    assert_eq!(merkle_hash(&arena_a, i_ab), merkle_hash(&arena_b, i_ba));
    assert_ne!(merkle_hash(&arena_a, u_ab), merkle_hash(&arena_a, i_ab));

    let u_aa = arena_a.union(vec![a1, a1]);
    let u_a = arena_a.union(vec![a1]);
    assert_ne!(merkle_hash(&arena_a, u_aa), merkle_hash(&arena_a, u_a));
}

#[test]
fn prefix_cache_reuse_exceeds_ninety_percent_on_single_hole_edit() {
    let (raw_a, root_a) = build_plate_with_holes(64, 0);
    let (opt_a, _ra, _sa) = optimize_csg(&raw_a, root_a);
    let hashes_a = merkle_hash_all(&opt_a);

    let raw_b_opt = {
        let mut tweaked = CsgArena::new();
        let plate = tweaked.leaf(1, Aabb3::new([0.0, 0.0, 0.0], [100.0, 100.0, 10.0]));
        let mut cur = plate;
        for i in 0..64u32 {
            let fx = f64::from((i % 8) * 10 + 5) + if i == 37 { 0.5 } else { 0.0 };
            let fy = f64::from((i / 8) * 10 + 5);
            let hole = tweaked.leaf(
                100 + i,
                Aabb3::new([fx - 1.5, fy - 1.5, -1.0], [fx + 1.5, fy + 1.5, 11.0]),
            );
            cur = tweaked.difference(cur, vec![hole]);
        }
        optimize_csg(&tweaked, cur).0
    };
    let hashes_b = merkle_hash_all(&raw_b_opt);
    let diff = diff_prefix_cache(&hashes_a, &hashes_b);

    let total = hashes_b.len();
    let hit_count = diff.reusable.len();
    assert_eq!(hit_count + diff.dirty.len(), total);
    assert!(
        hit_count * 100 > total * 90,
        "expected >90% cache reuse, got {hit_count}/{total}"
    );
    assert!(
        diff.dirty.len() <= 8,
        "expected <=8 dirty nodes, got {}",
        diff.dirty.len()
    );
}

fn make_test_mesh(tri_count: usize) -> GeometrySnapshot {
    let mut vertices = Vec::with_capacity(tri_count + 2);
    let mut triangles = Vec::with_capacity(tri_count);
    for i in 0..=(tri_count + 1) {
        let fi = f64::from(u32::try_from(i).unwrap_or(0));
        vertices.push([fi * 0.25, (fi * 0.1).sin(), (fi * 0.07).cos()]);
    }
    for i in 0..tri_count {
        let base = u32::try_from(i).unwrap_or(0);
        triangles.push([base, base + 1, base + 2]);
    }
    GeometrySnapshot {
        kernel_version: [0, 5, 1],
        merkle_hash: [0x1234_5678_9abc_def0, 0xfedc_ba98_7654_3210],
        vertices,
        triangles,
    }
}

#[test]
fn snapshot_binary_roundtrip_and_error_rejection() {
    let snap = make_test_mesh(1_000);
    let bytes = encode_snapshot(&snap).unwrap();
    assert_eq!(bytes.get(..8), Some(SNAPSHOT_MAGIC.as_slice()));
    let decoded = decode_snapshot(&bytes, [0, 5, 1]).unwrap();
    assert_eq!(decoded, snap);

    let mut bad_crc = bytes.clone();
    if let Some(slot) = bad_crc.get_mut(50) {
        *slot ^= 0x55;
    }
    assert!(matches!(
        decode_snapshot(&bad_crc, [0, 5, 1]),
        Err(SnapshotError::ChecksumMismatch { .. })
    ));

    let mut bad_magic = bytes.clone();
    if let Some(slot) = bad_magic.get_mut(0) {
        *slot = b'X';
    }
    assert_eq!(
        decode_snapshot(&bad_magic, [0, 5, 1]),
        Err(SnapshotError::BadMagic)
    );

    assert!(matches!(
        decode_snapshot(&bytes, [0, 5, 2]),
        Err(SnapshotError::VersionMismatch {
            expected: [0, 5, 2],
            found: [0, 5, 1],
        })
    ));

    let short = bytes.get(..20).unwrap_or(&[]);
    assert_eq!(
        decode_snapshot(short, [0, 5, 1]),
        Err(SnapshotError::Truncated)
    );

    let mut with_tail = bytes;
    with_tail.push(0);
    assert!(matches!(
        decode_snapshot(&with_tail, [0, 5, 1]),
        Err(SnapshotError::ChecksumMismatch { .. })
    ));

    let mut trailing = encode_snapshot(&snap).unwrap();
    trailing.truncate(trailing.len() - 4);
    trailing.push(0xaa);
    let fixed_crc = crc32_slice8(&trailing);
    trailing.extend_from_slice(&fixed_crc.to_le_bytes());
    assert_eq!(
        decode_snapshot(&trailing, [0, 5, 1]),
        Err(SnapshotError::TrailingBytes)
    );
}

#[test]
fn crc32_slice8_matches_known_vector() {
    assert_eq!(crc32_slice8(b"123456789"), 0xcbf4_3926);
    assert_eq!(crc32_slice8(b""), 0x0000_0000);
    assert_eq!(
        crc32_slice8(b"The quick brown fox jumps over the lazy dog"),
        0x414f_a339
    );
}
