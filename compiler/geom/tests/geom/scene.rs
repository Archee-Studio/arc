use std::f64::consts::{FRAC_PI_2, PI};
use std::fmt::Write as _;

use arc_geom::{
    CadScene, FLAG_ZSTD, HEADER_BYTES, Point, SNAP_CEN, SNAP_END, SNAP_EXT, SNAP_INT, SNAP_MID,
    SNAP_NEA, SNAP_PER, SNAP_QUA, SNAP_TAN, SOA_MAGIC, SOA_VERSION, SoaScene, decode_soa,
    encode_soa,
};

fn f64_of(n: u32) -> f64 {
    f64::from(n)
}

fn u32_of(n: usize) -> u32 {
    u32::try_from(n).ok().unwrap_or(u32::MAX)
}

fn u16_of(n: usize) -> u16 {
    u16::try_from(n).ok().unwrap_or(u16::MAX)
}

fn sample_soa(count_scale: usize) -> SoaScene {
    let seg_n = count_scale * 8;
    let circ_n = count_scale;
    let arc_n = count_scale;

    let mut segments = Vec::with_capacity(seg_n * 4);
    let mut segment_entities = Vec::with_capacity(seg_n);
    let mut segment_layers = Vec::with_capacity(seg_n);
    for i in 0..seg_n {
        let col = f64_of(u32_of(i % 100));
        let row = f64_of(u32_of(i / 100));
        let x0 = col * 10.0;
        let y0 = row * 10.0;
        let x1 = x0 + 8.0;
        let y1 = y0 + 6.0;
        segments.extend([x0, y0, x1, y1]);
        segment_entities.push(u32_of(i));
        segment_layers.push(u16_of(i % 5));
    }

    let mut circles = Vec::with_capacity(circ_n * 3);
    let mut circle_entities = Vec::with_capacity(circ_n);
    let mut circle_layers = Vec::with_capacity(circ_n);
    for i in 0..circ_n {
        let cx = f64_of(u32_of(i % 50)) * 20.0 + 5.0;
        let cy = f64_of(u32_of(i / 50)) * 20.0 + 5.0;
        let r = 3.0;
        circles.extend([cx, cy, r]);
        circle_entities.push(u32_of(seg_n + i));
        circle_layers.push(u16_of(i % 3));
    }

    let mut arcs = Vec::with_capacity(arc_n * 5);
    let mut arc_entities = Vec::with_capacity(arc_n);
    let mut arc_layers = Vec::with_capacity(arc_n);
    for i in 0..arc_n {
        let cx = f64_of(u32_of(i % 50)) * 20.0 + 10.0;
        let cy = f64_of(u32_of(i / 50)) * 20.0 + 10.0;
        let r = 4.0;
        arcs.extend([cx, cy, r, 0.0, PI]);
        arc_entities.push(u32_of(seg_n + circ_n + i));
        arc_layers.push(u16_of(i % 4));
    }

    SoaScene {
        entity_count: 0,
        boxes: Vec::new(),
        segments,
        segment_entities,
        segment_layers,
        circles,
        circle_entities,
        circle_layers,
        arcs,
        arc_entities,
        arc_layers,
        entity_boxes: Vec::new(),
        entity_layers: Vec::new(),
    }
}

