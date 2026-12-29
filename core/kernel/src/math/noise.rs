use crate::math::rand::Pcg32;

const CURL_Y_OX: f64 = 31.341;
const CURL_Y_OY: f64 = 17.719;
const CURL_Y_OZ: f64 = 53.193;

const CURL_Z_OX: f64 = 71.823;
const CURL_Z_OY: f64 = 43.467;
const CURL_Z_OZ: f64 = 19.289;

fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + t * (b - a)
}

fn hash_to_unit(h: u8) -> f64 {
    ((f64::from(h) / 255.0) * 2.0 - 1.0).clamp(-1.0, 1.0)
}

fn floor_mod_256(coord: f64) -> (usize, f64) {
    let fl = coord.floor();
    let frac = (coord - fl).clamp(0.0, 1.0);
    let mut rem = fl.rem_euclid(256.0);
    if !(0.0..256.0).contains(&rem) {
        rem = 0.0;
    }
    let mut idx = 0_usize;
    let mut bit = 128_usize;
    let mut step = 128.0_f64;
    while bit > 0 {
        if rem >= step {
            rem -= step;
            idx |= bit;
        }
        bit >>= 1;
        step *= 0.5;
    }
    (idx & 255, frac)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoiseField {
    seed: u64,
    perm: [u8; 512],
}

impl NoiseField {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut base = [0_u8; 256];
        for (idx, slot) in base.iter_mut().enumerate() {
            *slot = u8::try_from(idx).unwrap_or(0);
        }
        let mut rng = Pcg32::new(seed);
        rng.shuffle(&mut base);
        let mut perm = [0_u8; 512];
        for (idx, &val) in base.iter().enumerate() {
            if let Some(slot) = perm.get_mut(idx) {
                *slot = val;
            }
            if let Some(slot) = perm.get_mut(idx.saturating_add(256)) {
                *slot = val;
            }
        }
        Self { seed, perm }
    }

    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    fn perm_u8(&self, index: usize) -> u8 {
        self.perm.get(index & 511).copied().unwrap_or(0)
    }

    fn hash_2d(&self, xi: usize, yi: usize) -> f64 {
        let a = usize::from(self.perm_u8(xi));
        hash_to_unit(self.perm_u8(a + yi))
    }

    fn hash_3d(&self, xi: usize, yi: usize, zi: usize) -> f64 {
        let a = usize::from(self.perm_u8(xi));
        let b = usize::from(self.perm_u8(a + yi));
        hash_to_unit(self.perm_u8(b + zi))
    }

    #[must_use]
    pub fn value_2d(&self, x: f64, y: f64) -> f64 {
        if !x.is_finite() || !y.is_finite() {
            return 0.0;
        }
        let (xi, fx) = floor_mod_256(x);
        let (yi, fy) = floor_mod_256(y);
        let xi1 = (xi + 1) & 255;
        let yi1 = (yi + 1) & 255;
        let u = fade(fx);
        let v = fade(fy);

        let c00 = self.hash_2d(xi, yi);
        let c10 = self.hash_2d(xi1, yi);
        let c01 = self.hash_2d(xi, yi1);
        let c11 = self.hash_2d(xi1, yi1);

        let nx0 = lerp(c00, c10, u);
        let nx1 = lerp(c01, c11, u);
        lerp(nx0, nx1, v).clamp(-1.0, 1.0)
    }

    #[must_use]
    pub fn value_3d(&self, x: f64, y: f64, z: f64) -> f64 {
        if !x.is_finite() || !y.is_finite() || !z.is_finite() {
            return 0.0;
        }
        let (xi, fx) = floor_mod_256(x);
        let (yi, fy) = floor_mod_256(y);
        let (zi, fz) = floor_mod_256(z);
        let xi1 = (xi + 1) & 255;
        let yi1 = (yi + 1) & 255;
        let zi1 = (zi + 1) & 255;
        let u = fade(fx);
        let v = fade(fy);
        let w = fade(fz);

        let c000 = self.hash_3d(xi, yi, zi);
        let c100 = self.hash_3d(xi1, yi, zi);
        let c010 = self.hash_3d(xi, yi1, zi);
        let c110 = self.hash_3d(xi1, yi1, zi);
        let c001 = self.hash_3d(xi, yi, zi1);
        let c101 = self.hash_3d(xi1, yi, zi1);
        let c011 = self.hash_3d(xi, yi1, zi1);
        let c111 = self.hash_3d(xi1, yi1, zi1);

        let nx00 = lerp(c000, c100, u);
        let nx10 = lerp(c010, c110, u);
        let nx01 = lerp(c001, c101, u);
        let nx11 = lerp(c011, c111, u);
        let nxy0 = lerp(nx00, nx10, v);
        let nxy1 = lerp(nx01, nx11, v);
        lerp(nxy0, nxy1, w).clamp(-1.0, 1.0)
    }

    #[must_use]
    pub fn fbm_2d(&self, x: f64, y: f64, octaves: u32, lacunarity: f64, gain: f64) -> f64 {
        if octaves == 0
            || !x.is_finite()
            || !y.is_finite()
            || !lacunarity.is_finite()
            || !gain.is_finite()
        {
            return 0.0;
        }
        let mut freq = 1.0_f64;
        let mut amp = 1.0_f64;
        let mut sum = 0.0_f64;
        let mut norm = 0.0_f64;
        for _ in 0..octaves {
            if !freq.is_finite() || !amp.is_finite() || amp == 0.0 {
                break;
            }
            let sx = x * freq;
            let sy = y * freq;
            if !sx.is_finite() || !sy.is_finite() {
                break;
            }
            sum += amp * self.value_2d(sx, sy);
            norm += amp.abs();
            freq *= lacunarity;
            amp *= gain;
        }
        if norm <= 0.0 || !norm.is_finite() || !sum.is_finite() {
            return 0.0;
        }
        (sum / norm).clamp(-1.0, 1.0)
    }

    #[must_use]
    pub fn fbm_3d(
        &self,
        x: f64,
        y: f64,
        z: f64,
        octaves: u32,
        lacunarity: f64,
        gain: f64,
    ) -> f64 {
        if octaves == 0
            || !x.is_finite()
            || !y.is_finite()
            || !z.is_finite()
            || !lacunarity.is_finite()
            || !gain.is_finite()
        {
            return 0.0;
        }
        let mut freq = 1.0_f64;
        let mut amp = 1.0_f64;
        let mut sum = 0.0_f64;
        let mut norm = 0.0_f64;
        for _ in 0..octaves {
            if !freq.is_finite() || !amp.is_finite() || amp == 0.0 {
                break;
            }
            let sx = x * freq;
            let sy = y * freq;
            let sz = z * freq;
            if !sx.is_finite() || !sy.is_finite() || !sz.is_finite() {
                break;
            }
            sum += amp * self.value_3d(sx, sy, sz);
            norm += amp.abs();
            freq *= lacunarity;
            amp *= gain;
        }
        if norm <= 0.0 || !norm.is_finite() || !sum.is_finite() {
            return 0.0;
        }
        (sum / norm).clamp(-1.0, 1.0)
    }

    fn potential_x(&self, x: f64, y: f64, z: f64) -> f64 {
        self.value_3d(x, y, z)
    }

    fn potential_y(&self, x: f64, y: f64, z: f64) -> f64 {
        self.value_3d(x + CURL_Y_OX, y + CURL_Y_OY, z + CURL_Y_OZ)
    }

    fn potential_z(&self, x: f64, y: f64, z: f64) -> f64 {
        self.value_3d(x + CURL_Z_OX, y + CURL_Z_OY, z + CURL_Z_OZ)
    }

    #[must_use]
    pub fn curl_3d(&self, x: f64, y: f64, z: f64, eps: f64) -> [f64; 3] {
        if !x.is_finite() || !y.is_finite() || !z.is_finite() || !eps.is_finite() || eps <= 0.0 {
            return [0.0, 0.0, 0.0];
        }
        let inv_2h = 0.5 / eps;
        if !inv_2h.is_finite() {
            return [0.0, 0.0, 0.0];
        }
        let d_pz_dy = (self.potential_z(x, y + eps, z) - self.potential_z(x, y - eps, z)) * inv_2h;
        let d_py_dz = (self.potential_y(x, y, z + eps) - self.potential_y(x, y, z - eps)) * inv_2h;
        let d_px_dz = (self.potential_x(x, y, z + eps) - self.potential_x(x, y, z - eps)) * inv_2h;
        let d_pz_dx = (self.potential_z(x + eps, y, z) - self.potential_z(x - eps, y, z)) * inv_2h;
        let d_py_dx = (self.potential_y(x + eps, y, z) - self.potential_y(x - eps, y, z)) * inv_2h;
        let d_px_dy = (self.potential_x(x, y + eps, z) - self.potential_x(x, y - eps, z)) * inv_2h;

        let cx = d_pz_dy - d_py_dz;
        let cy = d_px_dz - d_pz_dx;
        let cz = d_py_dx - d_px_dy;
        if cx.is_finite() && cy.is_finite() && cz.is_finite() {
            [cx, cy, cz]
        } else {
            [0.0, 0.0, 0.0]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::NoiseField;

    #[test]
    fn noise_determinism_and_seed_distinctness() {
        let a = NoiseField::new(0x5eed_1234);
        let b = NoiseField::new(0x5eed_1234);
        let c = NoiseField::new(0x5eed_1235);
        assert_eq!(a.seed(), 0x5eed_1234);
        assert_eq!(a, b);
        assert_ne!(a, c);

        let mut differs_2d = false;
        let mut differs_3d = false;
        for i in -8_i32..=8_i32 {
            let x = f64::from(i) * 0.37;
            let y = f64::from(i) * -0.53 + 1.2;
            let z = f64::from(i) * 0.29 - 2.4;

            let v2a = a.value_2d(x, y);
            let v2b = b.value_2d(x, y);
            let v2c = c.value_2d(x, y);
            assert_eq!(v2a.to_bits(), v2b.to_bits());
            if v2a.to_bits() != v2c.to_bits() {
                differs_2d = true;
            }

            let v3a = a.value_3d(x, y, z);
            let v3b = b.value_3d(x, y, z);
            let v3c = c.value_3d(x, y, z);
            assert_eq!(v3a.to_bits(), v3b.to_bits());
            if v3a.to_bits() != v3c.to_bits() {
                differs_3d = true;
            }

            assert_eq!(
                a.fbm_2d(x, y, 4, 2.0, 0.5).to_bits(),
                b.fbm_2d(x, y, 4, 2.0, 0.5).to_bits()
            );
            assert_eq!(
                a.fbm_3d(x, y, z, 4, 2.0, 0.5).to_bits(),
                b.fbm_3d(x, y, z, 4, 2.0, 0.5).to_bits()
            );
            let ca = a.curl_3d(x, y, z, 1e-4);
            let cb = b.curl_3d(x, y, z, 1e-4);
            assert_eq!(ca.map(f64::to_bits), cb.map(f64::to_bits));
        }
        assert!(differs_2d);
        assert!(differs_3d);
    }

    #[test]
    fn noise_bounds_and_non_finite_safety() {
        let field = NoiseField::new(77);
        for ix in -10_i32..=10_i32 {
            for iy in -10_i32..=10_i32 {
                let x = f64::from(ix) * 0.73 - 12.1;
                let y = f64::from(iy) * 0.61 + 255.8;
                let z = f64::from(ix + iy) * 0.41 - 512.3;

                let v2 = field.value_2d(x, y);
                assert!((-1.0..=1.0).contains(&v2));
                let v3 = field.value_3d(x, y, z);
                assert!((-1.0..=1.0).contains(&v3));
                let f2 = field.fbm_2d(x, y, 5, 2.0, 0.5);
                assert!((-1.0..=1.0).contains(&f2));
                let f3 = field.fbm_3d(x, y, z, 5, 2.0, 0.5);
                assert!((-1.0..=1.0).contains(&f3));
            }
        }
        assert_eq!(field.value_2d(f64::NAN, 0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(
            field.value_3d(0.0, f64::INFINITY, 0.0).to_bits(),
            0.0_f64.to_bits()
        );
        assert_eq!(
            field.fbm_2d(1.0, 2.0, 0, 2.0, 0.5).to_bits(),
            0.0_f64.to_bits()
        );
        assert_eq!(
            field.fbm_3d(1.0, 2.0, 3.0, 0, 2.0, 0.5).to_bits(),
            0.0_f64.to_bits()
        );
        assert_eq!(
            field.curl_3d(1.0, 2.0, 3.0, 0.0).map(f64::to_bits),
            [0.0_f64.to_bits(); 3]
        );
    }

    #[test]
    fn noise_spatial_continuity_across_boundaries() {
        let field = NoiseField::new(2026);
        let delta = 1e-4_f64;
        let anchors = [-256.0, -1.0, 0.0, 0.5, 1.0, 255.0, 256.0];
        for &ax in &anchors {
            for &ay in &anchors {
                let v2_lo = field.value_2d(ax - delta, ay - delta);
                let v2_mid = field.value_2d(ax, ay);
                let v2_hi = field.value_2d(ax + delta, ay + delta);
                assert!((v2_mid - v2_lo).abs() < 1e-2);
                assert!((v2_hi - v2_mid).abs() < 1e-2);

                let v3_lo = field.value_3d(ax - delta, ay - delta, ax - delta);
                let v3_mid = field.value_3d(ax, ay, ax);
                let v3_hi = field.value_3d(ax + delta, ay + delta, ax + delta);
                assert!((v3_mid - v3_lo).abs() < 1e-2);
                assert!((v3_hi - v3_mid).abs() < 1e-2);
            }
        }
    }

    #[test]
    fn curl_3d_is_divergence_free_and_nontrivial() {
        let field = NoiseField::new(0xabcd_ef01);
        let eps = 1e-4_f64;
        let dh = 2e-4_f64;
        let mut max_speed = 0.0_f64;
        for ix in 0_i32..4_i32 {
            for iy in 0_i32..4_i32 {
                for iz in 0_i32..4_i32 {
                    let x = f64::from(ix) * 0.63 + 0.27;
                    let y = f64::from(iy) * 0.71 - 1.35;
                    let z = f64::from(iz) * 0.59 + 2.18;

                    let [vx, vy, vz] = field.curl_3d(x, y, z, eps);
                    assert!(vx.is_finite() && vy.is_finite() && vz.is_finite());
                    let speed = (vx * vx + vy * vy + vz * vz).sqrt();
                    if speed > max_speed {
                        max_speed = speed;
                    }

                    let [vx_p, _, _] = field.curl_3d(x + dh, y, z, eps);
                    let [vx_m, _, _] = field.curl_3d(x - dh, y, z, eps);
                    let [_, vy_p, _] = field.curl_3d(x, y + dh, z, eps);
                    let [_, vy_m, _] = field.curl_3d(x, y - dh, z, eps);
                    let [_, _, vz_p] = field.curl_3d(x, y, z + dh, eps);
                    let [_, _, vz_m] = field.curl_3d(x, y, z - dh, eps);
                    let div = (vx_p - vx_m + vy_p - vy_m + vz_p - vz_m) / (2.0 * dh);
                    assert!(div.abs() < 1e-4);
                }
            }
        }
        assert!(max_speed > 0.1);
    }
}
