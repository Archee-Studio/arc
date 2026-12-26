use arc_solid::{Body, Shade};

use crate::camera::Camera;
use crate::flat::{Box2, P2};

const GRID: u16 = 24;
const SPOTS: usize = 24;
const REACH: usize = 2;

#[derive(Clone, Debug, Default)]
pub(crate) struct Glimpse {
    pub(crate) spots: Vec<P2>,
    pub(crate) area: f64,
}

pub(crate) fn glimpse(index: usize, body: &Body, shade: &Shade<'_>, camera: &Camera) -> Glimpse {
    let Some(bounds) = body.bounds() else {
        return Glimpse::default();
    };
    let far = camera.toward * 1e6;
    let front = |flat: P2| {
        let p = camera.right * flat.x + camera.up * flat.y;
        let from = p + camera.toward * camera.toward.dot(bounds.middle()) + far;
        shade.front(index, from)
    };
    let Some(flat) = Box2::around(bounds.corners().map(|p| camera.flat(p))) else {
        return Glimpse::default();
    };
    let spot = |index: usize| {
        let place = |index: usize| {
            let step = u32::try_from(index).map_or(0.0, f64::from);
            (step + 0.5) / f64::from(GRID)
        };
        P2::new(
            flat.low.mix(flat.high, place(index % usize::from(GRID))).x,
            flat.low.mix(flat.high, place(index / usize::from(GRID))).y,
        )
    };
    let wide = usize::from(GRID);
    let open: Vec<bool> = (0..wide * wide).map(|index| front(spot(index))).collect();
    let held = |index: usize| open.get(index).copied().unwrap_or(false);
    let inner = |index: usize| {
        let (x, y) = (index % wide, index / wide);
        let inside = x > 0 && y > 0 && x + 1 < wide && y + 1 < wide;
        inside && held(index - 1) && held(index + 1) && held(index - wide) && held(index + wide)
    };
    let seen: Vec<usize> = (0..wide * wide).filter(|index| held(*index)).collect();
    let mut near_deep = vec![false; wide * wide];
    for &index in &seen {
        if inner(index) {
            let (cx, cy) = (index % wide, index / wide);
            let y0 = cy.saturating_sub(REACH);
            let y1 = (cy + REACH).min(wide - 1);
            let x0 = cx.saturating_sub(REACH);
            let x1 = (cx + REACH).min(wide - 1);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if let Some(slot) = near_deep.get_mut(y * wide + x) {
                        *slot = true;
                    }
                }
            }
        }
    }
    let kept: Vec<usize> = seen
        .iter()
        .copied()
        .filter(|&index| inner(index) || !near_deep.get(index).copied().unwrap_or(false))
        .collect();
    let share = seen.iter().fold(0.0, |sum, _| sum + 1.0) / f64::from(GRID).powi(2);
    Glimpse {
        spots: kept
            .iter()
            .step_by(kept.len().div_ceil(SPOTS).max(1))
            .map(|index| spot(*index))
            .collect(),
        area: share * (flat.high.x - flat.low.x) * (flat.high.y - flat.low.y),
    }
}
