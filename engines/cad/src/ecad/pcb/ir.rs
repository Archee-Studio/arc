use crate::ecad::pcb::error::PcbError;
use crate::ecad::pcb::geom2d::{dist_point_to_polygon_edge, point_in_polygon};

pub const PCB_SCHEMA_VERSION: &str = "0.1.0";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point2D {
    pub x_mm: f64,
    pub y_mm: f64,
}

impl Point2D {
    #[must_use]
    pub const fn new(x_mm: f64, y_mm: f64) -> Self {
        Self { x_mm, y_mm }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LayerClass {
    Internal,
    ExternalUncoated,
    ExternalConformal,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CopperLayer {
    pub name: String,
    pub index: u32,
    pub is_internal: bool,
    pub copper_oz: f64,
    pub layer_class: LayerClass,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DielectricLayer {
    pub name: String,
    pub thickness_mm: f64,
    pub er: f64,
    pub loss_tangent: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stackup {
    pub copper_layers: Vec<CopperLayer>,
    pub dielectrics: Vec<DielectricLayer>,
}

impl Stackup {
    #[must_use]
    pub fn layer_by_name(&self, name: &str) -> Option<&CopperLayer> {
        self.copper_layers.iter().find(|layer| layer.name == name)
    }

    #[must_use]
    pub fn layer_index(&self, name: &str) -> Option<u32> {
        self.layer_by_name(name).map(|layer| layer.index)
    }

    #[must_use]
    pub fn total_thickness_mm(&self) -> f64 {
        let dielectric_sum: f64 = self.dielectrics.iter().map(|d| d.thickness_mm).sum();
        let copper_sum: f64 = self
            .copper_layers
            .iter()
            .map(|c| c.copper_oz * crate::ecad::pcb::ipc2221::UM_PER_OZ_COPPER * 1e-3)
            .sum();
        dielectric_sum + copper_sum
    }

    #[must_use]
    pub fn span_overlaps(&self, start_a: &str, end_a: &str, start_b: &str, end_b: &str) -> bool {
        let (Some(sa), Some(ea), Some(sb), Some(eb)) = (
            self.layer_index(start_a),
            self.layer_index(end_a),
            self.layer_index(start_b),
            self.layer_index(end_b),
        ) else {
            return false;
        };
        let lo_a = sa.min(ea);
        let hi_a = sa.max(ea);
        let lo_b = sb.min(eb);
        let hi_b = sb.max(eb);
        lo_a <= hi_b && lo_b <= hi_a
    }

    #[must_use]
    pub fn layer_in_span(&self, layer: &str, start: &str, end: &str) -> bool {
        let (Some(idx), Some(s), Some(e)) = (
            self.layer_index(layer),
            self.layer_index(start),
            self.layer_index(end),
        ) else {
            return false;
        };
        let lo = s.min(e);
        let hi = s.max(e);
        idx >= lo && idx <= hi
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoardOutline {
    pub vertices: Vec<Point2D>,
}

impl BoardOutline {
    pub fn rect(min_x_mm: f64, min_y_mm: f64, max_x_mm: f64, max_y_mm: f64) -> Result<Self, PcbError> {
        if !min_x_mm.is_finite()
            || !min_y_mm.is_finite()
            || !max_x_mm.is_finite()
            || !max_y_mm.is_finite()
        {
            return Err(PcbError::NonFiniteValue {
                context: "BoardOutline::rect",
            });
        }
        if max_x_mm <= min_x_mm || max_y_mm <= min_y_mm {
            return Err(PcbError::InvalidOutline {
                reason: "rectangle bounds must have positive width and height",
            });
        }
        Ok(Self {
            vertices: vec![
                Point2D::new(min_x_mm, min_y_mm),
                Point2D::new(max_x_mm, min_y_mm),
                Point2D::new(max_x_mm, max_y_mm),
                Point2D::new(min_x_mm, max_y_mm),
            ],
        })
    }

    #[must_use]
    pub fn contains(&self, p: Point2D) -> bool {
        point_in_polygon(p, &self.vertices)
    }

    #[must_use]
    pub fn distance_to_edge_mm(&self, p: Point2D) -> f64 {
        dist_point_to_polygon_edge(p, &self.vertices)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    pub name: String,
    pub peak_voltage_v: f64,
    pub max_current_a: f64,
    pub temp_rise_c: f64,
    pub min_width_override_mm: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PadShape {
    Circle {
        diameter_mm: f64,
    },
    Rect {
        width_mm: f64,
        height_mm: f64,
    },
    RoundRect {
        width_mm: f64,
        height_mm: f64,
        radius_mm: f64,
    },
}

impl PadShape {
    #[must_use]
    pub fn clearance_radius_mm(self) -> f64 {
        match self {
            Self::Circle { diameter_mm } => diameter_mm * 0.5,
            Self::Rect { width_mm, height_mm }
            | Self::RoundRect { width_mm, height_mm, .. } => {
                let hw = width_mm * 0.5;
                let hh = height_mm * 0.5;
                (hw * hw + hh * hh).sqrt()
            }
        }
    }

    #[must_use]
    pub fn edge_radius_mm(self) -> f64 {
        match self {
            Self::Circle { diameter_mm } => diameter_mm * 0.5,
            Self::Rect { width_mm, height_mm }
            | Self::RoundRect { width_mm, height_mm, .. } => width_mm.max(height_mm) * 0.5,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pad {
    pub number: String,
    pub net: Option<String>,
    pub position: Point2D,
    pub layers: Vec<String>,
    pub shape: PadShape,
    pub drill_mm: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub reference: String,
    pub value: String,
    pub footprint: String,
    pub position: Point2D,
    pub rotation_deg: f64,
    pub layer: String,
    pub pads: Vec<Pad>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Via {
    pub net: String,
    pub position: Point2D,
    pub pad_diameter_mm: f64,
    pub drill_mm: f64,
    pub start_layer: String,
    pub end_layer: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TraceSegment {
    pub net: String,
    pub layer: String,
    pub start: Point2D,
    pub end: Point2D,
    pub width_mm: f64,
}

impl TraceSegment {
    #[must_use]
    pub fn length_mm(&self) -> f64 {
        crate::ecad::pcb::geom2d::dist_points(self.start, self.end)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiffPair {
    pub name: String,
    pub net_pos: String,
    pub net_neg: String,
    pub max_skew_mm: f64,
    pub target_zdiff_ohm: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrcRules {
    pub min_trace_width_mm: f64,
    pub min_clearance_mm: f64,
    pub min_annular_ring_mm: f64,
    pub edge_keepout_mm: f64,
    pub coated_external: bool,
    pub tolerance_mm: f64,
}

impl DrcRules {
    #[must_use]
    pub const fn ipc_class3() -> Self {
        Self {
            min_trace_width_mm: 0.127,
            min_clearance_mm: 0.127,
            min_annular_ring_mm: 0.05,
            edge_keepout_mm: 0.50,
            coated_external: false,
            tolerance_mm: 1e-6,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub name: String,
    pub version: String,
    pub outline: BoardOutline,
    pub stackup: Stackup,
    pub nets: Vec<Net>,
    pub components: Vec<Component>,
    pub vias: Vec<Via>,
    pub traces: Vec<TraceSegment>,
    pub diff_pairs: Vec<DiffPair>,
    pub rules: DrcRules,
}

impl Board {
    #[must_use]
    pub fn net_by_name(&self, name: &str) -> Option<&Net> {
        self.nets.iter().find(|net| net.name == name)
    }
}
