use crate::error::SimError;

pub const EQUILIBRIUM_TOL: f64 = 1e-4;
pub const RESIDUAL_FLOOR: f64 = 1e-12;
const GCI_SAFETY_FACTOR: f64 = 1.25;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResidualCert {
    pub force_residual: f64,
    pub moment_residual: Option<f64>,
    pub thermal_residual: Option<f64>,
    pub gci_fine: Option<f64>,
    pub refinement_ratio: Option<f64>,
    pub sealed_ok: bool,
}

#[must_use]
pub fn vec3_norm(v: [f64; 3]) -> f64 {
    v[0].hypot(v[1]).hypot(v[2])
}

fn check_vec3_finite(field: &'static str, v: [f64; 3]) -> Result<(), SimError> {
    for &c in &v {
        if !c.is_finite() {
            return Err(SimError::NonFinite { field, value: c });
        }
    }
    Ok(())
}

fn relative_vec3_residual(
    react_field: &'static str,
    ext_field: &'static str,
    react: [f64; 3],
    ext: [f64; 3],
) -> Result<f64, SimError> {
    check_vec3_finite(react_field, react)?;
    check_vec3_finite(ext_field, ext)?;
    let imbalanced = [react[0] + ext[0], react[1] + ext[1], react[2] + ext[2]];
    let num = vec3_norm(imbalanced);
    let den = vec3_norm(ext).max(RESIDUAL_FLOOR);
    let res = num / den;
    if !res.is_finite() {
        return Err(SimError::InvalidOutput {
            backend: "calculix",
            detail: format!("non-finite equilibrium residual for {react_field}/{ext_field}"),
        });
    }
    Ok(res)
}

pub fn force_residual(rf_sum: [f64; 3], f_ext: [f64; 3]) -> Result<f64, SimError> {
    relative_vec3_residual("rf_sum", "f_ext", rf_sum, f_ext)
}

pub fn moment_residual(rm_sum: [f64; 3], m_ext: [f64; 3]) -> Result<f64, SimError> {
    relative_vec3_residual("rm_sum", "m_ext", rm_sum, m_ext)
}

pub fn thermal_residual(q_in: f64, q_out: f64) -> Result<f64, SimError> {
    if !q_in.is_finite() {
        return Err(SimError::NonFinite { field: "q_in", value: q_in });
    }
    if !q_out.is_finite() {
        return Err(SimError::NonFinite { field: "q_out", value: q_out });
    }
    let res = (q_in - q_out).abs() / q_in.abs().max(RESIDUAL_FLOOR);
    if !res.is_finite() {
        return Err(SimError::InvalidOutput {
            backend: "calculix",
            detail: "non-finite thermal energy balance residual".to_owned(),
        });
    }
    Ok(res)
}

impl ResidualCert {
    pub fn certify_static(
        rf_sum: [f64; 3],
        f_ext: [f64; 3],
        rm_sum: Option<[f64; 3]>,
        m_ext: Option<[f64; 3]>,
    ) -> Result<Self, SimError> {
        let f_res = force_residual(rf_sum, f_ext)?;
        if f_res > EQUILIBRIUM_TOL {
            return Err(SimError::InvalidOutput {
                backend: "calculix",
                detail: format!(
                    "force equilibrium failed: residual {f_res:.3e} exceeds {EQUILIBRIUM_TOL:.1e} (rf_sum={rf_sum:?}, f_ext={f_ext:?})"
                ),
            });
        }
        let m_res = match (rm_sum, m_ext) {
            (Some(rm), Some(m)) => {
                let res = moment_residual(rm, m)?;
                if res > EQUILIBRIUM_TOL {
                    return Err(SimError::InvalidOutput {
                        backend: "calculix",
                        detail: format!(
                            "moment equilibrium failed: residual {res:.3e} exceeds {EQUILIBRIUM_TOL:.1e} (rm_sum={rm:?}, m_ext={m:?})"
                        ),
                    });
                }
                Some(res)
            }
            (None, None) => None,
            _ => {
                return Err(SimError::InvalidSpec {
                    field: "moment_equilibrium",
                    detail: "rm_sum and m_ext must both be provided or both omitted".to_owned(),
                });
            }
        };
        Ok(Self {
            force_residual: f_res,
            moment_residual: m_res,
            thermal_residual: None,
            gci_fine: None,
            refinement_ratio: None,
            sealed_ok: true,
        })
    }

    pub fn certify_static_force_only(
        rf_sum: [f64; 3],
        f_ext: [f64; 3],
    ) -> Result<Self, SimError> {
        Self::certify_static(rf_sum, f_ext, None, None)
    }

    pub fn certify_thermal(q_in: f64, q_out: f64) -> Result<Self, SimError> {
        let t_res = thermal_residual(q_in, q_out)?;
        if t_res > EQUILIBRIUM_TOL {
            return Err(SimError::InvalidOutput {
                backend: "calculix",
                detail: format!(
                    "thermal balance failed: residual {t_res:.3e} exceeds {EQUILIBRIUM_TOL:.1e} (q_in={q_in}, q_out={q_out})"
                ),
            });
        }
        Ok(Self {
            force_residual: 0.0,
            moment_residual: None,
            thermal_residual: Some(t_res),
            gci_fine: None,
            refinement_ratio: None,
            sealed_ok: true,
        })
    }

