use super::{Camera, Layer, SUPER, to_len};
use crate::error::PaperError;

const BACK: [u8; 3] = [255, 255, 255];
const OLD_FILL: f64 = 244.0;
const NEW_FILL: [f64; 3] = [214.0, 228.0, 247.0];
const OLD_LINE: [u8; 3] = [150, 150, 150];
const NEW_LINE: [u8; 3] = [16, 16, 16];
const GHOST_LINE: [u8; 3] = [70, 120, 200];
const GONE_LINE: [u8; 3] = [200, 70, 30];
const DASH: usize = 8;
const CLOSE: isize = 2;

fn edges(layer: &Layer) -> Vec<bool> {
    let [w, h] = layer.size;
    let mut out = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let at = y * w + x;
            let key = layer.key.get(at).copied().unwrap_or(u64::MAX);
            if key == u64::MAX {
                continue;
            }
            let depth = layer.depth.get(at).copied().unwrap_or(f32::NEG_INFINITY);
            let (cx, cy) = (isize::try_from(x).unwrap_or(0), isize::try_from(y).unwrap_or(0));
            let near = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                let Some(other) = layer.at(cx + dx, cy + dy) else {
                    return true;
                };
                let theirs = layer.key.get(other).copied().unwrap_or(u64::MAX);
                if theirs == key {
                    return false;
                }
                theirs == u64::MAX
                    || layer.depth.get(other).copied().unwrap_or(f32::NEG_INFINITY) <= depth
            });
            if near && let Some(slot) = out.get_mut(at) {
                *slot = true;
            }
        }
    }
    out
}

