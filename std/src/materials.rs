#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaterialSpec {
    pub key: &'static str,
    pub name: &'static str,
    pub density_kg_m3: f64,
    pub youngs_gpa: f64,
    pub poisson: f64,
    pub yield_mpa: f64,
    pub s_ut_mpa: f64,
    pub s_uc_mpa: f64,
    pub is_brittle: bool,
    pub k_w_mk: f64,
    pub alpha_cte_inv_k: f64,
    pub rgb: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
}

const SS_ASME_IID: &[(f64, f64)] = &[
    (40.0, 138.0),
    (100.0, 138.0),
    (200.0, 128.0),
    (300.0, 117.0),
    (400.0, 110.0),
    (500.0, 104.0),
    (550.0, 98.0),
    (600.0, 80.0),
    (650.0, 50.0),
    (700.0, 30.0),
    (750.0, 18.0),
    (800.0, 11.0),
];

const CARBON_STEEL_FACTOR: &[(f64, f64)] = &[
    (40.0, 1.00),
    (100.0, 1.00),
    (200.0, 0.94),
    (300.0, 0.86),
    (375.0, 0.78),
    (425.0, 0.65),
    (475.0, 0.45),
    (525.0, 0.28),
    (600.0, 0.12),
];

const AL_6061_FACTOR: &[(f64, f64)] = &[
    (40.0, 1.00),
    (100.0, 0.95),
    (150.0, 0.72),
    (200.0, 0.40),
    (250.0, 0.15),
    (300.0, 0.05),
];

const CU_ALLOY_FACTOR: &[(f64, f64)] = &[
    (40.0, 1.00),
    (100.0, 0.92),
    (150.0, 0.84),
    (200.0, 0.72),
    (250.0, 0.56),
    (300.0, 0.40),
];

const CAST_IRON_FACTOR: &[(f64, f64)] = &[
    (40.0, 1.00),
    (200.0, 1.00),
    (300.0, 0.92),
    (350.0, 0.80),
    (400.0, 0.60),
];

fn interp_curve(curve: &[(f64, f64)], temp_c: f64) -> f64 {
    let Some(&(t_first, y_first)) = curve.first() else {
        return 0.0;
    };
    if temp_c <= t_first {
        return y_first;
    }
    let mut prev = (t_first, y_first);
    for &(t, y) in curve.iter().skip(1) {
        if temp_c <= t {
            let frac = (temp_c - prev.0) / (t - prev.0);
            return prev.1 + frac * (y - prev.1);
        }
        prev = (t, y);
    }
    prev.1
}

impl MaterialSpec {
    #[must_use]
    pub fn allowable_stress_mpa(&self, temp_c: f64) -> f64 {
        if !temp_c.is_finite() {
            return 0.0;
        }
        if self.key == "stainless_316l" {
            return interp_curve(SS_ASME_IID, temp_c);
        }
        let base = if self.is_brittle {
            self.s_ut_mpa / 4.0
        } else {
            (self.yield_mpa / 1.5).min(self.s_ut_mpa / 3.5)
        };
        let factor = match self.key {
            "cast_iron" => interp_curve(CAST_IRON_FACTOR, temp_c),
            "al_6061" | "orange_anodized" => interp_curve(AL_6061_FACTOR, temp_c),
            "copper" | "brass" | "bronze" => interp_curve(CU_ALLOY_FACTOR, temp_c),
            "c45" | "42crmo4" | "100cr6" | "s355" | "q345" | "ct38" | "ct3" | "black_oxide"
            | "heat_tint" => interp_curve(CARBON_STEEL_FACTOR, temp_c),
            "acetal" | "pvc" | "pa12" => {
                if temp_c <= 23.0 {
                    1.0
                } else if temp_c >= 80.0 {
                    0.35
                } else {
                    1.0 - 0.65 * (temp_c - 23.0) / 57.0
                }
            }
            _ => 1.0,
        };
        base * factor
    }
}

