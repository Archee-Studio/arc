use std::collections::{BTreeMap, BTreeSet};

use arc_kernel::math::{BltBlock, BltStatus, Dual, IncidenceGraph, MathError, blt_decompose, newton_solve_1d};
use arc_kernel::units::Dims;

use crate::back::solve::error::SolveError;
use crate::back::solve::expr::{CompiledExpr, compile_expr};
use crate::back::solve::linear::{LinearError, solve_linear_system};
use crate::back::solve::system::{EquationSystem, SolvedBlock, SolvedSystem, SolvedVar, SolverConfig};

struct CompiledEquation {
    name: String,
    lhs: CompiledExpr,
    rhs: CompiledExpr,
}

impl CompiledEquation {
    fn residual_f64(&self, vals: &[f64]) -> Result<(f64, f64), MathError> {
        let l = self.lhs.eval_f64(vals)?;
        let r = self.rhs.eval_f64(vals)?;
        let res = l - r;
        if !res.is_finite() {
            return Err(MathError::NonFinite);
        }
        let scale = 1.0_f64.max(l.abs().max(r.abs()));
        Ok((res, scale))
    }

    fn residual_dual(&self, vals: &[Dual]) -> Result<Dual, MathError> {
        let l = self.lhs.eval_dual(vals)?;
        let r = self.rhs.eval_dual(vals)?;
        let out = l - r;
        if !out.val.is_finite() || !out.der.is_finite() {
            return Err(MathError::NonFinite);
        }
        Ok(out)
    }
}

pub fn solve_system(system: &EquationSystem) -> Result<SolvedSystem, SolveError> {
    solve_system_with_config(system, &SolverConfig::default())
}

pub fn solve_system_with_config(
    system: &EquationSystem,
    config: &SolverConfig,
) -> Result<SolvedSystem, SolveError> {
    if !config.tol.is_finite() || config.tol <= 0.0 {
        return Err(SolveError::InvalidTolerance { tol: config.tol });
    }
    if config.max_iter == 0 {
        return Err(SolveError::InvalidMaxIter);
    }
    if system.vars.is_empty() && system.eqs.is_empty() {
        return Err(SolveError::EmptySystem);
    }

    let mut var_index = BTreeMap::new();
    let mut var_dims: Vec<Dims> = Vec::with_capacity(system.vars.len());
    let mut values: Vec<f64> = Vec::with_capacity(system.vars.len());

    for (idx, var) in system.vars.iter().enumerate() {
        if var.name.is_empty() {
            return Err(SolveError::EmptyName);
        }
        if var_index.insert(var.name.clone(), idx).is_some() {
            return Err(SolveError::DuplicateVariable {
                name: var.name.clone(),
            });
        }
        if !var.lo.is_finite() || !var.hi.is_finite() || var.lo >= var.hi {
            return Err(SolveError::InvalidBounds {
                name: var.name.clone(),
                lo: var.lo,
                hi: var.hi,
            });
        }
        let guess = match var.initial {
            Some(g) => {
                if !g.is_finite() || g < var.lo || g > var.hi {
                    return Err(SolveError::InvalidInitialGuess {
                        name: var.name.clone(),
                        guess: g,
                        lo: var.lo,
                        hi: var.hi,
                    });
                }
                g
            }
            None => var.midpoint(),
        };
        var_dims.push(var.dims);
        values.push(guess);
    }

    let mut eq_names_seen = BTreeSet::new();
    let mut compiled_eqs = Vec::with_capacity(system.eqs.len());
    let mut row_ptr = Vec::with_capacity(system.eqs.len().saturating_add(1));
    let mut col_idx = Vec::new();
    row_ptr.push(0);

    for eq in &system.eqs {
        if eq.name.is_empty() {
            return Err(SolveError::EmptyName);
        }
        if !eq_names_seen.insert(eq.name.clone()) {
            return Err(SolveError::DuplicateEquation {
                name: eq.name.clone(),
            });
        }
        let mut used = BTreeSet::new();
        let (cl, dl) = compile_expr(&eq.lhs, &eq.name, &var_index, &var_dims, &mut used)?;
        let (cr, dr) = compile_expr(&eq.rhs, &eq.name, &var_index, &var_dims, &mut used)?;
        if dl != dr {
            return Err(SolveError::DimensionMismatch {
                context: format!("equation '{}'", eq.name),
                expected: dl,
                actual: dr,
            });
        }
        col_idx.extend(used);
        row_ptr.push(col_idx.len());
        compiled_eqs.push(CompiledEquation {
            name: eq.name.clone(),
            lhs: cl,
            rhs: cr,
        });
    }

    let graph = IncidenceGraph::from_csr(compiled_eqs.len(), system.vars.len(), row_ptr, col_idx)?;
    let blt = blt_decompose(&graph);
    check_blt_status(&blt.status, &blt.free_vars, &blt.redundant_eqs, system)?;

    let mut solved_blocks = Vec::with_capacity(blt.blocks.len());
    let mut global_max_res = 0.0_f64;

    for block in &blt.blocks {
        let solved_block = if block.eqs.len() == 1 && block.vars.len() == 1 {
            solve_scalar_block(block, system, &compiled_eqs, &mut values, config)?
        } else {
            solve_coupled_block(block, system, &compiled_eqs, &mut values, config)?
        };
        if solved_block.max_residual > global_max_res {
            global_max_res = solved_block.max_residual;
        }
        solved_blocks.push(solved_block);
    }

    let mut vars = Vec::with_capacity(system.vars.len());
    for (idx, var) in system.vars.iter().enumerate() {
        let value = *values.get(idx).ok_or_else(|| SolveError::UnknownVariable {
            name: var.name.clone(),
        })?;
        vars.push(SolvedVar {
            name: var.name.clone(),
            dims: var.dims,
            value,
            lo: var.lo,
            hi: var.hi,
        });
    }

    Ok(SolvedSystem {
        vars,
        blocks: solved_blocks,
        max_residual: global_max_res,
    })
}

