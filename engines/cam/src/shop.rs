use arc_design::{Design, Node, Scale, read};
use serde::Deserialize;

use crate::steps::{StepKind, StockEnvelope, ToolpathError, Workingstep};

const DFM_HINT: &str = "dfm";
const SHOP_KEY: &str = "shop";

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShopLimits {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub process: Option<String>,
    #[serde(default)]
    pub material: Option<String>,
    #[serde(default)]
    pub materials: Vec<String>,
    #[serde(default)]
    pub size: Option<[f64; 3]>,
    #[serde(default)]
    pub tool_radius: Option<f64>,
    #[serde(default)]
    pub depth_ratio: Option<f64>,
    #[serde(default)]
    pub tolerance: Option<f64>,
}

impl ShopLimits {
    #[must_use]
    pub fn called(&self) -> &str {
        self.name.as_deref().unwrap_or("the shop")
    }

    pub fn validate(&self) -> Vec<ToolpathError> {
        let mut errors = Vec::new();
        let positive = |value: f64| value.is_finite() && value > 0.0;
        if let Some(size) = self.size
            && !size.into_iter().all(positive)
        {
            errors.push(ToolpathError::Invalid(format!(
                "{}: shop size needs three lengths above zero",
                self.called()
            )));
        }
        if let Some(radius) = self.tool_radius
            && !positive(radius)
        {
            errors.push(ToolpathError::Invalid(format!(
                "{}: shop tool_radius must be positive",
                self.called()
            )));
        }
        if let Some(ratio) = self.depth_ratio
            && !positive(ratio)
        {
            errors.push(ToolpathError::Invalid(format!(
                "{}: shop depth_ratio must be positive",
                self.called()
            )));
        }
        if let Some(tol) = self.tolerance
            && !positive(tol)
        {
            errors.push(ToolpathError::Invalid(format!(
                "{}: shop tolerance must be positive",
                self.called()
            )));
        }
        errors
    }
}

fn path_contains(ancestor: &str, target: &str) -> bool {
    target
        .strip_prefix(ancestor)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '#']))
}

fn walk_shop<'a>(node: &'a Node, target_path: &str, best: &mut Option<&'a Node>) {
    if !path_contains(&node.path, target_path) {
        return;
    }
    if node.hint(DFM_HINT, SHOP_KEY).is_some() {
        *best = Some(node);
    }
    for child in &node.nodes {
        walk_shop(child, target_path, best);
    }
}

pub fn find_shop(design: &Design, node_path: &str) -> Result<Option<ShopLimits>, ToolpathError> {
    let mut best: Option<&Node> = None;
    walk_shop(&design.root, node_path, &mut best);
    let Some(owner) = best else {
        return Ok(None);
    };
    let Some(value) = owner.hint(DFM_HINT, SHOP_KEY) else {
        return Ok(None);
    };
    let shop: ShopLimits = read(value, Scale::Millimetres).map_err(ToolpathError::Invalid)?;
    Ok(Some(shop))
}

#[must_use]
pub fn check_stock_against_shop(stock: &StockEnvelope, shop: &ShopLimits) -> Vec<ToolpathError> {
    let mut errors = shop.validate();
    if let Some(mut limit) = shop.size
        && limit.into_iter().all(|v| v.is_finite() && v > 0.0)
    {
        let mut dims = [
            stock.x_max - stock.x_min,
            stock.y_max - stock.y_min,
            stock.thickness,
        ];
        if dims.into_iter().all(f64::is_finite) {
            let raw_dims = dims;
            let raw_limit = limit;
            dims.sort_by(f64::total_cmp);
            limit.sort_by(f64::total_cmp);
            if dims.iter().zip(&limit).any(|(actual, max)| actual > max) {
                errors.push(ToolpathError::Invalid(format!(
                    "{}: stock {:.1} x {:.1} x {:.1} mm exceeds {} envelope {:.1} x {:.1} x {:.1} mm",
                    stock.part,
                    raw_dims[0],
                    raw_dims[1],
                    raw_dims[2],
                    shop.called(),
                    raw_limit[0],
                    raw_limit[1],
                    raw_limit[2]
                )));
            }
        }
    }
    if let Some(material) = shop.material.as_deref()
        && !shop.materials.is_empty()
        && !shop
            .materials
            .iter()
            .any(|stocked| stocked.eq_ignore_ascii_case(material))
    {
        errors.push(ToolpathError::Invalid(format!(
            "{}: material {material} is not stocked by {} ({})",
            stock.part,
            shop.called(),
            shop.materials.join(", ")
        )));
    }
    errors
}

#[must_use]
pub fn check_steps_against_shop(steps: &[Workingstep], shop: &ShopLimits) -> Vec<ToolpathError> {
    let mut errors = Vec::new();
    for step in steps {
        if step.kind != StepKind::Drill {
            continue;
        }
        if let Some(min_radius) = shop.tool_radius
            && min_radius.is_finite()
            && min_radius > 0.0
            && step.tool.diameter / 2.0 < min_radius - 1e-9
        {
            errors.push(ToolpathError::Invalid(format!(
                "{}: tool radius {:.3} mm is smaller than {} minimum tool_radius {:.3} mm",
                step.feature,
                step.tool.diameter / 2.0,
                shop.called(),
                min_radius
            )));
        }
        if let Some(max_ratio) = shop.depth_ratio
            && max_ratio.is_finite()
            && max_ratio > 0.0
            && step.swept_diameter > 0.0
        {
            let ratio = step.depth / step.swept_diameter;
            if ratio > max_ratio + 1e-9 {
                errors.push(ToolpathError::Invalid(format!(
                    "{}: depth-to-diameter ratio {ratio:.2} exceeds {} depth_ratio {max_ratio:.2}",
                    step.feature,
                    shop.called()
                )));
            }
        }
    }
    errors
}
