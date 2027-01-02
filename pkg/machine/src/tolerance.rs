pub mod drf;
pub mod skin;

use crate::fit::limits_um;
use crate::model::Node;
use crate::value::Value;

pub use drf::{
    BearingMisalignment, ChainLink, DatumFeature, DatumGeom, DrfFrame, DrfMask, StackupReport,
    bearing_misalignment, build_drf_mask, evaluate_stackup, solve_drf,
};
pub use skin::{SkinSample, sample_skin_model, skin_radial_error, worst_skin_clearance_mm};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sdt {
    pub rx: f64,
    pub ry: f64,
    pub rz: f64,
    pub tx: f64,
    pub ty: f64,
    pub tz: f64,
}

impl Sdt {
    #[must_use]
    pub const fn zero() -> Self {
        Self {
            rx: 0.0,
            ry: 0.0,
            rz: 0.0,
            tx: 0.0,
            ty: 0.0,
            tz: 0.0,
        }
    }

    #[must_use]
    pub fn sum(self, other: Self) -> Self {
        Self {
            rx: self.rx + other.rx,
            ry: self.ry + other.ry,
            rz: self.rz + other.rz,
            tx: self.tx + other.tx,
            ty: self.ty + other.ty,
            tz: self.tz + other.tz,
        }
    }

    #[must_use]
    pub fn abs(self) -> Self {
        Self {
            rx: self.rx.abs(),
            ry: self.ry.abs(),
            rz: self.rz.abs(),
            tx: self.tx.abs(),
            ty: self.ty.abs(),
            tz: self.tz.abs(),
        }
    }

    #[must_use]
    pub fn scale(self, k: f64) -> Self {
        Self {
            rx: self.rx * k,
            ry: self.ry * k,
            rz: self.rz * k,
            tx: self.tx * k,
            ty: self.ty * k,
            tz: self.tz * k,
        }
    }

    #[must_use]
    pub fn sq_add(self, other: Self) -> Self {
        Self {
            rx: self.rx + other.rx * other.rx,
            ry: self.ry + other.ry * other.ry,
            rz: self.rz + other.rz * other.rz,
            tx: self.tx + other.tx * other.tx,
            ty: self.ty + other.ty * other.ty,
            tz: self.tz + other.tz * other.tz,
        }
    }

    #[must_use]
    pub fn sqrt(self) -> Self {
        Self {
            rx: self.rx.max(0.0).sqrt(),
            ry: self.ry.max(0.0).sqrt(),
            rz: self.rz.max(0.0).sqrt(),
            tx: self.tx.max(0.0).sqrt(),
            ty: self.ty.max(0.0).sqrt(),
            tz: self.tz.max(0.0).sqrt(),
        }
    }

    #[must_use]
    pub fn trans_norm(self) -> f64 {
        (self.tx * self.tx + self.ty * self.ty + self.tz * self.tz).sqrt()
    }

    #[must_use]
    pub fn rot_norm(self) -> f64 {
        (self.rx * self.rx + self.ry * self.ry + self.rz * self.rz).sqrt()
    }

    #[must_use]
    pub fn transform_point(self, p: [f64; 3], origin: [f64; 3]) -> [f64; 3] {
        let r = [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];
        let w = [self.rx, self.ry, self.rz];
        let cross = [
            w[1] * r[2] - w[2] * r[1],
            w[2] * r[0] - w[0] * r[2],
            w[0] * r[1] - w[1] * r[0],
        ];
        [
            p[0] + self.tx + cross[0],
            p[1] + self.ty + cross[1],
            p[2] + self.tz + cross[2],
        ]
    }

