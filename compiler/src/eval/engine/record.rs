use std::collections::BTreeMap;

use crate::syntax::{Expr, Path, StructFieldInit};

use crate::eval::env::Scope;
use crate::eval::error::EvalError;
use crate::eval::engine::expr::Evaluator;
use crate::eval::value::{EvaluatedPart, Value, child_path, derive_part_topo_id};

pub(crate) fn is_descriptor_call(name: &str) -> bool {
    matches!(
        name,
        "revolve"
            | "extrude"
            | "loft"
            | "sweep"
            | "shell"
            | "cut"
            | "fillet"
            | "chamfer"
            | "material"
            | "finish"
            | "pose"
            | "motion"
    )
}

pub(crate) fn build_descriptor_value(
    scope: &Scope,
    name: &str,
    args: Vec<Value>,
    arg_names: &[Option<String>],
) -> Result<Value, EvalError> {
    let hint = scope
        .next_child_hint
        .clone()
        .unwrap_or_else(|| name.to_owned());
    let path = child_path(&scope.path, &hint);
    let topo_id = derive_part_topo_id(&path, name)?;
    let mut fields = BTreeMap::new();
    for (idx, val) in args.into_iter().enumerate() {
        let key = arg_names
            .get(idx)
            .and_then(|opt| opt.clone())
            .unwrap_or_else(|| format!("arg{idx}"));
        let _ = fields.insert(key, val);
    }
    Ok(Value::PartInstance(Box::new(EvaluatedPart {
        path,
        part_name: name.to_owned(),
        topo_id,
        fields,
        children: BTreeMap::new(),
        invariants: Vec::new(),
        joins: Vec::new(),
        inputs: Vec::new(),
        order: Vec::new(),
        absent: Vec::new(),
        lets: Vec::new(),
        per: BTreeMap::new(),
    })))
}

impl Evaluator {
    pub(crate) fn eval_struct_lit(
        &mut self,
        scope: &mut Scope,
        target: &Path,
        field_inits: &[StructFieldInit],
        spread: Option<&Expr>,
    ) -> Result<Value, EvalError> {
        let type_name = target
            .segments
            .last()
            .cloned()
            .ok_or(EvalError::EmptyPath)?;
        let prev_hint = scope.next_child_hint.take();
        let hint = prev_hint
            .clone()
            .unwrap_or_else(|| type_name.to_ascii_lowercase());
        let path = child_path(&scope.path, &hint);
        let topo_id = derive_part_topo_id(&path, &type_name)?;
        let mut fields = BTreeMap::new();
        if let Some(sp_expr) = spread {
            let sp_val = self.eval_expr(scope, sp_expr)?;
            let sp_part = sp_val.as_part()?;
            for (k, v) in &sp_part.fields {
                let _ = fields.insert(k.clone(), v.clone());
            }
        }
        for init in field_inits {
            let val = match &init.value {
                Some(expr) => self.eval_expr(scope, expr)?,
                None => self.resolve_name(scope, &init.name)?,
            };
            let _ = fields.insert(init.name.clone(), val);
        }
        scope.next_child_hint = prev_hint;
        Ok(Value::PartInstance(Box::new(EvaluatedPart {
            path,
            part_name: type_name,
            topo_id,
            fields,
            children: BTreeMap::new(),
            invariants: Vec::new(),
        joins: Vec::new(),
        inputs: Vec::new(),
        order: Vec::new(),
        absent: Vec::new(),
        lets: Vec::new(),
        per: BTreeMap::new(),
        })))
    }
}