fn check_blt_status(
    status: &BltStatus,
    free_vars: &[usize],
    redundant_eqs: &[usize],
    system: &EquationSystem,
) -> Result<(), SolveError> {
    let free_names = || -> Vec<String> {
        free_vars
            .iter()
            .filter_map(|&idx| system.vars.get(idx).map(|v| v.name.clone()))
            .collect()
    };
    let eq_names = || -> Vec<String> {
        redundant_eqs
            .iter()
            .filter_map(|&idx| system.eqs.get(idx).map(|e| e.name.clone()))
            .collect()
    };
    match status {
        BltStatus::Balanced => Ok(()),
        BltStatus::UnderConstrained => Err(SolveError::UnderConstrained {
            free_vars: free_names(),
        }),
        BltStatus::OverConstrained => Err(SolveError::OverConstrained {
            redundant_eqs: eq_names(),
        }),
        BltStatus::UnderAndOverConstrained => Err(SolveError::UnderAndOverConstrained {
            free_vars: free_names(),
            redundant_eqs: eq_names(),
        }),
    }
}

fn solve_scalar_block(
    block: &BltBlock,
    system: &EquationSystem,
    compiled_eqs: &[CompiledEquation],
    values: &mut [f64],
    config: &SolverConfig,
) -> Result<SolvedBlock, SolveError> {
    let eq_idx = *block.eqs.first().ok_or(SolveError::EmptySystem)?;
    let var_idx = *block.vars.first().ok_or(SolveError::EmptySystem)?;
    let eq = compiled_eqs
        .get(eq_idx)
        .ok_or(SolveError::EmptySystem)?;
    let var = system
        .vars
        .get(var_idx)
        .ok_or(SolveError::EmptySystem)?;

    let eq_scale = {
        let mut s = 1.0_f64;
        let saved = *values.get(var_idx).unwrap_or(&var.midpoint());
        if let Some(slot) = values.get_mut(var_idx) {
            *slot = var.midpoint();
        }
        if let Ok((_r, sc)) = eq.residual_f64(values)
            && sc.is_finite()
            && sc > s
        {
            s = sc;
        }
        if let Some(slot) = values.get_mut(var_idx) {
            *slot = saved;
        }
        s
    };

    let mut dual_buf: Vec<Dual> = values.iter().map(|&v| Dual::constant(v)).collect();
    let inv_scale = Dual::constant(1.0 / eq_scale);
    let eval_f = |x: Dual| -> Dual {
        if let Some(slot) = dual_buf.get_mut(var_idx) {
            *slot = x;
        }
        eq.residual_dual(&dual_buf)
            .map(|d| d * inv_scale)
            .unwrap_or(Dual::constant(f64::NAN))
    };

    match newton_solve_1d(eval_f, var.lo, var.hi, config.tol, config.max_iter) {
        Ok(res) => {
            if let Some(slot) = values.get_mut(var_idx) {
                *slot = res.root;
            }
            let (abs_res, scale_at_root) = eq.residual_f64(values)?;
            if abs_res.abs() / scale_at_root > config.tol {
                return solve_coupled_block(block, system, compiled_eqs, values, config);
            }
            Ok(SolvedBlock {
                eq_names: vec![eq.name.clone()],
                var_names: vec![var.name.clone()],
                kind: block.kind,
                iterations: res.iterations,
                max_residual: abs_res.abs(),
            })
        }
        Err(MathError::InvalidBracket { .. }) => {
            solve_coupled_block(block, system, compiled_eqs, values, config)
        }
        Err(MathError::SolverDidNotConverge {
            iterations,
            residual,
        }) => Err(SolveError::DidNotConverge {
            block_eqs: vec![eq.name.clone()],
            iterations,
            residual,
        }),
        Err(err) => Err(SolveError::Math(err)),
    }
}