struct MaterialEntry {
    spec: MaterialSpec,
    aliases: &'static [&'static str],
    tokens: &'static [&'static str],
}

pub const S355: MaterialSpec = MaterialSpec {
    key: "s355",
    name: "S355",
    density_kg_m3: 7850.0,
    youngs_gpa: 210.0,
    poisson: 0.30,
    yield_mpa: 355.0,
    s_ut_mpa: 510.0,
    s_uc_mpa: 510.0,
    is_brittle: false,
    k_w_mk: 45.0,
    alpha_cte_inv_k: 12.0e-6,
    rgb: [0.78, 0.80, 0.84],
    metallic: 0.94,
    roughness: 0.22,
};

pub const Q345: MaterialSpec = MaterialSpec {
    key: "q345",
    name: "Q345",
    density_kg_m3: 7850.0,
    youngs_gpa: 206.0,
    poisson: 0.30,
    yield_mpa: 345.0,
    s_ut_mpa: 470.0,
    s_uc_mpa: 470.0,
    is_brittle: false,
    k_w_mk: 45.0,
    alpha_cte_inv_k: 12.0e-6,
    rgb: [0.78, 0.80, 0.84],
    metallic: 0.94,
    roughness: 0.22,
};

pub const CT38: MaterialSpec = MaterialSpec {
    key: "ct38",
    name: "CT38",
    density_kg_m3: 7850.0,
    youngs_gpa: 205.0,
    poisson: 0.29,
    yield_mpa: 230.0,
    s_ut_mpa: 380.0,
    s_uc_mpa: 380.0,
    is_brittle: false,
    k_w_mk: 50.0,
    alpha_cte_inv_k: 11.7e-6,
    rgb: [0.78, 0.80, 0.84],
    metallic: 0.94,
    roughness: 0.22,
};

pub const C30_37: MaterialSpec = MaterialSpec {
    key: "c30_37",
    name: "C30/37",
    density_kg_m3: 2500.0,
    youngs_gpa: 33.0,
    poisson: 0.20,
    yield_mpa: 30.0,
    s_ut_mpa: 2.9,
    s_uc_mpa: 30.0,
    is_brittle: true,
    k_w_mk: 1.7,
    alpha_cte_inv_k: 10.0e-6,
    rgb: [0.65, 0.65, 0.64],
    metallic: 0.0,
    roughness: 0.88,
};

pub const C40_50: MaterialSpec = MaterialSpec {
    key: "c40_50",
    name: "C40/50",
    density_kg_m3: 2500.0,
    youngs_gpa: 35.0,
    poisson: 0.20,
    yield_mpa: 40.0,
    s_ut_mpa: 3.5,
    s_uc_mpa: 40.0,
    is_brittle: true,
    k_w_mk: 1.7,
    alpha_cte_inv_k: 10.0e-6,
    rgb: [0.62, 0.62, 0.61],
    metallic: 0.0,
    roughness: 0.88,
};

pub const C45_STEEL: MaterialSpec = MaterialSpec {
    key: "c45",
    name: "C45_Steel",
    density_kg_m3: 7850.0,
    youngs_gpa: 205.0,
    poisson: 0.29,
    yield_mpa: 360.0,
    s_ut_mpa: 620.0,
    s_uc_mpa: 620.0,
    is_brittle: false,
    k_w_mk: 49.8,
    alpha_cte_inv_k: 11.5e-6,
    rgb: [0.78, 0.80, 0.84],
    metallic: 0.94,
    roughness: 0.22,
};

