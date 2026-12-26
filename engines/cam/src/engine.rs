use arc_design::{Answer, Design, Engine, Fault, Finding, Node, Scale, Value, read};
use serde::Deserialize;

use crate::cnc::geom::Region;
use crate::cnc::pocket::PocketParams;
use crate::emit::{default_target, gcode};
use crate::geom::Point2;
use crate::shop::{ShopLimits, check_steps_against_shop, check_stock_against_shop, find_shop};
use crate::steps::{
    CamOp, HINT, StockEnvelope, Target, ToolpathError, Workingstep, features, plan_feature,
    resolve_feature,
};
use crate::tables::Tables;
use crate::verify::{PocketCheck, verify_all, verify_pocket};

const STOCK: &str = "stock";

pub const ENGINE: Engine = Engine {
    name: "toolpaths",
    hint: HINT,
    words: crate::words::WORDS,
    check,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stock {
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
    top: f64,
    thickness: f64,
    #[serde(default)]
    exit_clearance: f64,
}

fn push_error(answer: &mut Answer, path: &str, check: &str, error: &ToolpathError) {
    answer
        .findings
        .push(Finding::most(path, check, 1.0, 0.0, "").say(error.to_string()));
}

fn pocket_errors(
    node_path: &str,
    feature_id: &str,
    stock: &StockEnvelope,
    shop: Option<&ShopLimits>,
    op: &CamOp,
) -> Vec<ToolpathError> {
    let CamOp::Pocket {
        width,
        length,
        depth,
        tool_radius,
        corner_radius,
        stepover,
        stepdown,
        max_depth_ratio,
    } = *op
    else {
        return Vec::new();
    };
    let mut errors = Vec::new();
    let region = Region {
        outer: vec![
            Point2::new(0.0, 0.0),
            Point2::new(length, 0.0),
            Point2::new(length, width),
            Point2::new(0.0, width),
        ],
        holes: Vec::new(),
    };
    let params = PocketParams {
        tool_radius,
        stepover: stepover.unwrap_or(tool_radius),
        stepdown: stepdown.unwrap_or(depth),
        depth,
        top: stock.top,
        clearance: 2.0,
        feed: 100.0,
        plunge_feed: 50.0,
        lead_in: 0.0,
        max_engagement: std::f64::consts::PI,
        cleanup_step: None,
    };
    let ratio_limit = max_depth_ratio.or_else(|| shop.and_then(|s| s.depth_ratio));
    let check = PocketCheck {
        corner_radius,
        max_depth_ratio: ratio_limit,
        width: Some(width.min(length)),
    };
    let label = format!("{node_path}.{feature_id}");
    errors.extend(verify_pocket(&label, &region, &params, &check));
    if let Some(shop) = shop
        && let Some(min_radius) = shop.tool_radius
        && min_radius.is_finite()
        && min_radius > 0.0
        && tool_radius < min_radius - 1e-9
    {
        errors.push(ToolpathError::Invalid(format!(
            "{label}: pocket tool radius {tool_radius:.3} mm is smaller than {} minimum tool_radius {min_radius:.3} mm",
            shop.called()
        )));
    }
    if depth > stock.thickness {
        errors.push(ToolpathError::Invalid(format!(
            "{label}: pocket depth {depth:.3} mm exceeds stock thickness {:.3} mm",
            stock.thickness
        )));
    }
    errors
}

fn run(
    design: &Design,
    node: &Node,
    stock: &StockEnvelope,
    answer: &mut Answer,
) -> Result<(), ToolpathError> {
    let target = default_target()?;
    let tables = Tables::shipped()?;
    let shop = match find_shop(design, &node.path) {
        Ok(shop) => shop,
        Err(error) => {
            push_error(answer, &node.path, "shop", &error);
            None
        }
    };
    if let Some(ref shop) = shop {
        for error in check_stock_against_shop(stock, shop) {
            push_error(answer, &node.path, "shop", &error);
        }
    }
    let (steps, plan_errors, saw_pocket) =
        collect_plan(node, stock, &target, tables, shop.as_ref());
    for error in &plan_errors {
        push_error(answer, &node.path, "plan", error);
    }
    if steps.is_empty() && !saw_pocket {
        if plan_errors.is_empty() {
            answer
                .skipped
                .push(format!("{} has stock and nothing to cut", node.path));
        }
        return Ok(());
    }
    if !steps.is_empty() {
        let mut verify_errors = verify_all(&steps, stock, &target);
        if let Some(ref shop) = shop {
            verify_errors.extend(check_steps_against_shop(&steps, shop));
        }
        for error in &verify_errors {
            push_error(answer, &node.path, "verify", error);
        }
        for step in &steps {
            let reach = step.tool.reach;
            answer.findings.push(
                Finding::most(&node.path, step.kind.as_str(), step.depth, reach, "mm").say(
                    format!(
                        "{}: depth against the reach of tool {}",
                        step.feature, step.tool.number
                    ),
                ),
            );
        }
    }
    Ok(())
}

fn collect_plan(
    node: &Node,
    stock: &StockEnvelope,
    target: &Target,
    tables: &Tables,
    shop: Option<&ShopLimits>,
) -> (Vec<Workingstep>, Vec<ToolpathError>, bool) {
    let mut steps = Vec::new();
    let mut errors = Vec::new();
    let mut saw_pocket = false;
    for inner in node.walk() {
        let parsed = match features(inner) {
            Ok(parsed) => parsed,
            Err(error) => {
                errors.push(error);
                continue;
            }
        };
        for mut feature in parsed {
            let mut pockets = Vec::new();
            feature.operations.retain(|sourced| {
                if matches!(sourced.operation, CamOp::Pocket { .. }) {
                    pockets.push(sourced.operation.clone());
                    false
                } else {
                    true
                }
            });
            for op in &pockets {
                saw_pocket = true;
                errors.extend(pocket_errors(&node.path, &feature.id, stock, shop, op));
            }
            if feature.operations.is_empty() {
                continue;
            }
            let resolved = match resolve_feature(&stock.part, &feature, tables) {
                Ok(resolved) => resolved,
                Err(error) => {
                    errors.push(error);
                    continue;
                }
            };
            match plan_feature(&resolved, stock, target, tables) {
                Ok(planned) => steps.extend(planned),
                Err(error) => errors.push(error),
            }
        }
    }
    (steps, errors, saw_pocket)
}

#[must_use]
pub(crate) fn plan_all(
    node: &Node,
    stock: &StockEnvelope,
    target: &Target,
    tables: &Tables,
) -> (Vec<Workingstep>, Vec<ToolpathError>) {
    let (steps, errors, _) = collect_plan(node, stock, target, tables, None);
    (steps, errors)
}

pub fn plan(
    node: &Node,
    stock: &StockEnvelope,
    target: &Target,
    tables: &Tables,
) -> Result<Vec<Workingstep>, ToolpathError> {
    let (steps, errors) = plan_all(node, stock, target, tables);
    match errors.into_iter().next() {
        Some(error) => Err(error),
        None => Ok(steps),
    }
}

fn envelope(node: &Node, stock: &Value) -> Result<StockEnvelope, String> {
    let given: Stock = read(stock, Scale::Millimetres)?;
    Ok(StockEnvelope {
        part: node.name.clone(),
        x_min: given.x_min,
        x_max: given.x_max,
        y_min: given.y_min,
        y_max: given.y_max,
        top: given.top,
        thickness: given.thickness,
        exit_clearance: given.exit_clearance,
    })
}

pub fn program(design: &Design) -> Result<String, String> {
    let mut stocked = design
        .root
        .walk()
        .filter_map(|node| Some((node, node.hint(HINT, STOCK)?)));
    let (Some((node, stock)), None) = (stocked.next(), stocked.next()) else {
        return Err(
            "G-code needs exactly one part with cam.stock and cam.operations; name it with --part"
                .to_owned(),
        );
    };
    let stock = envelope(node, stock)?;
    let told = |error: ToolpathError| error.to_string();
    let target = default_target().map_err(told)?;
    let tables = Tables::shipped().map_err(|error| error.to_string())?;
    let steps = plan(node, &stock, &target, tables).map_err(told)?;
    if steps.is_empty() {
        return Err(format!("{} has no cam.operations to cut", node.path));
    }
    if let Some(error) = verify_all(&steps, &stock, &target).into_iter().next() {
        return Err(told(error));
    }
    Ok(gcode(&steps, &stock, &target))
}

fn check(design: &Design) -> Result<Answer, Fault> {
    let mut answer = Answer::default();
    let mut stocked = false;
    for node in design.root.walk() {
        let Some(stock) = node.hint(HINT, STOCK) else {
            continue;
        };
        stocked = true;
        let fault = |message: String| Fault {
            path: node.path.clone(),
            message,
            fix: "correct the operations, the stock or the place of the hole".to_owned(),
        };
        let stock = envelope(node, stock).map_err(fault)?;
        if let Err(error) = run(design, node, &stock, &mut answer) {
            push_error(&mut answer, &node.path, "engine", &error);
        }
    }
    if !stocked {
        answer
            .skipped
            .push("no cam.stock says what the piece is cut from".to_owned());
    }
    Ok(answer)
}
