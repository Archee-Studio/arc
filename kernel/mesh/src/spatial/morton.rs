pub(crate) fn normalize_coord(val: f64, min: f64, span: f64) -> f64 {
    if span <= 1e-12 {
        0.5
    } else {
        ((val - min) / span).clamp(0.0, 1.0)
    }
}

fn expand_bits(v: u32) -> u32 {
    let mut x = v & 0x0000_03ff;
    x = (x | (x << 16)) & 0x0300_00ff;
    x = (x | (x << 8)) & 0x0300_f00f;
    x = (x | (x << 4)) & 0x030c_30c3;
    x = (x | (x << 2)) & 0x0924_9249;
    x
}

pub(crate) fn morton_3d(nx: f64, ny: f64, nz: f64) -> u32 {
    let q = |v: f64| -> u32 {
        let scaled = (v * 1023.0).clamp(0.0, 1023.0).round();
        let mut lo = 0_u32;
        let mut hi = 1023_u32;
        while lo < hi {
            let mid = lo + (hi - lo).div_ceil(2);
            if f64::from(mid) <= scaled {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        lo
    };
    let xx = expand_bits(q(nx));
    let yy = expand_bits(q(ny));
    let zz = expand_bits(q(nz));
    (xx << 2) | (yy << 1) | zz
}

pub(crate) fn common_prefix(codes: &[u32], i: usize, j: usize) -> i32 {
    let (Some(&ci), Some(&cj)) = (codes.get(i), codes.get(j)) else {
        return -1;
    };
    if ci != cj {
        i32::try_from((ci ^ cj).leading_zeros()).unwrap_or(0)
    } else {
        let idx_xor = i ^ j;
        32 + i32::try_from(idx_xor.leading_zeros()).unwrap_or(0)
    }
}

pub(crate) fn determine_range(codes: &[u32], i: usize) -> (usize, usize) {
    let n = codes.len();
    if i == 0 {
        return (0, n - 1);
    }
    let left_prefix = common_prefix(codes, i, i - 1);
    let right_prefix = common_prefix(codes, i, i + 1);
    let dir: isize = if right_prefix > left_prefix { 1 } else { -1 };
    let min_prefix = left_prefix.min(right_prefix);

    let mut l_max = 2_usize;
    loop {
        let probe = if dir > 0 {
            i.saturating_add(l_max)
        } else {
            if l_max > i {
                break;
            }
            i - l_max
        };
        if probe >= n || common_prefix(codes, i, probe) <= min_prefix {
            break;
        }
        l_max *= 2;
    }

    let mut l = 0_usize;
    let mut t = l_max / 2;
    while t >= 1 {
        let offset = l + t;
        let probe = if dir > 0 {
            i.checked_add(offset)
        } else {
            i.checked_sub(offset)
        };
        if let Some(p) = probe
            && p < n
            && common_prefix(codes, i, p) > min_prefix
        {
            l = offset;
        }
        t /= 2;
    }

    let j = if dir > 0 { i + l } else { i - l };
    if i <= j { (i, j) } else { (j, i) }
}

pub(crate) fn find_split(codes: &[u32], first: usize, last: usize) -> usize {
    let common = common_prefix(codes, first, last);
    let mut split = first;
    let mut step = last - first;
    loop {
        step = step.div_ceil(2);
        let new_split = split + step;
        if new_split < last && common_prefix(codes, first, new_split) > common {
            split = new_split;
        }
        if step <= 1 {
            break;
        }
    }
    split
}
