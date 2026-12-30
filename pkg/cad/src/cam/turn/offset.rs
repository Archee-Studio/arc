pub type Spot = (f64, f64);

const SAME: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Seg {
    pub from: Spot,
    pub to: Spot,
    pub center: Option<Spot>,
}

#[derive(Clone, Copy)]
enum Piece {
    Line(Spot, Spot),
    Round(Spot),
}

impl Piece {
    fn range(&self, nose: f64) -> (f64, f64) {
        match self {
            Self::Line(a, b) => (a.0, b.0),
            Self::Round(c) => (c.0 - nose, c.0 + nose),
        }
    }

    fn at(&self, u: f64, nose: f64) -> f64 {
        match self {
            Self::Line(a, b) => (b.1 - a.1).mul_add((u - a.0) / (b.0 - a.0), a.1),
            Self::Round(c) => c.1 + (nose * nose - (u - c.0) * (u - c.0)).max(0.0).sqrt(),
        }
    }

    fn meets(&self, other: &Self, nose: f64) -> Vec<f64> {
        match (self, other) {
            (Self::Line(a, b), Self::Line(c, d)) => {
                let one = (b.1 - a.1) / (b.0 - a.0);
                let two = (d.1 - c.1) / (d.0 - c.0);
                let at = (two.mul_add(-c.0, c.1) - one.mul_add(-a.0, a.1)) / (one - two);
                vec![at]
            }
            (Self::Line(a, b), Self::Round(c)) | (Self::Round(c), Self::Line(a, b)) => {
                let k = (b.1 - a.1) / (b.0 - a.0);
                let gap = k.mul_add(c.0 - a.0, a.1) - c.1;
                let square = k.mul_add(k, 1.0);
                let under = (k * gap).powi(2) - square * (gap * gap - nose * nose);
                if under < 0.0 {
                    return Vec::new();
                }
                let root = under.sqrt();
                vec![c.0 + (-k * gap - root) / square, c.0 + (-k * gap + root) / square]
            }
            (Self::Round(a), Self::Round(b)) => {
                let (du, dh) = (b.0 - a.0, b.1 - a.1);
                let far = du.hypot(dh);
                let rise = nose * nose - far * far / 4.0;
                if far < SAME || rise < 0.0 {
                    return Vec::new();
                }
                let side = rise.sqrt() * dh / far;
                let middle = f64::midpoint(a.0, b.0);
                vec![middle - side, middle + side]
            }
        }
    }
}

fn pieces(line: &[Spot], nose: f64) -> Vec<Piece> {
    let mut out: Vec<Piece> = line.iter().map(|spot| Piece::Round(*spot)).collect();
    for (a, b) in line.iter().zip(line.iter().skip(1)) {
        let (du, dh) = (b.0 - a.0, b.1 - a.1);
        if du > SAME {
            let far = du.hypot(dh);
            let (su, sh) = (-dh / far * nose, du / far * nose);
            out.push(Piece::Line((a.0 + su, a.1 + sh), (b.0 + su, b.1 + sh)));
        }
    }
    out
}

fn turn(out: &mut Vec<Seg>, from: Spot, to: Spot, center: Option<Spot>) {
    if let Some(last) = out.last_mut() {
        if center.is_some() && last.center == center {
            last.to = to;
            return;
        }
        let cross = (last.to.0 - last.from.0) * (to.1 - from.1)
            - (last.to.1 - last.from.1) * (to.0 - from.0);
        if center.is_none() && last.center.is_none() && cross.abs() < 1e-10 {
            last.to = to;
            return;
        }
    }
    out.push(Seg { from, to, center });
}

#[must_use]
pub(crate) fn offset(line: &[Spot], nose: f64) -> Vec<Seg> {
    let all = pieces(line, nose);
    let (Some(first), Some(last)) = (line.first(), line.last()) else {
        return Vec::new();
    };
    let mut marks: Vec<f64> = vec![first.0, last.0];
    for (index, one) in all.iter().enumerate() {
        let (low, high) = one.range(nose);
        marks.extend([low, high]);
        for two in all.iter().skip(index + 1) {
            let (from, to) = two.range(nose);
            let (from, to) = (from.max(low), to.min(high));
            if from < to {
                let found = one.meets(two, nose);
                marks.extend(found.into_iter().filter(|u| *u > from && *u < to));
            }
        }
    }
    marks.retain(|u| u.is_finite() && *u >= first.0 && *u <= last.0);
    marks.sort_by(f64::total_cmp);
    marks.dedup_by(|a, b| (*a - *b).abs() < SAME);
    let mut out: Vec<Seg> = Vec::new();
    for (a, b) in marks.iter().zip(marks.iter().skip(1)) {
        let middle = f64::midpoint(*a, *b);
        let here = all.iter().filter(|piece| {
            let (low, high) = piece.range(nose);
            low <= middle && middle <= high
        });
        let top = here.max_by(|one, two| one.at(middle, nose).total_cmp(&two.at(middle, nose)));
        let Some(top) = top else { continue };
        let (from, to) = ((*a, top.at(*a, nose)), (*b, top.at(*b, nose)));
        if let Some(end) = out.last().map(|seg| seg.to)
            && (end.1 - from.1).abs() > 1e-6
        {
            turn(&mut out, end, from, None);
        }
        let center = match top {
            Piece::Line(..) => None,
            Piece::Round(c) => Some(*c),
        };
        turn(&mut out, from, to, center);
    }
    out
}

impl Seg {
    #[must_use]
    pub(crate) fn length(&self) -> f64 {
        let chord = (self.to.0 - self.from.0).hypot(self.to.1 - self.from.1);
        self.center.map_or(chord, |c| {
            let nose = (self.from.0 - c.0).hypot(self.from.1 - c.1);
            2.0 * nose * (chord / 2.0 / nose).min(1.0).asin()
        })
    }

    #[must_use]
    pub(crate) fn at(&self, share: f64) -> Spot {
        let Some(c) = self.center else {
            return (
                (self.to.0 - self.from.0).mul_add(share, self.from.0),
                (self.to.1 - self.from.1).mul_add(share, self.from.1),
            );
        };
        let nose = (self.from.0 - c.0).hypot(self.from.1 - c.1);
        let start = (self.from.1 - c.1).atan2(self.from.0 - c.0);
        let end = (self.to.1 - c.1).atan2(self.to.0 - c.0);
        let (sin, cos) = (end - start).mul_add(share, start).sin_cos();
        (nose.mul_add(cos, c.0), nose.mul_add(sin, c.1))
    }

    #[must_use]
    pub(crate) fn reaches(&self, height: f64) -> Option<f64> {
        if self.from.1 > height + 1e-7 {
            return Some(self.from.0);
        }
        if self.to.1 <= height + 1e-7 {
            return None;
        }
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..50 {
            let middle = f64::midpoint(low, high);
            if self.at(middle).1 > height { high = middle } else { low = middle }
        }
        Some(self.at(low).0)
    }
}