fn synthetic_json_bytes(soa: &SoaScene) -> Result<usize, std::fmt::Error> {
    let mut json = String::from(
        "{\"v\":1,\"u\":\"mm\",\"ly\":\"Model\",\"x\":[0,0,1000,1000],\"l\":[{\"n\":\"0\",\"c\":7,\"lt\":\"Continuous\"}],\"b\":[],\"e\":[",
    );
    let mut first = true;
    for (i, &[x0, y0, x1, y1]) in soa.segments.as_chunks::<4>().0.iter().enumerate() {
        if !first {
            json.push(',');
        }
        first = false;
        let layer = soa.segment_layers.get(i).copied().unwrap_or(0);
        write!(
            json,
            "{{\"h\":\"L{i}\",\"l\":{layer},\"t\":\"L\",\"p\":[{x0:.3},{y0:.3},{x1:.3},{y1:.3}]}}"
        )?;
    }
    for (i, &[cx, cy, r]) in soa.circles.as_chunks::<3>().0.iter().enumerate() {
        if !first {
            json.push(',');
        }
        first = false;
        let layer = soa.circle_layers.get(i).copied().unwrap_or(0);
        write!(
            json,
            "{{\"h\":\"C{i}\",\"l\":{layer},\"t\":\"C\",\"p\":[{cx:.3},{cy:.3}],\"r\":{r:.3}}}"
        )?;
    }
    for (i, &[cx, cy, r, a0, a1]) in soa.arcs.as_chunks::<5>().0.iter().enumerate() {
        if !first {
            json.push(',');
        }
        first = false;
        let layer = soa.arc_layers.get(i).copied().unwrap_or(0);
        let d0 = a0.to_degrees();
        let d1 = a1.to_degrees();
        write!(
            json,
            "{{\"h\":\"A{i}\",\"l\":{layer},\"t\":\"A\",\"p\":[{cx:.3},{cy:.3}],\"r\":{r:.3},\"a\":[{d0:.3},{d1:.3}]}}"
        )?;
    }
    json.push_str("]}");
    Ok(json.len())
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset + 4)?;
    let arr: [u8; 4] = slice.try_into().ok()?;
    Some(u32::from_le_bytes(arr))
}

fn must<T, E: std::fmt::Debug>(res: Result<T, E>) -> T {
    match res {
        Ok(v) => v,
        Err(e) => unreachable!("unexpected error: {e:?}"),
    }
}

#[test]
fn soa_raw_and_zstd_round_trip_with_odd_alignment() {
    let scene = SoaScene {
        entity_count: 3,
        boxes: vec![0.0, 0.0, 10.0, 10.0, 2.0, 2.0, 8.0, 8.0, 1.0, 1.0, 5.0, 5.0],
        segments: vec![0.0, 0.0, 10.0, 0.0],
        segment_entities: vec![0],
        segment_layers: vec![2],
        circles: vec![5.0, 5.0, 3.0, 12.0, 12.0, 1.5, 20.0, 20.0, 4.0],
        circle_entities: vec![1, 2, 3],
        circle_layers: vec![0, 1, 2],
        arcs: vec![0.0, 0.0, 5.0, 0.0, FRAC_PI_2],
        arc_entities: vec![2],
        arc_layers: vec![1],
        entity_boxes: vec![0.0, 0.0, 10.0, 10.0, 2.0, 2.0, 8.0, 8.0, 1.0, 1.0, 5.0, 5.0],
        entity_layers: vec![0, 1, 2],
    };

    let raw = must(encode_soa(&scene, false));
    assert!(raw.len() > HEADER_BYTES);
    assert_eq!(raw.get(..4), Some(SOA_MAGIC.as_slice()));
    assert_eq!(read_u32_le(&raw, 4), Some(SOA_VERSION));
    assert_eq!(read_u32_le(&raw, 8), Some(0));
    assert_eq!(raw.len() % 8, 0);
    assert_eq!(must(decode_soa(&raw)), scene);

    let zstd = must(encode_soa(&scene, true));
    assert_eq!(zstd.get(..4), Some(SOA_MAGIC.as_slice()));
    assert_eq!(read_u32_le(&zstd, 8), Some(FLAG_ZSTD));
    assert_eq!(must(decode_soa(&zstd)), scene);
}

#[test]
fn soa_rejects_malformed_frames() {
    let scene = sample_soa(1);
    let mut raw = must(encode_soa(&scene, false));
    assert!(decode_soa(raw.get(..12).unwrap_or_default()).is_err());

    let mut bad_magic = raw.clone();
    if let Some(first) = bad_magic.get_mut(0) {
        *first = b'X';
    }
    assert!(decode_soa(&bad_magic).is_err());

    let mut bad_version = raw.clone();
    if let Some(slot) = bad_version.get_mut(4..8) {
        slot.copy_from_slice(&99_u32.to_le_bytes());
    }
    assert!(decode_soa(&bad_version).is_err());

    let mut bad_flags = raw.clone();
    if let Some(slot) = bad_flags.get_mut(8..12) {
        slot.copy_from_slice(&0x80_u32.to_le_bytes());
    }
    assert!(decode_soa(&bad_flags).is_err());

    raw.pop();
    assert!(decode_soa(&raw).is_err());
}

