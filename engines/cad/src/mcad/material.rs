use arc_std::norms::materials::lookup_material;

use crate::mcad::error::GltfError;
use crate::mcad::num::{normalize_f32, validate_name};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceFinish {
    AsCast,
    Machined,
    Brushed,
    BlackOxide,
    HeatTint,
    Anodized,
    BeadBlasted,
    Matte,
    Glossy,
}

impl SurfaceFinish {
    #[must_use]
    pub fn parse(raw: Option<&str>) -> Option<Self> {
        match raw?.trim().to_ascii_lowercase().as_str() {
            "as_cast" | "ascast" | "cast" => Some(Self::AsCast),
            "machined" | "ground" | "turned" | "milled" => Some(Self::Machined),
            "brushed" => Some(Self::Brushed),
            "black_oxide" | "blackoxide" | "oxide" => Some(Self::BlackOxide),
            "heat_tint" | "heattint" => Some(Self::HeatTint),
            "anodized" => Some(Self::Anodized),
            "bead_blasted" | "beadblasted" => Some(Self::BeadBlasted),
            "matte" => Some(Self::Matte),
            "glossy" => Some(Self::Glossy),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AsCast => "as_cast",
            Self::Machined => "machined",
            Self::Brushed => "brushed",
            Self::BlackOxide => "black_oxide",
            Self::HeatTint => "heat_tint",
            Self::Anodized => "anodized",
            Self::BeadBlasted => "bead_blasted",
            Self::Matte => "matte",
            Self::Glossy => "glossy",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PbrMaterial {
    pub name: String,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub double_sided: bool,
    pub finish: SurfaceFinish,
}

impl PbrMaterial {
    #[must_use]
    pub fn from_engineering_name(material: &str, finish: Option<SurfaceFinish>) -> Self {
        let base = preset_for_name(material);
        match finish {
            Some(override_finish) if override_finish != base.finish => {
                apply_finish(base, override_finish)
            }
            _ => base,
        }
    }

    pub fn validate(&self) -> Result<(), GltfError> {
        validate_name(&self.name)?;
        for c in self.base_color {
            check_unit(c, &self.name, "base_color component must be finite in [0, 1]")?;
        }
        check_unit(self.metallic, &self.name, "metallic must be finite in [0, 1]")?;
        check_unit(self.roughness, &self.name, "roughness must be finite in [0, 1]")?;
        for c in self.emissive {
            check_unit(c, &self.name, "emissive component must be finite in [0, 1]")?;
        }
        Ok(())
    }
}

fn check_unit(val: f32, name: &str, reason: &'static str) -> Result<(), GltfError> {
    if !val.is_finite() || !(0.0..=1.0).contains(&val) {
        return Err(GltfError::InvalidMaterial { name: name.to_owned(), reason });
    }
    Ok(())
}

fn make_preset(
    name: &str,
    base_color: [f32; 4],
    metallic: f32,
    roughness: f32,
    finish: SurfaceFinish,
) -> PbrMaterial {
    let trimmed = name.trim();
    let label = if trimmed.is_empty() { "alloy" } else { trimmed };
    let [r, g, b, a] = base_color;
    PbrMaterial {
        name: label.to_owned(),
        base_color: [
            normalize_f32(r),
            normalize_f32(g),
            normalize_f32(b),
            normalize_f32(a),
        ],
        metallic: normalize_f32(metallic),
        roughness: normalize_f32(roughness),
        emissive: [0.0, 0.0, 0.0],
        double_sided: false,
        finish,
    }
}

fn finish_for_key(key: &str) -> SurfaceFinish {
    match key {
        "black_oxide" => SurfaceFinish::BlackOxide,
        "heat_tint" => SurfaceFinish::HeatTint,
        "cast_iron" => SurfaceFinish::AsCast,
        "bronze" | "brass" | "copper" | "c45" | "ct3" | "ct38" | "s355" | "q345" | "42crmo4"
        | "stainless_316l" => SurfaceFinish::Machined,
        "ti6al4v" => SurfaceFinish::BeadBlasted,
        "carbon" => SurfaceFinish::Glossy,
        "orange_anodized" | "al_6061" => SurfaceFinish::Anodized,
        _ => SurfaceFinish::Matte,
    }
}

fn preset_for_name(raw_name: &str) -> PbrMaterial {
    match lookup_material(raw_name) {
        Some(spec) => {
            let [r, g, b] = spec.rgb;
            make_preset(
                raw_name,
                [r, g, b, 1.0],
                spec.metallic,
                spec.roughness,
                finish_for_key(spec.key),
            )
        }
        None => make_preset(raw_name, [0.56, 0.60, 0.66, 1.0], 0.65, 0.42, SurfaceFinish::BeadBlasted),
    }
}

fn clamp01(v: f32) -> f32 {
    normalize_f32(v.clamp(0.0, 1.0))
}

fn apply_finish(mut mat: PbrMaterial, finish: SurfaceFinish) -> PbrMaterial {
    let [r, g, b, a] = mat.base_color;
    match finish {
        SurfaceFinish::AsCast => {
            mat.base_color = [clamp01(r * 0.72), clamp01(g * 0.72), clamp01(b * 0.74), a];
            mat.metallic = clamp01(mat.metallic * 0.72);
            mat.roughness = clamp01(mat.roughness.max(0.68));
        }
        SurfaceFinish::Machined => {
            mat.base_color = [clamp01(r * 1.06), clamp01(g * 1.06), clamp01(b * 1.06), a];
            mat.roughness = clamp01(mat.roughness.clamp(0.16, 0.26));
        }
        SurfaceFinish::Brushed => {
            mat.roughness = clamp01(mat.roughness.clamp(0.28, 0.40));
        }
        SurfaceFinish::BlackOxide => {
            mat.base_color = [0.14, 0.15, 0.18, a];
            mat.metallic = clamp01(mat.metallic.clamp(0.76, 0.86));
            mat.roughness = 0.38;
        }
        SurfaceFinish::HeatTint => {
            mat.base_color = [
                clamp01(r * 0.68 + 0.14),
                clamp01(g * 0.56 + 0.10),
                clamp01(b * 0.82 + 0.16),
                a,
            ];
            mat.metallic = clamp01(mat.metallic.max(0.86));
            mat.roughness = clamp01(mat.roughness.clamp(0.20, 0.30));
        }
        SurfaceFinish::Anodized => {
            mat.metallic = clamp01(mat.metallic * 0.92);
            mat.roughness = clamp01(mat.roughness.clamp(0.30, 0.42));
        }
        SurfaceFinish::BeadBlasted => {
            mat.roughness = clamp01(mat.roughness.clamp(0.48, 0.62));
        }
        SurfaceFinish::Matte => {
            mat.roughness = clamp01(mat.roughness.max(0.80));
        }
        SurfaceFinish::Glossy => {
            mat.roughness = clamp01(mat.roughness.min(0.16));
        }
    }
    mat.finish = finish;
    mat
}
