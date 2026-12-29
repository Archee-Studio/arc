use arc_kernel::solid::Pose;

use crate::Model;
use crate::error::PaperError;
use crate::layout::rules::wrap::merge_sheet_cad;
use crate::lower::model::bodies;
use crate::lower::paper::{Fields, apply_views, cad, put};
use crate::lower::{Design, Node, Value};
use crate::project::view::planes::settle;

const SHARED: [&str; 5] = ["standard", "language", "limits", "general", "roughness"];
const SIGNED: [&str; 6] = [
    "project",
    "organisation",
    "drawn",
    "guided",
    "checked",
    "approved",
];

fn copies(root: &Node, path: &str) -> usize {
    let mut node = root;
    let mut count = 1;
    for name in path.split('.') {
        let Some(next) = node.nodes.iter().find(|child| child.name == name) else {
            break;
        };
        count *= next.poses.len().max(1);
        node = next;
    }
    count
}

fn title(sheet: &Value, own: Option<&Value>, count: usize, (page, pages): (usize, usize)) -> Value {
    let mut out: Fields = SIGNED
        .iter()
        .filter_map(|name| {
            let value = sheet.field("title")?.field(name)?;
            Some(((*name).to_owned(), value.clone()))
        })
        .collect();
    put(&mut out, "quantity", Value::Text(count.to_string()));
    if let Some(Value::Record(fields)) = own {
        for (name, value) in fields {
            put(&mut out, name, value.clone());
        }
    }
    put(&mut out, "page", Value::Text(page.to_string()));
    put(&mut out, "pages", Value::Text(pages.to_string()));
    Value::Record(out)
}

fn page(model: &Model, sheet: &Value, row: &Value, at: (usize, usize)) -> Result<(String, Model), PaperError> {
    let missing = |why: String| PaperError::Design(format!("a page of its own: {why}"));
    let of = row.field("of").and_then(Value::text).unwrap_or("");
    let bare: Vec<&str> = of
        .split('.')
        .filter_map(|name| name.split('#').next())
        .collect();
    let of = bare.join(".");
    let Some(mut root) = model.design.root.find(&of).filter(|_| !of.is_empty()).cloned() else {
        return Err(missing(format!("there is no part `{of}`")));
    };
    root.poses = vec![Pose::default()];
    root.host = None;
    let own_title = root.hint("cad", "title").cloned();
    let title = title(
        sheet,
        own_title.as_ref(),
        copies(&model.design.root, &of),
        at,
    );
    let views = match row.field("views") {
        Some(Value::List(views)) => views.clone(),
        _ => Vec::new(),
    };
    apply_views(&mut root, &views)?;
    cad(&mut root, |fields| {
        for name in SHARED {
            if let Some(value) = sheet.field(name).filter(|_| !fields.iter().any(|(known, _)| known == name)) {
                put(fields, name, value.clone());
            }
        }
        for name in ["sheet", "accuracy"] {
            if let Some(value) = row.field(name) {
                put(fields, name, value.clone());
            }
        }
        put(fields, "title", title);
    });
    let mut design = Design {
        root,
        overlaps: Vec::new(),
        shared: Vec::new(),
    };
    let solids = bodies(&design.root)
        .map_err(|(message, fix)| PaperError::Design(format!("{message}; {fix}")))?;
    if solids.is_empty() {
        return Err(missing(format!("`{of}` has no solid")));
    }
    settle(&mut design.root, &solids).map_err(PaperError::Design)?;
    let made = Model {
        design,
        bodies: solids,
        warned: Vec::new(),
    };
    Ok((of.replace('.', "-"), made))
}

pub(crate) fn pages(model: &Model) -> Result<Vec<(String, Model)>, PaperError> {
    let merged = merge_sheet_cad(&model.design.root);
    let Some(sheet) = merged.as_ref().or_else(|| model.design.root.fact("cad")) else {
        return Ok(Vec::new());
    };
    let rows = match sheet.field("sheets") {
        Some(Value::List(rows)) => rows.clone(),
        Some(one) => vec![one.clone()],
        None => return Ok(Vec::new()),
    };
    let mut out: Vec<(String, Model)> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let (name, made) = page(model, sheet, row, (index + 2, rows.len() + 1))?;
        let twins = out.iter().filter(|(known, _)| *known == name).count();
        let name = if twins == 0 {
            name
        } else {
            format!("{name}-{}", index + 2)
        };
        out.push((name, made));
    }
    Ok(out)
}
