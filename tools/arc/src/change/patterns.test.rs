use super::TABLE;
use super::iso;

#[test]
fn every_pattern_in_the_table_reads() {
    let names: Vec<&str> = TABLE
        .lines()
        .filter_map(|line| line.strip_prefix('*'))
        .collect();
    assert!(!names.is_empty());
    for name in names {
        assert!(iso(name).is_some_and(|all| !all.is_empty()), "{name}");
    }
}
