use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointForce {
    pub label: String,
    pub position_m: [f64; 3],
    pub force_n: [f64; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Moment3 {
    pub label: String,
    pub moment_nm: [f64; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EquilibriumReport {
    pub passed: bool,
    pub force_balanced: bool,
    pub moment_balanced: bool,
    pub force_residual_n: [f64; 3],
    pub moment_residual_nm: [f64; 3],
    pub force_residual_norm_n: f64,
    pub moment_residual_norm_nm: f64,
    pub tol_n: f64,
    pub tol_nm: f64,
    pub force_count: usize,
    pub moment_count: usize,
    pub reason: Option<String>,
}

#[derive(Default)]
struct NeumaierVec3 {
    sum: [f64; 3],
    comp: [f64; 3],
}

impl NeumaierVec3 {
    fn add(&mut self, value: [f64; 3]) {
        for ((s, c), v) in self.sum.iter_mut().zip(self.comp.iter_mut()).zip(value) {
            let t = *s + v;
            if s.abs() >= v.abs() {
                *c += (*s - t) + v;
            } else {
                *c += (v - t) + *s;
            }
            *s = t;
        }
    }

    fn finish(self) -> [f64; 3] {
        [
            self.sum[0] + self.comp[0],
            self.sum[1] + self.comp[1],
            self.sum[2] + self.comp[2],
        ]
    }
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm3(v: [f64; 3]) -> f64 {
    v[0].hypot(v[1]).hypot(v[2])
}

fn all_finite3(v: [f64; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

fn fail_report(
    forces: &[PointForce],
    moments: &[Moment3],
    tol_n: f64,
    tol_nm: f64,
    reason: String,
) -> EquilibriumReport {
    EquilibriumReport {
        passed: false,
        force_balanced: false,
        moment_balanced: false,
        force_residual_n: [0.0; 3],
        moment_residual_nm: [0.0; 3],
        force_residual_norm_n: f64::NAN,
        moment_residual_norm_nm: f64::NAN,
        tol_n,
        tol_nm,
        force_count: forces.len(),
        moment_count: moments.len(),
        reason: Some(reason),
    }
}

#[must_use]
pub fn prove_equilibrium(
    forces: &[PointForce],
    moments: &[Moment3],
    tol_n: f64,
    tol_nm: f64,
) -> EquilibriumReport {
    if !tol_n.is_finite() || tol_n < 0.0 {
        return fail_report(
            forces,
            moments,
            tol_n,
            tol_nm,
            "force tolerance must be finite and non-negative".to_owned(),
        );
    }
    if !tol_nm.is_finite() || tol_nm < 0.0 {
        return fail_report(
            forces,
            moments,
            tol_n,
            tol_nm,
            "moment tolerance must be finite and non-negative".to_owned(),
        );
    }
    if forces.is_empty() && moments.is_empty() {
        return fail_report(
            forces,
            moments,
            tol_n,
            tol_nm,
            "equilibrium proof requires at least one force or moment".to_owned(),
        );
    }

    let mut sum_f = NeumaierVec3::default();
    let mut sum_m = NeumaierVec3::default();

    for pf in forces {
        if !all_finite3(pf.position_m) || !all_finite3(pf.force_n) {
            return fail_report(
                forces,
                moments,
                tol_n,
                tol_nm,
                format!("non-finite force or position on `{}`", pf.label),
            );
        }
        sum_f.add(pf.force_n);
        sum_m.add(cross3(pf.position_m, pf.force_n));
    }

    for mom in moments {
        if !all_finite3(mom.moment_nm) {
            return fail_report(
                forces,
                moments,
                tol_n,
                tol_nm,
                format!("non-finite moment on `{}`", mom.label),
            );
        }
        sum_m.add(mom.moment_nm);
    }

    let force_residual_n = sum_f.finish();
    let moment_residual_nm = sum_m.finish();
    let force_residual_norm_n = norm3(force_residual_n);
    let moment_residual_norm_nm = norm3(moment_residual_nm);
    let force_balanced = force_residual_norm_n.is_finite() && force_residual_norm_n <= tol_n;
    let moment_balanced = moment_residual_norm_nm.is_finite() && moment_residual_norm_nm <= tol_nm;
    let passed = force_balanced && moment_balanced;

    let reason = if passed {
        None
    } else if !force_balanced && !moment_balanced {
        Some(format!(
            "force residual {force_residual_norm_n:.6} N > {tol_n:.6} N and moment residual {moment_residual_norm_nm:.6} N*m > {tol_nm:.6} N*m"
        ))
    } else if !force_balanced {
        Some(format!(
            "force residual {force_residual_norm_n:.6} N > {tol_n:.6} N"
        ))
    } else {
        Some(format!(
            "moment residual {moment_residual_norm_nm:.6} N*m > {tol_nm:.6} N*m"
        ))
    };

    EquilibriumReport {
        passed,
        force_balanced,
        moment_balanced,
        force_residual_n,
        moment_residual_nm,
        force_residual_norm_n,
        moment_residual_norm_nm,
        tol_n,
        tol_nm,
        force_count: forces.len(),
        moment_count: moments.len(),
        reason,
    }
}
