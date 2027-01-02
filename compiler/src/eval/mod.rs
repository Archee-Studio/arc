mod band;
mod env;
mod error;
mod engine;
mod fit;
mod kinematics;
mod ops;
mod program;
mod rational;
mod sample;
pub mod seat_lower;
mod solid_lower;
mod text;
mod value;

use std::collections::BTreeMap;

use crate::syntax::{Expr, File, Span, parse, parse_expr_str};

pub use band::Band;
pub use fit::{classes, is_class, limits_um};
pub use env::{EvalConfig, LayerRef, ProgramEnv, Scope};
pub use error::EvalError;
pub use engine::expr::Evaluator;
pub use engine::join::PLACE_OPTIONS;
pub use kinematics::SampledJointTrack;
pub use kinematics::lower::{
    EvaluatedCoupling, EvaluatedJoint, EvaluatedKinematics, EvaluatedPose, ExactRatio,
    JointKindLower, JointLimit, extract_kinematics, extract_kinematics_from_source,
    sample_motion_poses,
};
pub use sample::{run_test, run_test_with_fea};
pub use program::{Home, Program, Reader};
pub use solid_lower::{
    EvaluatedBody, EvaluatedSolidScene, SolidOpKind, extract_solid_scene,
    extract_solid_scene_from_source,
};
pub use value::{EVAL_TOPO_OP_ID, EvaluatedInvariant, EvaluatedJoin, EvaluatedPart, FeaAnswer, Value, derive_part_topo_id};

pub fn eval_part(
    file: &File,
    part_name: &str,
    args: &[Value],
    config: &EvalConfig,
) -> Result<EvaluatedPart, EvalError> {
    let root_path = part_name.to_ascii_lowercase();
    eval_part_at(file, &root_path, part_name, args, config)
}

pub fn eval_part_at(
    file: &File,
    root_path: &str,
    part_name: &str,
    args: &[Value],
    config: &EvalConfig,
) -> Result<EvaluatedPart, EvalError> {
    eval_root(&mut Evaluator::new(file, *config), root_path, part_name, args)
}

pub fn eval_program(
    path: &str,
    part_name: &str,
    args: &[Value],
    read: Reader<'_>,
    config: &EvalConfig,
) -> Result<EvaluatedPart, EvalError> {
    let mut evaluator = Evaluator::of(Program::load(path, read)?, *config);
    eval_root(&mut evaluator, &part_name.to_ascii_lowercase(), part_name, args)
}

#[derive(Debug)]
pub struct Traced {
    pub error: EvalError,
    pub own: Option<Span>,
    pub inner: Option<(String, Span)>,
}

pub fn trace_program(
    path: &str,
    part_name: &str,
    read: Reader<'_>,
    config: &EvalConfig,
) -> Result<EvaluatedPart, Box<Traced>> {
    trace_program_with_fea(path, part_name, read, config, &BTreeMap::new())
}

pub fn trace_program_with_fea(
    path: &str,
    part_name: &str,
    read: Reader<'_>,
    config: &EvalConfig,
    fea: &BTreeMap<String, Result<FeaAnswer, String>>,
) -> Result<EvaluatedPart, Box<Traced>> {
    let program = Program::load(path, read)
        .map_err(|error| Box::new(Traced { error, own: None, inner: None }))?;
    let mut evaluator = Evaluator::of(program, *config);
    evaluator.fea.clone_from(fea);
    eval_root(&mut evaluator, &part_name.to_ascii_lowercase(), part_name, &[]).map_err(|error| {
        let kept = evaluator.fault.take().filter(|kept| kept.error == error);
        let inner = kept.as_ref().and_then(|kept| {
            let (home, span) = kept.inner;
            Some((evaluator.program.paths.get(home)?.clone(), span))
        });
        Box::new(Traced { error, own: kept.and_then(|kept| kept.own), inner })
    })
}

fn eval_root(
    evaluator: &mut Evaluator,
    root_path: &str,
    part_name: &str,
    args: &[Value],
) -> Result<EvaluatedPart, EvalError> {
    let Some((home, decl)) = evaluator.find_part(0, part_name) else {
        return Err(EvalError::UnknownPart {
            name: part_name.to_owned(),
        });
    };
    let root_scope = Scope::root(root_path.to_owned());
    let mut whole = engine::part::eval_part_instance(
        evaluator,
        &root_scope,
        home,
        &decl,
        root_path.to_owned(),
        0,
        args.iter().cloned().map(Some).collect(),
    )?;
    let kept: Vec<EvaluatedInvariant> = whole.broken_rules().into_iter().cloned().collect();
    for rule in core::mem::take(&mut evaluator.broken) {
        if !kept.contains(&rule) && !whole.invariants.contains(&rule) {
            whole.invariants.push(rule);
        }
    }
    Ok(whole)
}

pub fn eval_part_source(
    source: &str,
    part_name: &str,
    args: &[Value],
    config: &EvalConfig,
) -> Result<EvaluatedPart, EvalError> {
    let parsed = parse(source);
    if let Some(first_err) = parsed.errors.first() {
        return Err(EvalError::Parse {
            message: first_err.message.clone(),
        });
    }
    eval_part(&parsed.file, part_name, args, config)
}

pub fn eval_fn(
    file: &File,
    fn_name: &str,
    args: &[Value],
    config: &EvalConfig,
) -> Result<Value, EvalError> {
    let mut evaluator = Evaluator::new(file, *config);
    let Some((_, decl)) = evaluator.find_fn(0, fn_name) else {
        return Err(EvalError::UnknownFunction {
            name: fn_name.to_owned(),
        });
    };
    let root_scope = Scope::root(String::new());
    evaluator.call_fn_decl(&root_scope, &decl, args.to_vec())
}

pub fn eval_expr(file: &File, expr: &Expr, config: &EvalConfig) -> Result<Value, EvalError> {
    let mut evaluator = Evaluator::new(file, *config);
    let mut root_scope = Scope::root(String::new());
    evaluator.eval_expr(&mut root_scope, expr)
}

pub fn eval_expr_source(
    file_source: &str,
    expr_source: &str,
    config: &EvalConfig,
) -> Result<Value, EvalError> {
    let parsed = parse(file_source);
    if let Some(first_err) = parsed.errors.first() {
        return Err(EvalError::Parse {
            message: first_err.message.clone(),
        });
    }
    let (expr, expr_errs) = parse_expr_str(expr_source);
    if let Some(first_err) = expr_errs.first() {
        return Err(EvalError::Parse {
            message: first_err.message.clone(),
        });
    }
    eval_expr(&parsed.file, &expr, config)
}

#[cfg(test)]
mod tests;
