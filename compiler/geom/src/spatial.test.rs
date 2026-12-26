use super::SpatialIndex;

#[test]
fn rtree_spatial_index_hits_matching_boxes() {
    let index = SpatialIndex::bulk_load(&[
        [0.0, 0.0, 10.0, 10.0],
        [20.0, 20.0, 30.0, 30.0],
        [5.0, 5.0, 15.0, 15.0],
    ]);
    assert_eq!(index.len(), 3);
    let mut hits = index.query_point(8.0, 8.0, 0.5);
    hits.sort_unstable();
    assert_eq!(hits, vec![0, 2]);
    assert_eq!(index.query_point(25.0, 25.0, 0.0), vec![1]);
    assert!(index.query_point(100.0, 100.0, 1.0).is_empty());
}