const MATERIALS: &[MaterialEntry] = &[
    MaterialEntry {
        spec: MaterialSpec {
            key: "black_oxide", name: "Black Oxide", density_kg_m3: 7850.0, youngs_gpa: 205.0,
            poisson: 0.29, yield_mpa: 360.0, s_ut_mpa: 620.0, s_uc_mpa: 620.0, is_brittle: false,
            k_w_mk: 49.8, alpha_cte_inv_k: 11.5e-6, rgb: [0.14, 0.15, 0.18], metallic: 0.82,
            roughness: 0.38,
        },
        aliases: &["blackoxide"],
        tokens: &[],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "heat_tint", name: "Heat Tint", density_kg_m3: 7850.0, youngs_gpa: 205.0,
            poisson: 0.29, yield_mpa: 360.0, s_ut_mpa: 620.0, s_uc_mpa: 620.0, is_brittle: false,
            k_w_mk: 49.8, alpha_cte_inv_k: 11.5e-6, rgb: [0.46, 0.38, 0.58], metallic: 0.90,
            roughness: 0.26,
        },
        aliases: &["heattint"],
        tokens: &[],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "cast_iron", name: "GX15_Cast_Iron", density_kg_m3: 7200.0, youngs_gpa: 110.0,
            poisson: 0.26, yield_mpa: 150.0, s_ut_mpa: 200.0, s_uc_mpa: 800.0, is_brittle: true,
            k_w_mk: 48.0, alpha_cte_inv_k: 10.5e-6, rgb: [0.22, 0.24, 0.28], metallic: 0.55,
            roughness: 0.68,
        },
        aliases: &[
            "castiron", "gx15", "engjl", "engjs", "engj", "gg20", "gg25", "gg30", "ggg40",
            "enjl1030",
        ],
        tokens: &["gg"],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "bronze", name: "CuSn_Bronze", density_kg_m3: 8800.0, youngs_gpa: 110.0,
            poisson: 0.34, yield_mpa: 140.0, s_ut_mpa: 310.0, s_uc_mpa: 310.0, is_brittle: false,
            k_w_mk: 60.0, alpha_cte_inv_k: 18.0e-6, rgb: [0.86, 0.60, 0.24], metallic: 0.92,
            roughness: 0.26,
        },
        aliases: &["cusn10p", "cusn10", "cusn12", "cusn", "phosphorbronze", "bronze"],
        tokens: &[],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "brass", name: "CuZn_Brass", density_kg_m3: 8500.0, youngs_gpa: 100.0,
            poisson: 0.34, yield_mpa: 140.0, s_ut_mpa: 340.0, s_uc_mpa: 340.0, is_brittle: false,
            k_w_mk: 120.0, alpha_cte_inv_k: 20.0e-6, rgb: [0.86, 0.60, 0.24], metallic: 0.92,
            roughness: 0.26,
        },
        aliases: &["brass", "cuzn"],
        tokens: &[],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "copper", name: "Copper", density_kg_m3: 8960.0, youngs_gpa: 117.0,
            poisson: 0.34, yield_mpa: 70.0, s_ut_mpa: 220.0, s_uc_mpa: 220.0, is_brittle: false,
            k_w_mk: 398.0, alpha_cte_inv_k: 16.5e-6, rgb: [0.82, 0.45, 0.30], metallic: 0.95,
            roughness: 0.24,
        },
        aliases: &["copper"],
        tokens: &["cu"],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "ti6al4v", name: "Ti_6Al_4V", density_kg_m3: 4430.0, youngs_gpa: 114.0,
            poisson: 0.34, yield_mpa: 880.0, s_ut_mpa: 950.0, s_uc_mpa: 970.0, is_brittle: false,
            k_w_mk: 6.7, alpha_cte_inv_k: 8.6e-6, rgb: [0.64, 0.62, 0.58], metallic: 0.90,
            roughness: 0.30,
        },
        aliases: &["ti6al4v", "ti64", "ti6", "titanium"],
        tokens: &["ti"],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "carbon", name: "CFRP", density_kg_m3: 1600.0, youngs_gpa: 70.0,
            poisson: 0.30, yield_mpa: 600.0, s_ut_mpa: 600.0, s_uc_mpa: 570.0, is_brittle: true,
            k_w_mk: 5.0, alpha_cte_inv_k: 0.5e-6, rgb: [0.10, 0.11, 0.13], metallic: 0.18,
            roughness: 0.32,
        },
        aliases: &["carbonfiber", "carbon", "cfrp"],
        tokens: &[],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "orange_anodized", name: "Anodized Orange", density_kg_m3: 2810.0,
            youngs_gpa: 71.7, poisson: 0.33, yield_mpa: 503.0, s_ut_mpa: 572.0, s_uc_mpa: 572.0,
            is_brittle: false, k_w_mk: 130.0, alpha_cte_inv_k: 23.4e-6,
            rgb: [0.95, 0.31, 0.05], metallic: 0.86, roughness: 0.28,
        },
        aliases: &[
            "al7075anodizedorange", "orangeanodized", "anodizedorange", "tpu95aorange", "orange",
        ],
        tokens: &[],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "pa12", name: "PA12_Nylon", density_kg_m3: 1010.0, youngs_gpa: 1.7,
            poisson: 0.40, yield_mpa: 48.0, s_ut_mpa: 50.0, s_uc_mpa: 60.0, is_brittle: false,
            k_w_mk: 0.25, alpha_cte_inv_k: 105.0e-6, rgb: [0.11, 0.12, 0.14], metallic: 0.08,
            roughness: 0.66,
        },
        aliases: &["mjfpa12", "pa12nylon", "pa12", "nylon"],
        tokens: &[],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "stainless_316l", name: "Stainless_316L", density_kg_m3: 8000.0,
            youngs_gpa: 193.0, poisson: 0.30, yield_mpa: 205.0, s_ut_mpa: 515.0, s_uc_mpa: 515.0,
            is_brittle: false, k_w_mk: 16.3, alpha_cte_inv_k: 16.0e-6,
            rgb: [0.88, 0.90, 0.93], metallic: 0.96, roughness: 0.12,
        },
        aliases: &[
            "sml316l", "stainless316l", "stainlesssteel", "stainless", "316l", "304ss", "316ss",
            "ss304", "ss316", "14301", "14404", "chrome",
        ],
        tokens: &["304", "316"],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "al_6061", name: "Al_6061", density_kg_m3: 2700.0, youngs_gpa: 69.0,
            poisson: 0.33, yield_mpa: 276.0, s_ut_mpa: 310.0, s_uc_mpa: 310.0, is_brittle: false,
            k_w_mk: 167.0, alpha_cte_inv_k: 23.6e-6, rgb: [0.76, 0.78, 0.82], metallic: 0.88,
            roughness: 0.30,
        },
        aliases: &[
            "aluminum", "aluminium", "al6061", "al7075", "6061t6", "7075t6", "6061", "7075",
            "almg", "alsi", "alum",
        ],
        tokens: &["al"],
    },
    MaterialEntry { spec: S355, aliases: &["s355"], tokens: &[] },
    MaterialEntry { spec: Q345, aliases: &["q345"], tokens: &[] },
    MaterialEntry { spec: CT38, aliases: &["ct38"], tokens: &[] },
    MaterialEntry {
        spec: MaterialSpec {
            key: "ct3", name: "CT3_Steel", density_kg_m3: 7850.0, youngs_gpa: 205.0,
            poisson: 0.29, yield_mpa: 235.0, s_ut_mpa: 375.0, s_uc_mpa: 375.0, is_brittle: false,
            k_w_mk: 50.0, alpha_cte_inv_k: 11.7e-6, rgb: [0.78, 0.80, 0.84], metallic: 0.94,
            roughness: 0.22,
        },
        aliases: &["ct3", "s235"],
        tokens: &[],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "42crmo4", name: "42CrMo4_Steel", density_kg_m3: 7850.0, youngs_gpa: 210.0,
            poisson: 0.29, yield_mpa: 650.0, s_ut_mpa: 900.0, s_uc_mpa: 900.0, is_brittle: false,
            k_w_mk: 42.6, alpha_cte_inv_k: 12.0e-6, rgb: [0.78, 0.80, 0.84], metallic: 0.94,
            roughness: 0.22,
        },
        aliases: &["42crmo4", "4140"],
        tokens: &[],
    },
    MaterialEntry { spec: C45_STEEL, aliases: &["c45e", "c45", "40cr", "1045", "a36", "steel"], tokens: &[] },
    MaterialEntry { spec: C30_37, aliases: &["c3037"], tokens: &[] },
    MaterialEntry { spec: C40_50, aliases: &["c4050"], tokens: &[] },
    MaterialEntry {
        spec: MaterialSpec {
            key: "fr4", name: "FR-4", density_kg_m3: 1850.0, youngs_gpa: 24.0,
            poisson: 0.15, yield_mpa: 300.0, s_ut_mpa: 310.0, s_uc_mpa: 415.0, is_brittle: true,
            k_w_mk: 0.3, alpha_cte_inv_k: 14.0e-6, rgb: [0.12, 0.29, 0.95], metallic: 0.15,
            roughness: 0.35,
        },
        aliases: &["fr4", "soldermask", "pcb"],
        tokens: &[],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "nbr", name: "NBR_Rubber", density_kg_m3: 1150.0, youngs_gpa: 0.05,
            poisson: 0.45, yield_mpa: 15.0, s_ut_mpa: 18.0, s_uc_mpa: 25.0, is_brittle: false,
            k_w_mk: 0.2, alpha_cte_inv_k: 200.0e-6, rgb: [0.12, 0.12, 0.13], metallic: 0.0,
            roughness: 0.85,
        },
        aliases: &["rubber", "silicone", "viton", "elastomer", "nbr", "epdm", "fkm", "ptfe"],
        tokens: &[],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "oak", name: "Oak", density_kg_m3: 700.0, youngs_gpa: 11.0,
            poisson: 0.35, yield_mpa: 40.0, s_ut_mpa: 90.0, s_uc_mpa: 50.0, is_brittle: false,
            k_w_mk: 0.17, alpha_cte_inv_k: 5.0e-6, rgb: [0.68, 0.50, 0.32], metallic: 0.0,
            roughness: 0.78,
        },
        aliases: &["oak", "wood", "timber", "beech", "walnut"],
        tokens: &[],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "100cr6", name: "100Cr6", density_kg_m3: 7810.0, youngs_gpa: 210.0,
            poisson: 0.30, yield_mpa: 2030.0, s_ut_mpa: 2240.0, s_uc_mpa: 2240.0, is_brittle: false,
            k_w_mk: 46.6, alpha_cte_inv_k: 11.9e-6, rgb: [0.82, 0.84, 0.87], metallic: 0.95,
            roughness: 0.16,
        },
        aliases: &["100cr6", "52100", "bearingsteel"],
        tokens: &[],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "acetal", name: "Acetal_POM", density_kg_m3: 1410.0, youngs_gpa: 3.0,
            poisson: 0.35, yield_mpa: 65.0, s_ut_mpa: 68.0, s_uc_mpa: 110.0, is_brittle: false,
            k_w_mk: 0.31, alpha_cte_inv_k: 110.0e-6, rgb: [0.92, 0.92, 0.90], metallic: 0.0,
            roughness: 0.45,
        },
        aliases: &["acetal", "polyoxymethylene", "delrin", "pom"],
        tokens: &[],
    },
    MaterialEntry {
        spec: MaterialSpec {
            key: "pvc", name: "PVC-U", density_kg_m3: 1400.0, youngs_gpa: 3.0,
            poisson: 0.38, yield_mpa: 50.0, s_ut_mpa: 52.0, s_uc_mpa: 65.0, is_brittle: false,
            k_w_mk: 0.19, alpha_cte_inv_k: 70.0e-6, rgb: [0.46, 0.48, 0.50], metallic: 0.0,
            roughness: 0.55,
        },
        aliases: &["pvcu", "upvc", "pvc", "polyvinylchloride"],
        tokens: &[],
    },
];

