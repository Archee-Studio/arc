use crate::error::GltfError;
use crate::num::{normalize_f32, validate_name};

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
        let key = normalize_key(material);
        let base = preset_for_key(material, &key);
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

fn normalize_key(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        }
    }
    out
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
    PbrMaterial {
        name: label.to_owned(),
        base_color: [
            normalize_f32(base_color[0]),
            normalize_f32(base_color[1]),
            normalize_f32(base_color[2]),
            normalize_f32(base_color[3]),
        ],
        metallic: normalize_f32(metallic),
        roughness: normalize_f32(roughness),
        emissive: [0.0, 0.0, 0.0],
        double_sided: false,
        finish,
    }
}

fn preset_for_key(raw_name: &str, key: &str) -> PbrMaterial {
    match key {
        "c45" | "c45e" | "40cr" | "steel" | "stainless" | "304" | "316" | "316l" | "s355"
        | "a36" | "1045" | "4140" => {
            make_preset(raw_name, [0.78, 0.80, 0.84, 1.0], 0.94, 0.22, SurfaceFinish::Machined)
        }
        "gx15" | "castiron" | "gg20" | "gg25" | "ggg40" | "enjl1030" => {
            make_preset(raw_name, [0.22, 0.24, 0.28, 1.0], 0.55, 0.68, SurfaceFinish::AsCast)
        }
        "cusn10p" | "bronze" | "phosphorbronze" | "cusn12" | "brass" => {
            make_preset(raw_name, [0.86, 0.60, 0.24, 1.0], 0.92, 0.26, SurfaceFinish::Machined)
        }
        "blackoxide" | "oxide" => {
            make_preset(raw_name, [0.14, 0.15, 0.18, 1.0], 0.82, 0.38, SurfaceFinish::BlackOxide)
        }
        "heattint" => {
            make_preset(raw_name, [0.46, 0.38, 0.58, 1.0], 0.90, 0.26, SurfaceFinish::HeatTint)
        }
        "titanium" | "ti6al4v" | "ti64" => {
            make_preset(raw_name, [0.64, 0.62, 0.58, 1.0], 0.90, 0.30, SurfaceFinish::BeadBlasted)
        }
        "carbon" | "cfrp" | "carbonfiber" => {
            make_preset(raw_name, [0.10, 0.11, 0.13, 1.0], 0.18, 0.32, SurfaceFinish::Glossy)
        }
        "al7075anodizedorange" | "orangeanodized" | "anodizedorange" | "tpu95aorange" | "orange" => {
            make_preset(raw_name, [0.95, 0.31, 0.05, 1.0], 0.86, 0.28, SurfaceFinish::Anodized)
        }
        "mjfpa12" | "pa12" | "nylon" | "pa12nylon" => {
            make_preset(raw_name, [0.11, 0.12, 0.14, 1.0], 0.08, 0.66, SurfaceFinish::Matte)
        }
        "sml316l" | "stainless316l" | "chrome" => {
            make_preset(raw_name, [0.88, 0.90, 0.93, 1.0], 0.96, 0.12, SurfaceFinish::Machined)
        }
        "aluminum" | "aluminium" | "6061" | "6061t6" | "7075" | "7075t6" | "al6061" | "al7075" => {
            make_preset(raw_name, [0.76, 0.78, 0.82, 1.0], 0.88, 0.30, SurfaceFinish::Anodized)
        }
        "fr4" | "pcb" | "soldermask" => {
            make_preset(raw_name, [0.12, 0.29, 0.95, 1.0], 0.15, 0.35, SurfaceFinish::Matte)
        }
        "nbr" | "rubber" | "silicone" | "epdm" | "fkm" | "viton" | "elastomer" => {
            make_preset(raw_name, [0.12, 0.12, 0.13, 1.0], 0.0, 0.85, SurfaceFinish::Matte)
        }
        _ => {
            if key.contains("blackoxide") {
                make_preset(raw_name, [0.14, 0.15, 0.18, 1.0], 0.82, 0.38, SurfaceFinish::BlackOxide)
            } else if key.contains("heattint") {
                make_preset(raw_name, [0.46, 0.38, 0.58, 1.0], 0.90, 0.26, SurfaceFinish::HeatTint)
            } else if key.contains("castiron") || key.contains("gx15") {
                make_preset(raw_name, [0.22, 0.24, 0.28, 1.0], 0.55, 0.68, SurfaceFinish::AsCast)
            } else if key.contains("bronze") || key.contains("cusn") {
                make_preset(raw_name, [0.86, 0.60, 0.24, 1.0], 0.92, 0.26, SurfaceFinish::Machined)
            } else if key.contains("titanium") || key.contains("ti6al4v") {
                make_preset(raw_name, [0.64, 0.62, 0.58, 1.0], 0.90, 0.30, SurfaceFinish::BeadBlasted)
            } else if key.contains("carbon") || key.contains("cfrp") {
                make_preset(raw_name, [0.10, 0.11, 0.13, 1.0], 0.18, 0.32, SurfaceFinish::Glossy)
            } else if key.contains("orange") {
                make_preset(raw_name, [0.95, 0.31, 0.05, 1.0], 0.86, 0.28, SurfaceFinish::Anodized)
            } else if key.contains("pa12") || key.contains("nylon") {
                make_preset(raw_name, [0.11, 0.12, 0.14, 1.0], 0.08, 0.66, SurfaceFinish::Matte)
            } else if key.contains("316") || key.contains("stainless") || key.contains("chrome") {
                make_preset(raw_name, [0.88, 0.90, 0.93, 1.0], 0.96, 0.12, SurfaceFinish::Machined)
            } else if key.contains("alum") || key.contains("6061") || key.contains("7075") {
                make_preset(raw_name, [0.76, 0.78, 0.82, 1.0], 0.88, 0.30, SurfaceFinish::Anodized)
            } else if key.contains("steel") || key.contains("c45") || key.contains("40cr") {
                make_preset(raw_name, [0.78, 0.80, 0.84, 1.0], 0.94, 0.22, SurfaceFinish::Machined)
            } else if key.contains("fr4") || key.contains("pcb") {
                make_preset(raw_name, [0.12, 0.29, 0.95, 1.0], 0.15, 0.35, SurfaceFinish::Matte)
            } else if key.contains("nbr") || key.contains("rubber") || key.contains("silicone") {
                make_preset(raw_name, [0.12, 0.12, 0.13, 1.0], 0.0, 0.85, SurfaceFinish::Matte)
            } else {
                make_preset(raw_name, [0.56, 0.60, 0.66, 1.0], 0.65, 0.42, SurfaceFinish::BeadBlasted)
            }
        }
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
