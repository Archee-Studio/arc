pub(crate) const LIMIT: usize = 3;

pub(crate) const fn column(limit: usize, row: usize, column: usize) -> usize {
    limit + 1 + column - row
}

pub(crate) fn cost(above: usize, left: usize, diagonal: usize, a: char, b: char) -> usize {
    (above + 1)
        .min(left + 1)
        .min(diagonal + usize::from(a != b))
}