fn normalize_key(raw: &str) -> String {
    raw.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|ch| ch.to_ascii_lowercase())
        .collect()
}

fn has_token(lower: &str, token: &str) -> bool {
    lower
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .any(|word| word == token)
}

#[must_use]
pub fn lookup_material(name: &str) -> Option<&'static MaterialSpec> {
    let key = normalize_key(name);
    if key.is_empty() {
        return None;
    }
    if key == "oxide" {
        return MATERIALS.first().map(|entry| &entry.spec);
    }
    if let Some(entry) = MATERIALS
        .iter()
        .find(|entry| entry.spec.key == key || entry.aliases.contains(&key.as_str()))
    {
        return Some(&entry.spec);
    }
    let lower = name.trim().to_ascii_lowercase();
    MATERIALS
        .iter()
        .find(|entry| {
            entry.aliases.iter().any(|alias| key.contains(alias))
                || entry.tokens.iter().any(|token| has_token(&lower, token))
        })
        .map(|entry| &entry.spec)
}

#[cfg(test)]
mod tests {
    use super::lookup_material;

    #[test]
    fn canonical_yields_and_aliases_match() {
        assert_eq!(lookup_material("CuSn10P").map(|m| m.yield_mpa), Some(140.0));
        assert_eq!(lookup_material("GX15-32").map(|m| m.yield_mpa), Some(150.0));
        assert_eq!(lookup_material("EN-GJL-200").map(|m| m.yield_mpa), Some(150.0));
        assert_eq!(lookup_material("Steel C45").map(|m| m.yield_mpa), Some(360.0));
        assert_eq!(lookup_material("42CrMo4").map(|m| m.yield_mpa), Some(650.0));
        assert_eq!(lookup_material("Steel CT3").map(|m| m.yield_mpa), Some(235.0));
        assert_eq!(lookup_material("CT38").map(|m| m.yield_mpa), Some(230.0));
        assert_eq!(lookup_material("S355").map(|m| m.yield_mpa), Some(355.0));
        assert_eq!(lookup_material("Ti-6Al-4V").map(|m| m.yield_mpa), Some(880.0));
        assert_eq!(lookup_material("Al 6061-T6").map(|m| m.density_kg_m3), Some(2700.0));
        assert_eq!(lookup_material("NBR rubber").map(|m| m.youngs_gpa), Some(0.05));
        assert_eq!(lookup_material("oxide").map(|m| m.key), Some("black_oxide"));
        assert!(lookup_material("").is_none());
        assert!(lookup_material("unobtainium").is_none());
    }

