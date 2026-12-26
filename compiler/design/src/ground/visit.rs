pub(crate) fn first(stamp: &mut usize, index: usize) -> bool {
    let current = index + 1;
    let fresh = *stamp != current;
    *stamp = current;
    fresh
}