    #[must_use]
    pub fn adjoint(self, rot: [[f64; 3]; 3], trans: [f64; 3]) -> Self {
        let mul = |v: [f64; 3]| {
            [
                rot[0][0] * v[0] + rot[0][1] * v[1] + rot[0][2] * v[2],
                rot[1][0] * v[0] + rot[1][1] * v[1] + rot[1][2] * v[2],
                rot[2][0] * v[0] + rot[2][1] * v[1] + rot[2][2] * v[2],
            ]
        };
        let w = mul([self.rx, self.ry, self.rz]);
        let v = mul([self.tx, self.ty, self.tz]);
        let t_cross_w = [
            trans[1] * w[2] - trans[2] * w[1],
            trans[2] * w[0] - trans[0] * w[2],
            trans[0] * w[1] - trans[1] * w[0],
        ];
        Self {
            rx: w[0],
            ry: w[1],
            rz: w[2],
            tx: v[0] + t_cross_w[0],
            ty: v[1] + t_cross_w[1],
            tz: v[2] + t_cross_w[2],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GdtKind {
    Flatness,
    Straightness,
    Roundness,
    Cylindricity,
    Parallelism,
    Perpendicularity,
    Angularity,
    Position,
    Concentricity,
    Symmetry,
    Runout,
    TotalRunout,
    ProfileSurface,
    ProfileLine,
}

impl GdtKind {
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "flatness" => Some(Self::Flatness),
            "straightness" => Some(Self::Straightness),
            "roundness" | "circularity" => Some(Self::Roundness),
            "cylindricity" => Some(Self::Cylindricity),
            "parallelism" => Some(Self::Parallelism),
            "perpendicularity" => Some(Self::Perpendicularity),
            "angularity" => Some(Self::Angularity),
            "position" => Some(Self::Position),
            "concentricity" => Some(Self::Concentricity),
            "symmetry" => Some(Self::Symmetry),
            "run-out" | "runout" => Some(Self::Runout),
            "total run-out" | "total_runout" | "total runout" => Some(Self::TotalRunout),
            "profile of a surface" | "surface profile" => Some(Self::ProfileSurface),
            "profile of a line" | "line profile" => Some(Self::ProfileLine),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToleranceCallout {
    pub path: String,
    pub face: String,
    pub kind: GdtKind,
    pub zone_mm: f64,
    pub span_mm: f64,
    pub material: Option<char>,
    pub mmc_bonus_mm: f64,
    pub drf: Vec<(String, Option<char>)>,
    pub axis: [f64; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct FitTolerance {
    pub name: String,
    pub nominal_mm: f64,
    pub hole_class: String,
    pub shaft_class: String,
    pub c_min_mm: f64,
    pub c_max_mm: f64,
    pub half_band_mm: f64,
}

#[must_use]
pub fn fit_tolerance(
    name: &str,
    nominal_mm: f64,
    hole_class: &str,
    shaft_class: &str,
) -> Option<FitTolerance> {
    let (h_hi_um, h_lo_um) = limits_um(nominal_mm, hole_class)?;
    let (s_hi_um, s_lo_um) = limits_um(nominal_mm, shaft_class)?;
    let c_min_mm = (h_lo_um - s_hi_um) * 1e-3;
    let c_max_mm = (h_hi_um - s_lo_um) * 1e-3;
    let half_band_mm = (c_max_mm - c_min_mm).abs() * 0.5;
    Some(FitTolerance {
        name: name.to_owned(),
        nominal_mm,
        hole_class: hole_class.to_owned(),
        shaft_class: shaft_class.to_owned(),
        c_min_mm,
        c_max_mm,
        half_band_mm,
    })
}

#[must_use]
pub fn sdt_bound_from_callout(c: &ToleranceCallout) -> Sdt {
    let t = c.zone_mm.max(0.0);
    let len = c.span_mm.max(1e-3);
    let bonus = if c.material == Some('M') || c.material == Some('L') {
        c.mmc_bonus_mm.max(0.0)
    } else {
        0.0
    };
    let eff = t + bonus;
    match c.kind {
        GdtKind::Flatness | GdtKind::Straightness => Sdt {
            tz: t * 0.5,
            ..Sdt::zero()
        },
        GdtKind::Roundness | GdtKind::Cylindricity => Sdt {
            tx: t * 0.5,
            ty: t * 0.5,
            ..Sdt::zero()
        },
        GdtKind::Parallelism | GdtKind::Perpendicularity | GdtKind::Angularity => Sdt {
            rx: t / len,
            ry: t / len,
            ..Sdt::zero()
        },
        GdtKind::Position | GdtKind::Concentricity | GdtKind::Symmetry => Sdt {
            tx: eff * 0.5,
            ty: eff * 0.5,
            rx: eff / len,
            ry: eff / len,
            ..Sdt::zero()
        },
        GdtKind::Runout | GdtKind::TotalRunout => Sdt {
            tx: t * 0.5,
            ty: t * 0.5,
            rx: t / len,
            ry: t / len,
            ..Sdt::zero()
        },
        GdtKind::ProfileSurface | GdtKind::ProfileLine => Sdt {
            tz: t * 0.5,
            rx: t / len,
            ry: t / len,
            ..Sdt::zero()
        },
    }
}

fn parse_drf_entry(raw: &str) -> (String, Option<char>) {
    let trimmed = raw.trim();
    if let Some((base, rest)) = trimmed.split_once('(') {
        let modifier = rest
            .strip_suffix(')')
            .and_then(|inner| inner.trim().chars().next())
            .map(|ch| ch.to_ascii_uppercase());
        (base.trim().to_owned(), modifier)
    } else {
        (trimmed.to_owned(), None)
    }
}

fn parse_callout_value(path: &str, value: &Value) -> Option<ToleranceCallout> {
    let kind_name = value.field("tolerance")?.text()?;
    let kind = GdtKind::from_name(kind_name)?;
    let zone_mm = value.field("value").and_then(Value::number)?.base * 1000.0;
    let span_mm = value
        .field("span")
        .and_then(Value::number)
        .map_or(10.0, |q| (q.base * 1000.0).max(1e-3));
    let face = value
        .field("face")
        .and_then(Value::text)
        .unwrap_or("side")
        .to_owned();
    let material = match value.field("material").and_then(Value::text) {
        Some("most") => Some('M'),
        Some("least") => Some('L'),
        _ => None,
    };
    let mmc_bonus_mm = value
        .field("bonus")
        .and_then(Value::number)
        .map_or(0.0, |q| (q.base * 1000.0).max(0.0));
    let drf = match value.field("to") {
        Some(Value::List(items)) => items
            .iter()
            .filter_map(Value::text)
            .map(parse_drf_entry)
            .collect(),
        Some(Value::Text(one)) => one.split('-').map(parse_drf_entry).collect(),
        _ => Vec::new(),
    };
    Some(ToleranceCallout {
        path: path.to_owned(),
        face,
        kind,
        zone_mm,
        span_mm,
        material,
        mmc_bonus_mm,
        drf,
        axis: [0.0, 0.0, 1.0],
    })
}

#[must_use]
pub fn collect_callouts(root: &Node) -> Vec<ToleranceCallout> {
    let mut out = Vec::new();
    for node in root.walk() {
        let items = match node.hint("cad", "marks") {
            Some(Value::List(items)) => items.as_slice(),
            Some(one) => std::slice::from_ref(one),
            None => &[],
        };
        for value in items {
            if let Some(callout) = parse_callout_value(&node.path, value) {
                out.push(callout);
            }
        }
    }
    out
}