    pub fn with_gci(
        mut self,
        fine_val: f64,
        coarse_val: f64,
        refinement_ratio: f64,
        order: f64,
    ) -> Result<Self, SimError> {
        for (field, v) in [
            ("gci.fine_val", fine_val),
            ("gci.coarse_val", coarse_val),
            ("gci.refinement_ratio", refinement_ratio),
            ("gci.order", order),
        ] {
            if !v.is_finite() {
                return Err(SimError::NonFinite { field, value: v });
            }
        }
        if refinement_ratio <= 1.0 {
            return Err(SimError::InvalidSpec {
                field: "gci.refinement_ratio",
                detail: format!("must be > 1.0, got {refinement_ratio}"),
            });
        }
        if order <= 0.0 {
            return Err(SimError::InvalidSpec {
                field: "gci.order",
                detail: format!("must be > 0.0, got {order}"),
            });
        }
        let denom = refinement_ratio.powf(order) - 1.0;
        let rel_change = (fine_val - coarse_val).abs() / fine_val.abs().max(RESIDUAL_FLOOR);
        let gci = GCI_SAFETY_FACTOR * rel_change / denom;
        if !gci.is_finite() {
            return Err(SimError::InvalidOutput {
                backend: "calculix",
                detail: "computed GCI is non-finite".to_owned(),
            });
        }
        self.gci_fine = Some(gci);
        self.refinement_ratio = Some(refinement_ratio);
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shaft3_equilibrium_certificate_passes() {
        let f_ext = [0.0, 4756.0, -1731.0];
        let rf_sum = [0.0, -4756.0001, 1731.0];
        let m_ext = [0.9, 433_478.71, 1_191_027.45];
        let rm_sum = [-0.9, -433_478.71, -1_191_027.49];

        let cert_res = ResidualCert::certify_static(rf_sum, f_ext, Some(rm_sum), Some(m_ext));
        assert!(cert_res.is_ok());
        let Ok(cert) = cert_res else { return };
        assert!(cert.sealed_ok);
        assert!(cert.force_residual < 1e-7);
        assert!(cert.moment_residual.is_some());
        if let Some(m_res) = cert.moment_residual {
            assert!(m_res < 1e-7);
        }
        assert!(cert.thermal_residual.is_none());

        let gci_res = cert.with_gci(78.34, 73.91, 1.8, 2.0);
        assert!(gci_res.is_ok());
        let Ok(with_gci) = gci_res else { return };
        assert!(with_gci.gci_fine.is_some());
        if let Some(gci) = with_gci.gci_fine {
            assert!(gci > 0.0 && gci < 0.05);
        }
        assert_eq!(with_gci.refinement_ratio, Some(1.8));
    }

    #[test]
    fn rejects_unbalanced_force_and_moment() {
        let f_ext = [0.0, 4756.0, -1731.0];
        let bad_rf = [0.0, -4755.0, 1731.0];
        assert!(matches!(
            ResidualCert::certify_static_force_only(bad_rf, f_ext),
            Err(SimError::InvalidOutput { backend: "calculix", .. })
        ));

        let good_rf = [0.0, -4756.0, 1731.0];
        let m_ext = [0.9, 433_478.71, 1_191_027.45];
        let bad_rm = [-0.9, -433_200.0, -1_191_027.45];
        assert!(matches!(
            ResidualCert::certify_static(good_rf, f_ext, Some(bad_rm), Some(m_ext)),
            Err(SimError::InvalidOutput { backend: "calculix", .. })
        ));
    }

    #[test]
    fn thermal_balance_accepts_c0_vector_and_rejects_leak() {
        let q_in = 676.0;
        let q_out_ok = 676.0 * (1.0 - 4.078_777_657_503_931_4e-10);
        let cert_res = ResidualCert::certify_thermal(q_in, q_out_ok);
        assert!(cert_res.is_ok());
        let Ok(cert) = cert_res else { return };
        assert!(cert.sealed_ok);
        assert!(cert.thermal_residual.is_some());
        if let Some(t_res) = cert.thermal_residual {
            assert!(t_res < 1e-8);
        }

        assert!(matches!(
            ResidualCert::certify_thermal(q_in, 675.0),
            Err(SimError::InvalidOutput { backend: "calculix", .. })
        ));
    }

    #[test]
    fn zero_load_with_zero_reaction_passes_and_nonzero_fails() {
        assert!(ResidualCert::certify_static_force_only([0.0; 3], [0.0; 3]).is_ok());
        assert!(ResidualCert::certify_static_force_only([1e-6, 0.0, 0.0], [0.0; 3]).is_err());
    }

    #[test]
    fn rejects_non_finite_and_mismatched_moment_args() {
        assert!(matches!(
            ResidualCert::certify_static_force_only([f64::NAN, 0.0, 0.0], [1.0, 0.0, 0.0]),
            Err(SimError::NonFinite { field: "rf_sum", .. })
        ));
        assert!(matches!(
            ResidualCert::certify_static([0.0; 3], [0.0; 3], Some([0.0; 3]), None),
            Err(SimError::InvalidSpec { field: "moment_equilibrium", .. })
        ));
    }
}