fn widen(mask: &[bool], size: [usize; 2]) -> Vec<bool> {
    let [w, h] = size;
    let mut out = mask.to_vec();
    for y in 0..h {
        for x in 0..w {
            if mask.get(y * w + x).copied().unwrap_or(false) {
                for (dx, dy) in [(1, 0), (0, 1), (1, 1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < w
                        && ny < h
                        && let Some(slot) = out.get_mut(ny * w + nx)
                    {
                        *slot = true;
                    }
                }
            }
        }
    }
    out
}

pub(super) fn paint(layer: &Layer, ghost: &Layer, old: Option<&Layer>, cam: &Camera) -> Vec<u8> {
    let [w, h] = layer.size;
    let lines = edges(layer);
    let strong: Vec<bool> = lines
        .iter()
        .zip(&layer.fresh)
        .map(|(line, fresh)| *line && *fresh)
        .collect();
    let strong = widen(&strong, layer.size);
    let ghost_lines = edges(ghost);
    let mut grid = vec![[0.0_f64; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let at = y * w + x;
            let key = layer.key.get(at).copied().unwrap_or(u64::MAX);
            let shade = f64::from(layer.shade.get(at).copied().unwrap_or(1.0));
            let mut color = if key == u64::MAX {
                BACK.map(f64::from)
            } else if layer.fresh.get(at).copied().unwrap_or(false) {
                NEW_FILL.map(|c| c * (0.9 + 0.1 * shade))
            } else {
                [OLD_FILL * shade; 3]
            };
            let over = ghost.key.get(at).copied().unwrap_or(u64::MAX) != u64::MAX;
            let hidden = over && !layer.fresh.get(at).copied().unwrap_or(false);
            if hidden && ghost_lines.get(at).copied().unwrap_or(false) && (x + y) / 5 % 2 == 0 {
                color = GHOST_LINE.map(f64::from);
            }
            if lines.get(at).copied().unwrap_or(false) {
                let fresh = layer.fresh.get(at).copied().unwrap_or(false);
                color = if fresh { NEW_LINE } else { OLD_LINE }.map(f64::from);
            }
            if strong.get(at).copied().unwrap_or(false) {
                color = NEW_LINE.map(f64::from);
            }
            if let Some(slot) = grid.get_mut(at) {
                *slot = color;
            }
        }
    }
    if let Some(old) = old {
        dash(&mut grid, old, &ghost_lines);
        if ghost.key.iter().all(|key| *key == u64::MAX) {
            ring(&mut grid, old);
        }
    }
    ring(&mut grid, ghost);
    let [ow, oh] = cam.size;
    let mut data = Vec::with_capacity(ow * oh * 3);
    for y in 0..oh {
        for x in 0..ow {
            let mut sum = [0.0_f64; 3];
            for dy in 0..SUPER {
                for dx in 0..SUPER {
                    let cell = grid.get((y * SUPER + dy) * w + x * SUPER + dx);
                    if let Some(c) = cell {
                        for (total, part) in sum.iter_mut().zip(c) {
                            *total += part;
                        }
                    }
                }
            }
            let count = f64::from(u32::try_from(SUPER * SUPER).unwrap_or(4));
            data.extend(sum.map(|total| to_byte(total / count)));
        }
    }
    data
}

fn beside(mask: &[bool], old: &Layer) -> Vec<bool> {
    let [w, _] = old.size;
    let mut out = vec![false; mask.len()];
    for at in mask.iter().enumerate().filter(|(_, on)| **on).map(|(at, _)| at) {
        let (x, y) = (isize::try_from(at % w).unwrap_or(0), isize::try_from(at / w).unwrap_or(0));
        for (dx, dy) in (-CLOSE..=CLOSE).flat_map(|dx| (-CLOSE..=CLOSE).map(move |dy| (dx, dy))) {
            if let Some(slot) = old.at(x + dx, y + dy).and_then(|at| out.get_mut(at)) {
                *slot = true;
            }
        }
    }
    out
}

fn dash(grid: &mut [[f64; 3]], old: &Layer, now: &[bool]) {
    let [w, _] = old.size;
    let still = beside(now, old);
    let moved: Vec<bool> = edges(old).iter().zip(&still).map(|(line, still)| *line && !still).collect();
    let lines = widen(&moved, old.size);
    for (at, slot) in grid.iter_mut().enumerate() {
        let (x, y) = (at % w, at / w);
        if lines.get(at).copied().unwrap_or(false) && ((x + y) / DASH).is_multiple_of(2) {
            *slot = GONE_LINE.map(f64::from);
        }
    }
}

fn ring(grid: &mut [[f64; 3]], layer: &Layer) {
    let [w, h] = layer.size;
    let mut low = [usize::MAX; 2];
    let mut high = [0_usize; 2];
    for (at, key) in layer.key.iter().enumerate() {
        if *key != u64::MAX {
            let (x, y) = (at % w, at / w);
            low = [low[0].min(x), low[1].min(y)];
            high = [high[0].max(x), high[1].max(y)];
        }
    }
    if low[0] == usize::MAX {
        return;
    }
    let side = (high[0] - low[0]).max(high[1] - low[1]);
    if side * 12 > w.min(h) {
        return;
    }
    let centre = [
        f64::from(u32::try_from((low[0] + high[0]) / 2).unwrap_or(0)),
        f64::from(u32::try_from((low[1] + high[1]) / 2).unwrap_or(0)),
    ];
    let radius = f64::from(u32::try_from(side).unwrap_or(0)) / 2.0 + 14.0 * f64::from(u32::try_from(SUPER).unwrap_or(2));
    let steps = 720_u32;
    for step in 0..steps {
        let angle = f64::from(step) / f64::from(steps) * std::f64::consts::TAU;
        for grow in [0.0, 1.0, 2.0] {
            let at = [
                centre[0] + (radius + grow) * angle.cos(),
                centre[1] + (radius + grow) * angle.sin(),
            ];
            if at[0] < 0.0 || at[1] < 0.0 {
                continue;
            }
            let (x, y) = (to_len(at[0] + 1.0) - 1, to_len(at[1] + 1.0) - 1);
            if x < w && y < h && let Some(slot) = grid.get_mut(y * w + x) {
                *slot = NEW_LINE.map(f64::from);
            }
        }
    }
}

fn to_byte(value: f64) -> u8 {
    u8::try_from(to_len(value.clamp(0.0, 255.0) + 1.0) - 1).unwrap_or(255)
}

pub(super) fn encode(data: &[u8], size: [usize; 2]) -> Result<Vec<u8>, PaperError> {
    let failed = |err: png::EncodingError| PaperError::Write(format!("the picture cannot be written: {err}"));
    let mut out = Vec::new();
    let wide = u32::try_from(size[0]).unwrap_or(1);
    let tall = u32::try_from(size[1]).unwrap_or(1);
    let mut encoder = png::Encoder::new(&mut out, wide, tall);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(data).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{Camera, Layer, SUPER, paint};
    use arc_kernel::solid::V3;

    #[test]
    fn occluded_new_part_stays_behind_wall_with_dashed_blue_edges() {
        let size = [20_usize, 20];
        let count = size[0] * size[1];
        let cam = Camera {
            right: V3::X,
            up: V3::Y,
            towards: V3::Z,
            left: 0.0,
            top: 0.0,
            scale: 1.0,
            size: [size[0] / SUPER, size[1] / SUPER],
        };
        let layer = Layer {
            depth: vec![10.0; count],
            key: vec![1; count],
            shade: vec![1.0; count],
            fresh: vec![false; count],
            size,
        };
        let mut ghost = Layer::new(size);
        for y in 4..16 {
            for x in 4..16 {
                let at = y * size[0] + x;
                if let Some(slot) = ghost.key.get_mut(at) {
                    *slot = 2;
                }
                if let Some(slot) = ghost.depth.get_mut(at) {
                    *slot = 1.0;
                }
                if let Some(slot) = ghost.shade.get_mut(at) {
                    *slot = 1.0;
                }
                if let Some(slot) = ghost.fresh.get_mut(at) {
                    *slot = true;
                }
            }
        }
        let rgb = paint(&layer, &ghost, None, &cam);
        let pixel = |x: usize, y: usize| {
            let at = (y * cam.size[0] + x) * 3;
            [
                rgb.get(at).copied().unwrap_or(0),
                rgb.get(at + 1).copied().unwrap_or(0),
                rgb.get(at + 2).copied().unwrap_or(0),
            ]
        };
        let interior = pixel(5, 5);
        assert_eq!(interior[0], interior[1], "interior behind wall must stay grey: {interior:?}");
        assert_eq!(interior[1], interior[2], "interior behind wall must stay grey: {interior:?}");
        let mut saw_blue = false;
        for y in 0..cam.size[1] {
            for x in 0..cam.size[0] {
                let p = pixel(x, y);
                if p[2] > p[0] + 10 {
                    saw_blue = true;
                }
            }
        }
        assert!(saw_blue, "occluded edge must show dashed blue x-ray pixels");
    }
}