fn solve_coupled_block(
    block: &BltBlock,
    system: &EquationSystem,
    compiled_eqs: &[CompiledEquation],
    values: &mut [f64],
    config: &SolverConfig,
) -> Result<SolvedBlock, SolveError> {
    let m = block.eqs.len();
    let eq_names: Vec<String> = block
        .eqs
        .iter()
        .filter_map(|&i| compiled_eqs.get(i).map(|e| e.name.clone()))
        .collect();
    let var_names: Vec<String> = block
        .vars
        .iter()
        .filter_map(|&i| system.vars.get(i).map(|v| v.name.clone()))
        .collect();
    if m != block.vars.len() {
        return Err(SolveError::SingularJacobian {
            block_eqs: eq_names,
            block_vars: var_names,
        });
    }

    let mut row_scales = vec![1.0_f64; m];
    let mut residual = vec![0.0_f64; m];
    let mut max_abs_res = 0.0_f64;

    for iter in 0..=config.max_iter {
        let mut max_rel = 0.0_f64;
        max_abs_res = 0.0_f64;
        for (row, &eq_idx) in block.eqs.iter().enumerate() {
            let eq = compiled_eqs
                .get(eq_idx)
                .ok_or_else(|| SolveError::NonFiniteEvaluation {
                    block_eqs: eq_names.clone(),
                })?;
            let (r, scale) = eq.residual_f64(values)?;
            if let Some(slot) = residual.get_mut(row) {
                *slot = r;
            }
            if let Some(slot) = row_scales.get_mut(row) {
                *slot = scale;
            }
            let abs_r = r.abs();
            if abs_r > max_abs_res {
                max_abs_res = abs_r;
            }
            let rel = abs_r / scale;
            if rel > max_rel {
                max_rel = rel;
            }
        }
        if max_rel <= config.tol {
            return Ok(SolvedBlock {
                eq_names,
                var_names,
                kind: block.kind,
                iterations: iter,
                max_residual: max_abs_res,
            });
        }
        if iter == config.max_iter {
            break;
        }

        let mut merit = 0.0_f64;
        for (r, s) in residual.iter().zip(row_scales.iter()) {
            let scaled = r / s;
            merit += 0.5 * scaled * scaled;
        }

        let mut jac = vec![0.0_f64; m.saturating_mul(m)];
        let mut dual_buf: Vec<Dual> = values.iter().map(|&v| Dual::constant(v)).collect();
        for (col, &var_idx) in block.vars.iter().enumerate() {
            let x_val = *values
                .get(var_idx)
                .ok_or_else(|| SolveError::NonFiniteEvaluation {
                    block_eqs: eq_names.clone(),
                })?;
            if let Some(slot) = dual_buf.get_mut(var_idx) {
                *slot = Dual::var(x_val);
            }
            for (row, &eq_idx) in block.eqs.iter().enumerate() {
                let eq = compiled_eqs
                    .get(eq_idx)
                    .ok_or_else(|| SolveError::NonFiniteEvaluation {
                        block_eqs: eq_names.clone(),
                    })?;
                let d = eq.residual_dual(&dual_buf)?;
                let scale = *row_scales.get(row).unwrap_or(&1.0);
                if let Some(slot) = jac.get_mut(row.saturating_mul(m).saturating_add(col)) {
                    *slot = d.der / scale;
                }
            }
            if let Some(slot) = dual_buf.get_mut(var_idx) {
                *slot = Dual::constant(x_val);
            }
        }

        let mut rhs: Vec<f64> = residual
            .iter()
            .zip(row_scales.iter())
            .map(|(r, s)| -(r / s))
            .collect();
        let step = match solve_linear_system(m, &mut jac, &mut rhs) {
            Ok(s) => s,
            Err(LinearError::Singular) => {
                return Err(SolveError::SingularJacobian {
                    block_eqs: eq_names,
                    block_vars: var_names,
                });
            }
            Err(LinearError::DimensionMismatch | LinearError::NonFinite) => {
                return Err(SolveError::NonFiniteEvaluation {
                    block_eqs: eq_names,
                });
            }
        };

        let base_vals = values.to_vec();
        let accepted = line_search_coupled(
            block,
            system,
            compiled_eqs,
            &base_vals,
            &step,
            &row_scales,
            merit,
            values,
        );
        if !accepted {
            values.copy_from_slice(&base_vals);
            return Err(SolveError::DidNotConverge {
                block_eqs: eq_names,
                iterations: iter.saturating_add(1),
                residual: max_abs_res,
            });
        }
    }

    Err(SolveError::DidNotConverge {
        block_eqs: eq_names,
        iterations: config.max_iter,
        residual: max_abs_res,
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal backtracking line search passes preallocated solver buffers without heap churn"
)]
fn line_search_coupled(
    block: &BltBlock,
    system: &EquationSystem,
    compiled_eqs: &[CompiledEquation],
    base_vals: &[f64],
    step: &[f64],
    row_scales: &[f64],
    merit: f64,
    values: &mut [f64],
) -> bool {
    let mut alpha = 1.0_f64;
    for _ls in 0..32 {
        for (col, &var_idx) in block.vars.iter().enumerate() {
            let x0 = *base_vals.get(var_idx).unwrap_or(&0.0);
            let dx = *step.get(col).unwrap_or(&0.0);
            if let Some(var) = system.vars.get(var_idx)
                && let Some(slot) = values.get_mut(var_idx)
            {
                *slot = (x0 + alpha * dx).clamp(var.lo, var.hi);
            }
        }
        let mut trial_merit = 0.0_f64;
        let mut eval_ok = true;
        for (row, &eq_idx) in block.eqs.iter().enumerate() {
            let Some(eq) = compiled_eqs.get(eq_idx) else {
                eval_ok = false;
                break;
            };
            match eq.residual_f64(values) {
                Ok((r, _)) => {
                    let s = *row_scales.get(row).unwrap_or(&1.0);
                    let sr = r / s;
                    trial_merit += 0.5 * sr * sr;
                }
                Err(_) => {
                    eval_ok = false;
                    break;
                }
            }
        }
        if eval_ok && trial_merit.is_finite() && trial_merit < merit {
            return true;
        }
        alpha *= 0.5;
    }
    false
}