    #[test]
    fn brittle_thermal_and_high_temp_allowable() {
        let ci = lookup_material("EN-GJL-200");
        assert!(ci.is_some());
        let Some(ci) = ci else { return };
        assert!(ci.is_brittle);
        assert_eq!((ci.s_ut_mpa, ci.s_uc_mpa), (200.0, 800.0));
        assert!((ci.allowable_stress_mpa(20.0) - 50.0).abs() < 1e-9);
        assert!(ci.allowable_stress_mpa(350.0) < ci.allowable_stress_mpa(20.0));

        let ss = lookup_material("304SS");
        assert!(ss.is_some());
        let Some(ss) = ss else { return };
        assert!(!ss.is_brittle);
        assert!((ss.allowable_stress_mpa(20.0) - 138.0).abs() < 1e-9);
        assert!((ss.allowable_stress_mpa(600.0) - 80.0).abs() < 1e-9);
        assert!((ss.allowable_stress_mpa(700.0) - 30.0).abs() < 1e-9);
        assert!(ss.k_w_mk > 15.0 && ss.alpha_cte_inv_k > 10.0e-6);

        let cu = lookup_material("Copper");
        assert!(cu.is_some_and(|m| m.k_w_mk > 390.0));
        assert!(lookup_material("POM").is_some_and(|m| m.s_uc_mpa > m.s_ut_mpa));
        assert!(lookup_material("PVC-U").is_some_and(|m| m.k_w_mk < 0.25));
    }
}
