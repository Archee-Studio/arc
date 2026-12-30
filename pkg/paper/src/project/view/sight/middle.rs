const EDGE: f64 = 0.3;
const CALM: f64 = 2.4;

fn steps(items: impl Iterator<Item = bool>) -> f64 {
    items.take_while(|held| *held).fold(0.0, |sum, _| sum + 1.0)
}

pub(super) fn middle(open: &[bool], wide: usize, cell: (f64, f64), index: usize) -> bool {
    let held = |at: usize| open.get(at).copied().unwrap_or(false);
    let (x, y) = (index % wide, index / wide);
    let level = (
        steps((0..x).rev().map(|own| held(y * wide + own))),
        steps((x + 1..wide).map(|own| held(y * wide + own))),
    );
    let upright = (
        steps((0..y).rev().map(|own| held(own * wide + x))),
        steps((y + 1..wide).map(|own| held(own * wide + x))),
    );
    [(level, cell.0), (upright, cell.1)]
        .into_iter()
        .all(|((before, after), size)| {
            let whole = (before + after + 1.0) * size;
            let off = (f64::min(before, after) + 0.5) * size;
            off >= f64::min(EDGE * whole, CALM)
        })
}

#[cfg(test)]
mod tests {
    use super::middle;

    #[test]
    fn a_dot_stands_in_the_middle_of_a_thin_washer() {
        let open = vec![true; 24 * 24];
        let calm = |row: usize| middle(&open, 24, (1.0, 4.0 / 24.0), row * 24 + 12);
        assert!(calm(12));
        assert!(!calm(1));
        assert!(!calm(22));
    }

    #[test]
    fn a_dot_leaves_the_corner_of_a_nut() {
        let open = vec![true; 24 * 24];
        assert!(!middle(&open, 24, (1.0, 0.6), 24 + 1));
        assert!(middle(&open, 24, (1.0, 0.6), 8 * 24 + 6));
    }
}
