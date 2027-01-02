use std::collections::BTreeMap;

use crate::syntax::{Expr, File, PartDecl, PartMember, Span, parse};

use crate::eval::env::{EvalConfig, Scope};
use crate::eval::error::EvalError;
use crate::eval::engine::expr::Evaluator;
use crate::eval::engine::part;
use crate::eval::value::{EvaluatedPart, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SolidOpKind {
    Revolve,
    Extrude,
    Loft,
    Sweep,
    Shell,
    Cut,
    Fillet,
    Chamfer,
}

impl SolidOpKind {
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "revolve" | "Revolve" => Some(Self::Revolve),
            "extrude" | "Extrude" => Some(Self::Extrude),
            "loft" | "Loft" => Some(Self::Loft),
            "sweep" | "Sweep" => Some(Self::Sweep),
            "shell" | "Shell" => Some(Self::Shell),
            "cut" | "Cut" => Some(Self::Cut),
            "fillet" | "Fillet" => Some(Self::Fillet),
            "chamfer" | "Chamfer" => Some(Self::Chamfer),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Revolve => "revolve",
            Self::Extrude => "extrude",
            Self::Loft => "loft",
            Self::Sweep => "sweep",
            Self::Shell => "shell",
            Self::Cut => "cut",
            Self::Fillet => "fillet",
            Self::Chamfer => "chamfer",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedBody {
    pub name: String,
    pub material: Option<String>,
    pub finish: Option<String>,
    pub op_kind: SolidOpKind,
    pub params: BTreeMap<String, Value>,
    pub source_span: Span,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EvaluatedSolidScene {
    pub bodies: Vec<EvaluatedBody>,
}

pub fn extract_solid_scene_from_source(
    source: &str,
    root_part: &str,
    args: &[Value],
    config: &EvalConfig,
) -> Result<EvaluatedSolidScene, EvalError> {
    let parsed = parse(source);
    if let Some(first_err) = parsed.errors.first() {
        return Err(EvalError::Parse {
            message: first_err.message.clone(),
        });
    }
    extract_solid_scene(&parsed.file, root_part, args, config)
}

pub fn extract_solid_scene(
    file: &File,
    root_part: &str,
    args: &[Value],
    config: &EvalConfig,
) -> Result<EvaluatedSolidScene, EvalError> {
    let mut evaluator = Evaluator::new(file, *config);
    let Some((home, decl)) = evaluator.find_part(0, root_part) else {
        return Err(EvalError::UnknownPart {
            name: root_part.to_owned(),
        });
    };
    let root_path = root_part.to_ascii_lowercase();
    let root_scope = Scope::root(root_path.clone());
    let evaluated = part::eval_part_instance(
        &mut evaluator,
        &root_scope,
        home,
        &decl,
        root_path,
        0,
        args.iter().cloned().map(Some).collect(),
    )?;
    let mut scene = EvaluatedSolidScene::default();
    collect_part_solids(&mut evaluator, &decl, &evaluated, &mut scene)?;
    Ok(scene)
}

fn collect_part_solids(
    evaluator: &mut Evaluator,
    decl: &PartDecl,
    part: &EvaluatedPart,
    scene: &mut EvaluatedSolidScene,
) -> Result<(), EvalError> {
    let mut scope = Scope::root(part.path.clone());
    for (k, v) in &part.fields {
        let _ = scope.locals.insert(k.clone(), v.clone());
    }
    let default_mat = part.fields.get("material").and_then(extract_material_name);
    let default_finish = part
        .fields
        .get("finish")
        .and_then(extract_finish_name)
        .or_else(|| part.fields.get("material").and_then(extract_nested_finish));

    collect_member_solids(
        evaluator,
        &decl.members,
        part,
        &mut scope,
        default_mat.as_deref(),
        default_finish.as_deref(),
        scene,
    )?;

    for child in part.children.values() {
        if let Some((_, child_decl)) = evaluator.find_part(0, &child.part_name) {
            collect_part_solids(evaluator, &child_decl, child, scene)?;
        }
    }
    Ok(())
}

fn collect_member_solids(
    evaluator: &mut Evaluator,
    members: &[PartMember],
    part: &EvaluatedPart,
    scope: &mut Scope,
    default_mat: Option<&str>,
    default_finish: Option<&str>,
    scene: &mut EvaluatedSolidScene,
) -> Result<(), EvalError> {
    for member in members {
        match member {
            PartMember::Attributed { member: inner, .. } => {
                collect_member_solids(
                    evaluator,
                    core::slice::from_ref(inner.as_ref()),
                    part,
                    scope,
                    default_mat,
                    default_finish,
                    scene,
                )?;
            }
            PartMember::If {
                cond,
                then_members,
                else_members,
                ..
            } => {
                let taken = evaluator.eval_expr(scope, cond)?.as_bool()?;
                let branch = if taken { then_members } else { else_members };
                collect_member_solids(
                    evaluator,
                    branch,
                    part,
                    scope,
                    default_mat,
                    default_finish,
                    scene,
                )?;
            }
            PartMember::Let { name, value, .. } | PartMember::Assign { name, value, .. } => {
                if let Some(op_kind) = solid_op_kind_of_expr(value)
                    && let Some(Value::PartInstance(rec)) = part.fields.get(name)
                {
                    let qualified = format!("{}.{name}", part.path);
                    scene.bodies.push(build_body(
                        qualified,
                        op_kind,
                        rec,
                        default_mat,
                        default_finish,
                        value.span(),
                    ));
                }
            }
            PartMember::Expr { expr, span } => {
                if let Some(op_kind) = solid_op_kind_of_expr(expr)
                    && let Value::PartInstance(rec) = evaluator.eval_expr(scope, expr)?
                {
                    let qualified = format!("{}.{}", part.path, op_kind.as_str());
                    scene.bodies.push(build_body(
                        qualified,
                        op_kind,
                        &rec,
                        default_mat,
                        default_finish,
                        *span,
                    ));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn build_body(
    name: String,
    op_kind: SolidOpKind,
    rec: &EvaluatedPart,
    default_mat: Option<&str>,
    default_finish: Option<&str>,
    source_span: Span,
) -> EvaluatedBody {
    let material = rec
        .fields
        .get("material")
        .and_then(extract_material_name)
        .or_else(|| default_mat.map(str::to_owned));
    let finish = rec
        .fields
        .get("finish")
        .and_then(extract_finish_name)
        .or_else(|| rec.fields.get("material").and_then(extract_nested_finish))
        .or_else(|| default_finish.map(str::to_owned));
    let mut params = BTreeMap::new();
    for (k, v) in &rec.fields {
        if k != "material" && k != "finish" {
            let _ = params.insert(k.clone(), v.clone());
        }
    }
    EvaluatedBody {
        name,
        material,
        finish,
        op_kind,
        params,
        source_span,
    }
}

fn solid_op_kind_of_expr(expr: &Expr) -> Option<SolidOpKind> {
    match expr {
        Expr::Call { callee, .. } => match callee.as_ref() {
            Expr::Ident { name, .. } => SolidOpKind::parse(name),
            _ => None,
        },
        Expr::StructLit { target, .. } => {
            let name = target.segments.last()?;
            SolidOpKind::parse(name)
        }
        Expr::Paren { inner, .. } | Expr::Origin { expr: inner, .. } => {
            solid_op_kind_of_expr(inner)
        }
        _ => None,
    }
}

fn extract_material_name(val: &Value) -> Option<String> {
    match val {
        Value::Text(s) | Value::Variant(s) => Some(s.clone()),
        Value::PartInstance(rec) => rec
            .fields
            .get("grade")
            .or_else(|| rec.fields.get("name"))
            .or_else(|| rec.fields.get("id"))
            .and_then(|v| match v {
                Value::Text(s) | Value::Variant(s) => Some(s.clone()),
                _ => None,
            }),
        _ => None,
    }
}

fn extract_finish_name(val: &Value) -> Option<String> {
    match val {
        Value::Text(s) | Value::Variant(s) => Some(s.clone()),
        Value::PartInstance(rec) => rec
            .fields
            .get("kind")
            .or_else(|| rec.fields.get("name"))
            .or_else(|| rec.fields.get("finish"))
            .and_then(|v| match v {
                Value::Text(s) | Value::Variant(s) => Some(s.clone()),
                _ => None,
            }),
        _ => None,
    }
}

fn extract_nested_finish(val: &Value) -> Option<String> {
    let Value::PartInstance(rec) = val else {
        return None;
    };
    rec.fields.get("finish").and_then(extract_finish_name)
}