#[test]
fn soa_zstd_shrinks_scene_vs_json_and_round_trips() {
    let scene = sample_soa(1_000);
    let json_bytes = must(synthetic_json_bytes(&scene));
    let raw = must(encode_soa(&scene, false));
    let zstd = must(encode_soa(&scene, true));
    assert!(zstd.len() < raw.len());
    assert!(
        zstd.len() * 5 < json_bytes,
        "json={json_bytes}, raw={}, zstd={}",
        raw.len(),
        zstd.len()
    );
    assert_eq!(must(decode_soa(&zstd)), scene);
}

fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (a, b) in actual.iter().zip(expected.iter()) {
        assert!((a - b).abs() < 1e-6, "got {a}, want {b}");
    }
}

#[test]
fn cad_scene_rtree_hit_test_and_batch_snaps() {
    let soa = SoaScene {
        entity_count: 3,
        boxes: vec![
            0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 10.0, 10.0, 15.0, -5.0, 25.0, 5.0,
        ],
        segments: vec![0.0, 0.0, 10.0, 0.0, 5.0, -5.0, 5.0, 5.0],
        segment_entities: vec![0, 1],
        segment_layers: vec![0, 1],
        circles: vec![20.0, 0.0, 5.0],
        circle_entities: vec![2],
        circle_layers: vec![0],
        arcs: vec![],
        arc_entities: vec![],
        arc_layers: vec![],
        entity_boxes: vec![
            0.0, 0.0, 10.0, 0.0, 5.0, -5.0, 5.0, 5.0, 15.0, -5.0, 25.0, 5.0,
        ],
        entity_layers: vec![0, 1, 0],
    };
    let encoded = must(encode_soa(&soa, true));
    let cad = must(CadScene::from_soa(&encoded));

    let mut hits = cad.hit_test(5.0, 0.0, 1.0);
    hits.sort_unstable();
    assert_eq!(hits, vec![0, 1]);
    assert_eq!(cad.hit_test(20.0, 0.0, 0.5), vec![2]);
    assert!(cad.hit_test(100.0, 100.0, 1.0).is_empty());

    close(
        &cad.snap_at(0.2, 0.1, 1.0, SNAP_END | SNAP_MID),
        &[0.0, 0.0, 0.0],
    );
    close(&cad.snap_at(5.0, 0.0, 1.0, SNAP_MID), &[5.0, 0.0, 1.0]);
    close(&cad.snap_at(5.1, 0.1, 1.0, SNAP_INT), &[5.0, 0.0, 4.0]);

    let hidden = [0_u8, 1_u8];
    let int_hidden = cad.snap_at_ex(5.1, 0.1, 1.0, SNAP_INT, None, &hidden);
    assert!(int_hidden.is_empty());

    close(&cad.snap_at(20.1, -0.1, 1.0, SNAP_CEN), &[20.0, 0.0, 2.0]);
    close(&cad.snap_at(25.1, 0.1, 1.0, SNAP_QUA), &[25.0, 0.0, 3.0]);
    close(
        &cad.snap_at_ex(22.5, 4.3, 1.0, SNAP_TAN, Some(Point::new(30.0, 0.0)), &[]),
        &[22.5, 4.330_127_018_922_193, 6.0],
    );
    close(
        &cad.snap_at_ex(4.0, 0.2, 1.0, SNAP_PER, Some(Point::new(4.0, 3.0)), &[]),
        &[4.0, 0.0, 5.0],
    );
    close(
        &cad.snap_at(14.0, 0.1, 1.0, SNAP_EXT),
        &[14.0, 0.0, 8.0, 10.0, 0.0],
    );
    close(&cad.snap_at(3.0, 0.2, 1.0, SNAP_NEA), &[3.0, 0.0, 7.0]);

    let simple = must(CadScene::from_boxes_and_segments(
        &[0.0, 0.0, 10.0, 0.0],
        &[0.0, 0.0, 10.0, 0.0],
    ));
    assert_eq!(simple.hit_test(5.0, 0.0, 0.5), vec![0]);
    close(&simple.snap_at(9.8, 0.1, 0.5, SNAP_END), &[10.0, 0.0, 0.0]);
}
