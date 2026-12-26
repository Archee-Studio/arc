use arc_geom::GeomError;
use arc_geom::flat;

const KEPT: &str = include_str!("../parity.txt");
const EACH: usize = 60;
const TOL: f64 = 1e-9;
const ORIGINS: [f64; 3] = [0.0, 1_200.0, 1_000_000.0];

struct Dice(u64);

impl Dice {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let [a, b, c, d, ..] = self.0.to_be_bytes();
        f64::from(u32::from_be_bytes([a, b, c, d])) / f64::from(u32::MAX)
    }

    fn near(&mut self, middle: f64, reach: f64) -> f64 {
        let value = middle + (self.next() - 0.5) * 2.0 * reach;
        (value * 1e6).round() / 1e6
    }

    fn line(&mut self, o: f64) -> Vec<f64> {
        let mut own = vec![1.0];
        own.extend((0..4).map(|_| self.near(o, 100.0)));
        own
    }

    fn round(&mut self, o: f64) -> Vec<f64> {
        let (x, y) = (self.near(o, 40.0), self.near(o, 40.0));
        let radius = self.near(45.0, 40.0);
        if self.next() < 0.5 {
            return vec![2.0, x, y, radius];
        }
        let start = self.near(0.0, 3.0);
        vec![3.0, x, y, radius, start, start + self.near(3.0, 2.5)]
    }

    fn path(&mut self, o: f64) -> Vec<f64> {
        let mut own = vec![4.0, 0.0, 5.0];
        for at in 0..5_i32 {
            own.push(self.near(o - 80.0 + 40.0 * f64::from(at), 12.0));
            own.push(self.near(o, 60.0));
            own.push(if self.next() < 0.5 {
                0.0
            } else {
                self.near(0.0, 0.8)
            });
        }
        own
    }

    fn shape(&mut self, o: f64) -> Vec<f64> {
        match self.next() {
            pick if pick < 0.35 => self.line(o),
            pick if pick < 0.75 => self.round(o),
            _ => self.path(o),
        }
    }
}

type Case = (&'static str, Vec<Vec<f64>>, Result<Vec<f64>, GeomError>);

fn cases() -> Vec<Case> {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let mut all = Vec::new();
    for o in ORIGINS.into_iter().cycle().take(EACH) {
        let (a, b, c) = (dice.shape(o), dice.shape(o), dice.line(o));
        let (x, y) = (dice.near(o, 100.0), dice.near(o, 100.0));
        let gap = dice.near(3.0, 2.5);
        let (p, q) = (vec![x], vec![y]);
        let edges = [b.clone(), c.clone()].concat();
        let d = dice.line(o);
        let corner = vec![gap, x, y, dice.near(o, 100.0), dice.near(o, 100.0)];
        let bent = dice.path(o);
        all.push((
            "intersect",
            vec![a.clone(), b.clone()],
            flat::intersect(&a, &b),
        ));
        all.push((
            "snap_nearest",
            vec![a.clone(), p.clone(), q.clone()],
            flat::snap_nearest(&a, x, y),
        ));
        all.push((
            "snap_perpendicular",
            vec![a.clone(), p.clone(), q.clone()],
            flat::snap_perpendicular(&a, x, y),
        ));
        all.push((
            "snap_tangent",
            vec![a.clone(), p.clone(), q.clone()],
            flat::snap_tangent(&a, x, y),
        ));
        all.push((
            "side_distance",
            vec![a.clone(), p.clone(), q.clone()],
            flat::side_distance(&a, x, y),
        ));
        all.push((
            "offset_shape",
            vec![a.clone(), vec![gap]],
            flat::offset_shape(&a, gap),
        ));
        all.push((
            "trim_shape",
            vec![a.clone(), edges.clone(), p.clone(), q.clone()],
            flat::trim_shape(&a, &edges, x, y),
        ));
        all.push((
            "extend_shape",
            vec![d.clone(), edges.clone(), p, q],
            flat::extend_shape(&d, &edges, x, y),
        ));
        all.push((
            "fillet_shapes",
            vec![c.clone(), d.clone(), corner.clone()],
            flat::fillet_shapes(&c, &d, &corner),
        ));
        all.push((
            "round_vertex",
            vec![bent.clone(), vec![2.0, gap]],
            flat::round_vertex(&bent, &[2.0, gap]),
        ));
    }
    all
}

fn spelled(own: &[f64]) -> String {
    let words: Vec<String> = own.iter().map(f64::to_string).collect();
    words.join(",")
}

fn told(all: &[Case]) -> String {
    let lines = all.iter().map(|(op, args, got)| {
        let args: Vec<String> = args.iter().map(|own| spelled(own)).collect();
        let got = got
            .as_ref()
            .map_or_else(|_| "refused".to_owned(), |own| spelled(own));
        format!("{op} {} = {got}\n", args.join(" "))
    });
    lines.collect()
}

fn close(a: &str, b: &str) -> bool {
    let read = |own: &str| {
        own.split(',')
            .map(str::parse::<f64>)
            .collect::<Result<Vec<_>, _>>()
    };
    match (read(a), read(b)) {
        (Ok(a), Ok(b)) => a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| (a - b).abs() <= TOL),
        _ => a == b,
    }
}

#[test]
fn the_kept_cases_are_what_this_build_computes() {
    let all = cases();
    let now = told(&all);
    if std::env::var_os("KEEP_PARITY").is_some() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parity.txt");
        std::fs::write(path, &now).unwrap();
        return;
    }
    assert_eq!(KEPT.lines().count(), all.len());
    for (was, own) in KEPT.lines().zip(now.lines()) {
        let (asked, want) = was.rsplit_once(" = ").unwrap();
        let (same, got) = own.rsplit_once(" = ").unwrap();
        assert_eq!(asked, same);
        assert!(close(want, got), "{asked}\nkept {want}\nnow  {got}");
    }
    for op in all.iter().map(|own| own.0) {
        let of = |ok: bool| {
            all.iter().filter(move |own| {
                own.0 == op && own.2.as_ref().is_ok_and(|own| !own.is_empty()) == ok
            })
        };
        assert!(of(true).count() >= 5, "{op} answers in too few cases");
    }
}
