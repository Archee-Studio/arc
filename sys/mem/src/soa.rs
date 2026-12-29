use crate::error::MemError;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SoaScalar {
    values: Vec<f64>,
}

impl SoaScalar {
    #[must_use]
    pub const fn new() -> Self {
        Self { values: Vec::new() }
    }

    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            values: Vec::with_capacity(capacity),
        }
    }

    #[must_use]
    pub fn filled(len: usize, value: f64) -> Self {
        Self {
            values: vec![value; len],
        }
    }

    #[must_use]
    pub fn from_vec(values: Vec<f64>) -> Self {
        Self { values }
    }

    pub fn push(&mut self, value: f64) {
        self.values.push(value);
    }

    #[must_use]
    pub fn get(&self, index: usize) -> Option<f64> {
        self.values.get(index).copied()
    }

    pub fn set(&mut self, index: usize, value: f64) -> Result<(), MemError> {
        let len = self.values.len();
        let cell = self
            .values
            .get_mut(index)
            .ok_or(MemError::IndexOutOfBounds { index, len })?;
        *cell = value;
        Ok(())
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn clear(&mut self) {
        self.values.clear();
    }

    #[must_use]
    pub fn as_slice(&self) -> &[f64] {
        &self.values
    }

    #[must_use]
    pub fn as_mut_slice(&mut self) -> &mut [f64] {
        &mut self.values
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SoaVec3 {
    xs: Vec<f64>,
    ys: Vec<f64>,
    zs: Vec<f64>,
}

impl SoaVec3 {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            xs: Vec::new(),
            ys: Vec::new(),
            zs: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            xs: Vec::with_capacity(capacity),
            ys: Vec::with_capacity(capacity),
            zs: Vec::with_capacity(capacity),
        }
    }

    pub fn from_vecs(xs: Vec<f64>, ys: Vec<f64>, zs: Vec<f64>) -> Result<Self, MemError> {
        let expected = xs.len();
        if ys.len() != expected {
            return Err(MemError::SoaLengthMismatch {
                expected,
                found: ys.len(),
            });
        }
        if zs.len() != expected {
            return Err(MemError::SoaLengthMismatch {
                expected,
                found: zs.len(),
            });
        }
        Ok(Self { xs, ys, zs })
    }

    pub fn from_slices(xs: &[f64], ys: &[f64], zs: &[f64]) -> Result<Self, MemError> {
        Self::from_vecs(xs.to_vec(), ys.to_vec(), zs.to_vec())
    }

    pub fn push(&mut self, x: f64, y: f64, z: f64) {
        self.xs.push(x);
        self.ys.push(y);
        self.zs.push(z);
    }

    pub fn push_array(&mut self, value: [f64; 3]) {
        let [x, y, z] = value;
        self.push(x, y, z);
    }

    #[must_use]
    pub fn get(&self, index: usize) -> Option<[f64; 3]> {
        let x = *self.xs.get(index)?;
        let y = *self.ys.get(index)?;
        let z = *self.zs.get(index)?;
        Some([x, y, z])
    }

    pub fn set(&mut self, index: usize, value: [f64; 3]) -> Result<(), MemError> {
        let len = self.xs.len();
        let x = self
            .xs
            .get_mut(index)
            .ok_or(MemError::IndexOutOfBounds { index, len })?;
        let y = self
            .ys
            .get_mut(index)
            .ok_or(MemError::IndexOutOfBounds { index, len })?;
        let z = self
            .zs
            .get_mut(index)
            .ok_or(MemError::IndexOutOfBounds { index, len })?;
        let [vx, vy, vz] = value;
        *x = vx;
        *y = vy;
        *z = vz;
        Ok(())
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.xs.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.xs.is_empty()
    }

    pub fn reserve(&mut self, additional: usize) {
        self.xs.reserve(additional);
        self.ys.reserve(additional);
        self.zs.reserve(additional);
    }

    pub fn clear(&mut self) {
        self.xs.clear();
        self.ys.clear();
        self.zs.clear();
    }

    #[must_use]
    pub fn xs(&self) -> &[f64] {
        &self.xs
    }

    #[must_use]
    pub fn ys(&self) -> &[f64] {
        &self.ys
    }

    #[must_use]
    pub fn zs(&self) -> &[f64] {
        &self.zs
    }

    #[must_use]
    pub fn xs_mut(&mut self) -> &mut [f64] {
        &mut self.xs
    }

    #[must_use]
    pub fn ys_mut(&mut self) -> &mut [f64] {
        &mut self.ys
    }

    #[must_use]
    pub fn zs_mut(&mut self) -> &mut [f64] {
        &mut self.zs
    }

    #[must_use]
    pub fn parts(&self) -> (&[f64], &[f64], &[f64]) {
        (&self.xs, &self.ys, &self.zs)
    }

    #[must_use]
    pub fn parts_mut(&mut self) -> (&mut [f64], &mut [f64], &mut [f64]) {
        (&mut self.xs, &mut self.ys, &mut self.zs)
    }
}
