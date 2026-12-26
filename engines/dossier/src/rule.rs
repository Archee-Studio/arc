#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Order {
    pub steps: Vec<usize>,
    pub loops: Vec<(usize, usize)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    New,
    Open,
    Done,
}

#[must_use]
pub fn order(needs: &[Vec<usize>], wanted: &[usize]) -> Order {
    let mut state = vec![State::New; needs.len()];
    let mut out = Order::default();
    let mut path: Vec<(usize, usize)> = Vec::new();
    for root in wanted {
        if state.get(*root) != Some(&State::New) {
            continue;
        }
        path.push((*root, 0));
        while let Some((at, next)) = path.pop() {
            if let Some(slot) = state.get_mut(at) {
                *slot = State::Open;
            }
            let need = needs.get(at).and_then(|all| all.get(next)).copied();
            let Some(need) = need else {
                if let Some(slot) = state.get_mut(at) {
                    *slot = State::Done;
                }
                out.steps.push(at);
                continue;
            };
            path.push((at, next + 1));
            match state.get(need) {
                Some(State::New) => path.push((need, 0)),
                Some(State::Open) => out.loops.push((at, need)),
                _ => {}
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Below,
    AtMost,
    Above,
    AtLeast,
}

impl Way {
    #[must_use]
    pub fn holds(self, value: f64, limit: f64) -> bool {
        match self {
            Self::Below => value < limit,
            Self::AtMost => value <= limit,
            Self::Above => value > limit,
            Self::AtLeast => value >= limit,
        }
    }
}

const MOST: i32 = 9_999;

impl Way {
    #[must_use]
    pub fn slack(self, value: f64, limit: f64) -> f64 {
        match self {
            Self::Below | Self::AtMost => limit - value,
            Self::Above | Self::AtLeast => value - limit,
        }
    }

    #[must_use]
    pub fn room(self, value: f64, limit: f64) -> f64 {
        self.slack(value, limit) / limit.abs()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Holds,
    Fails,
}

impl From<bool> for Verdict {
    fn from(pass: bool) -> Self {
        if pass { Self::Holds } else { Self::Fails }
    }
}

const HALVES: u8 = 16;

fn floor(scaled: f64) -> i32 {
    let (mut low, mut high) = (-MOST, MOST + 1);
    for _ in 0..HALVES {
        let mid = low.midpoint(high);
        if f64::from(mid) <= scaled {
            low = mid;
        } else {
            high = mid;
        }
    }
    low
}

#[must_use]
pub fn tenths(room: f64, verdict: Verdict) -> Option<i32> {
    if room.is_nan() {
        return None;
    }
    let tenths = floor(room * 1000.0);
    Some(match verdict {
        Verdict::Holds => tenths.max(0),
        Verdict::Fails => tenths.min(-1),
    })
}

#[must_use]
pub fn percent(room: f64, verdict: Verdict) -> String {
    match tenths(room, verdict) {
        None => "\u{2013}".to_owned(),
        Some(tenths) if tenths > 5000 => "> 500 %".to_owned(),
        Some(tenths) if tenths < -5000 => "< \u{2212}500 %".to_owned(),
        Some(0) if room > 0.0 => "< 0.1 %".to_owned(),
        Some(tenths) if tenths.abs() < 100 => {
            let sign = if tenths < 0 { "\u{2212}" } else { "" };
            let tenths = tenths.abs();
            format!("{sign}{}.{} %", tenths / 10, tenths % 10)
        }
        Some(tenths) => format!("{} %", tenths.div_euclid(10)).replace('-', "\u{2212}"),
    }
}

#[must_use]
pub fn places(value: &str, limit: &str, way: Way, verdict: Verdict) -> bool {
    match (value.parse(), limit.parse()) {
        (Ok(value), Ok(limit)) => Verdict::from(way.holds(value, limit)) == verdict,
        _ => false,
    }
}
