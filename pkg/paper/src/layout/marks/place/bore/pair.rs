use super::{Bore, BoreGrid, Dim, HatchRegion, P2, Page};

const AFTER: f64 = 20.0;
const INSIDE: f64 = 0.25;

impl Bore<'_> {
    fn middle(&self) -> P2 {
        self.from.along(self.way, self.long / 2.0)
    }

    fn inside(&self, rings: &[(P2, P2)]) -> bool {
        let level = rings.iter().filter(|(_, way)| way.dot(self.way.left()).abs() < 1e-6);
        let along = level.map(|(at, _)| at.dot(self.way));
        let (low, high) = along.fold((f64::MAX, f64::MIN), |(low, high), at| (low.min(at), high.max(at)));
        let own = self.middle().dot(self.way);
        (own - low).min(high - own) > INSIDE * (high - low)
    }

    fn around(&self, pin: &Self) -> bool {
        let side = self.way.left();
        let (own, other) = (self.middle(), pin.middle());
        self.kind == pin.kind
            && self.r > pin.r
            && self.way.dot(pin.way.left()).abs() < 1e-6
            && (own.dot(side) - other.dot(side)).abs() < 0.1
            && own.to(other) < f64::midpoint(self.long, pin.long)
    }
}

pub(super) fn paired(
    sites: &mut [Vec<Bore<'_>>],
    solid: (&Page, &[HatchRegion], &BoreGrid),
    others: (&Page, &[Dim]),
) {
    let free = |own: &[Bore<'_>]| own.iter().all(|bore| bore.ring && bore.past.is_none());
    let rings: Vec<(P2, P2)> = sites.iter().flatten().filter(|own| own.ring).map(|own| (own.middle(), own.way)).collect();
    for index in 0..sites.len() {
        let (before, after) = sites.split_at_mut(index);
        let Some(holes) = after.first_mut().filter(|own| own.len() > 1 && free(own)) else {
            continue;
        };
        let mate = |own: &Vec<Bore<'_>>| {
            free(own) && own.iter().any(|pin| holes.iter().any(|hole| hole.around(pin)))
        };
        let Some(at) = before.iter().position(mate) else {
            continue;
        };
        let Some(pins) = before.get_mut(at) else {
            continue;
        };
        let costs = |own: &[Bore<'_>]| -> Vec<f64> {
            let cost = |bore: &Bore<'_>| {
                let inside = if bore.inside(&rings) { AFTER } else { 0.0 };
                bore.best(solid, others).map_or(f64::MAX, |best| best.0 + inside)
            };
            own.iter().map(cost).collect()
        };
        let (inner, outer) = (costs(pins), costs(holes));
        let later: Vec<f64> = std::iter::successors(Some(0.0), |by| Some(by + AFTER)).take(pins.len()).collect();
        let both = pins.iter().zip(inner.iter().zip(&later)).enumerate().flat_map(|(at, (pin, (one, later)))| {
            let around = holes.iter().zip(&outer).enumerate();
            let around = around.filter(|(_, (hole, _))| hole.around(pin));
            around.map(move |(to, (_, two))| (one + two + later, at, to)).collect::<Vec<_>>()
        });
        if let Some((_, own, to)) = both.min_by(|a, b| a.0.total_cmp(&b.0)) {
            pins.swap(0, own);
            pins.truncate(1);
            holes.swap(0, to);
            holes.truncate(1);
            if let Some(pair) = sites.get_mut(at..=index) {
                pair.rotate_right(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(label: &'static str, r: f64, at: f64) -> Bore<'static> {
        Bore {
            from: P2::new(0.0, at),
            way: P2::new(0.0, 1.0),
            long: 16.0,
            r,
            label,
            value: 2.0 * r,
            kind: 7,
            ring: true,
            small: false,
            past: None,
            inner: 0.0,
            rings: Vec::new(),
        }
    }

    fn left(ends: [f64; 2]) -> [f64; 2] {
        let row = |label, r| ends.map(|at| ring(label, r, at)).into_iter().collect::<Vec<_>>();
        let mut sites = vec![row("\u{2300}60 k6", 30.0), row("\u{2300}110 H7", 55.0)];
        let far = ring("\u{2300}80 k6", 40.0, 0.0);
        sites.push(vec![far, ring("\u{2300}80 k6", 40.0, 200.0)]);
        let page = Page::default();
        let bgrid = BoreGrid::build(&page.rules, &[]);
        paired(&mut sites, (&page, &[], &bgrid), (&page, &[]));
        [0, 1].map(|at| match sites.get(at).map(Vec::as_slice) {
            Some([own]) => own.from.y,
            _ => f64::NAN,
        })
    }

    #[test]
    fn the_bore_fit_stands_at_the_bearing_with_the_shaft_fit() {
        assert!(left([0.0, 200.0]).iter().all(|at| at.abs() < 1e-9));
    }

    #[test]
    fn a_bearing_at_the_end_of_the_machine_comes_before_one_inside() {
        assert!(left([100.0, 200.0]).iter().all(|at| (at - 200.0).abs() < 1e-9));
    }

    #[test]
    fn housed_penalizes_text_overlapping_bearing_for_bore_and_spigot_fits() {
        let down = P2::new(0.0, -1.0);
        let bore = Bore {
            from: P2::new(0.0, 20.0),
            way: down,
            long: 17.0,
            r: 36.0,
            label: "⌀72 H7",
            value: 72.0,
            kind: 1,
            ring: true,
            small: false,
            past: None,
            inner: 100.0,
            rings: Vec::new(),
        };
        assert!((bore.housed(19.0) - super::super::BALLS).abs() < 1e-9);
        assert!(bore.housed(22.5).abs() < 1e-9);
        let cap = Bore {
            from: P2::new(0.0, -2.0),
            way: down,
            long: 4.0,
            r: 42.5,
            label: "⌀85 H7/d11",
            value: 85.0,
            kind: 2,
            ring: false,
            small: false,
            past: None,
            inner: -100.0,
            rings: vec![(-20.0, -1.0)],
        };
        assert!((cap.housed(0.0) - super::super::BALLS).abs() < 1e-9);
        assert!(cap.housed(4.5).abs() < 1e-9);
    }
}
