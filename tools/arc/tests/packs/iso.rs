mod bolting;
mod fits;
mod gearing;
mod general;
mod surface;

use crate::judge::verify_loaded;

use arc_design::{bundled, share};

const ISO_PACKS: [(&str, usize); 5] = [
    ("std/gearing.arql", 10),
    ("std/fits.arql", 10),
    ("std/general.arql", 9),
    ("std/surface.arql", 12),
    ("std/bolting.arql", 11),
];

#[test]
fn all_iso_packs_embedded_and_parse_cleanly() {
    let shared = share();
    let mut total = 0;
    for (pack, expected_count) in ISO_PACKS {
        let name = pack.strip_prefix("std/").unwrap();
        assert!(
            shared.rules.iter().any(|(known, _)| *known == name),
            "{pack} missing from share().rules"
        );
        let text = bundled(pack).unwrap_or_else(|| panic!("{pack} missing from bundled()"));
        assert!(text.len() <= 20_480, "{pack} too big: {} B", text.len());
        let src = arc_syntax::Source::new(pack, text);
        let (file, reports) = arc_syntax::parse(&src);
        assert!(reports.is_empty(), "{pack} parse reports: {reports:?}");
        assert_eq!(
            file.rules.len(),
            expected_count,
            "{pack} rule count mismatch"
        );
        total += file.rules.len();
    }
    assert_eq!(total, 52);
}

#[test]
fn targeted_iso_violations_fire() {
    let cases = [
        (
            "it6_coarse_ra",
            "std/fits.arql",
            vec!["it_grade_ra_compatibility", "precision_fit_roughness_floor"],
            "part toleranced_surface { in it_grade: number\n in nominal_mm: number\n in ra_um: number }\npart cell { s = toleranced_surface { it_grade = 6, nominal_mm = 16, ra_um = 6.3 } }",
        ),
        (
            "al_flange_no_washer",
            "std/bolting.arql",
            vec!["soft_flange_washer_guard"],
            "part bolted_joint { in bolt_material: text\n in nut_material: text\n in has_anti_seize: flag\n in yield_utilization: number\n in bolt_class: text\n in mu: number\n in thread: text\n in torque_nm: number\n in states_friction_mu: flag\n in states_lubrication: flag\n in clamped_material: text\n in max_axial_force_n: number\n in bearing_area_mm2: number\n in has_washer: flag }\npart cell { j = bolted_joint { bolt_material = \"steel\", nut_material = \"steel\", has_anti_seize = true, yield_utilization = 0.6, bolt_class = \"10.9\", mu = 0.14, thread = \"M12\", torque_nm = 128, states_friction_mu = true, states_lubrication = true, clamped_material = \"cast_aluminum\", max_axial_force_n = 15000, bearing_area_mm2 = 100, has_washer = false } }",
        ),
        (
            "as_cast_impossible_ra",
            "std/surface.arql",
            vec!["process_ra_casting_forming", "ra_cost_multiplier_guard"],
            "part manufactured_surface { in process: text\n in ra_um: number\n in is_functional_seal_or_bearing: flag }\npart cell { s = manufactured_surface { process = \"sand_casting\", ra_um = 0.4, is_functional_seal_or_bearing = false } }",
        ),
        (
            "iso2768_mk_violation",
            "std/general.arql",
            vec!["iso2768_2_flatness_tol", "iso2768_2_perpendicularity_tol"],
            "part surface_feature { in has_individual_gdt: flag\n in nominal_len_mm: number\n in shorter_side_mm: number\n in gdt_class: text\n in flatness_mm: number\n in perp_mm: number }\npart cell { s = surface_feature { has_individual_gdt = false, nominal_len_mm = 80, shorter_side_mm = 80, gdt_class = \"K\", flatness_mm = 0.35, perp_mm = 0.55 } }",
        ),
        (
            "stainless_a4_galling",
            "std/bolting.arql",
            vec!["stainless_galling_lubricant_guard"],
            "part bolted_joint { in bolt_material: text\n in nut_material: text\n in has_anti_seize: flag\n in yield_utilization: number\n in bolt_class: text\n in mu: number\n in thread: text\n in torque_nm: number\n in states_friction_mu: flag\n in states_lubrication: flag\n in clamped_material: text\n in max_axial_force_n: number\n in bearing_area_mm2: number\n in has_washer: flag }\npart cell { j = bolted_joint { bolt_material = \"A4-80\", nut_material = \"A4\", has_anti_seize = false, yield_utilization = 0.85, bolt_class = \"A4\", mu = 0.2, thread = \"M12\", torque_nm = 60, states_friction_mu = true, states_lubrication = false, clamped_material = \"structural_steel\", max_axial_force_n = 10000, bearing_area_mm2 = 100, has_washer = true } }",
        ),
        (
            "housing_fa_exceeded",
            "std/gearing.arql",
            vec!["gear_housing_center_distance_tol"],
            "part gear_housing { in center_distance_mm: number\n in gear_grade: number\n in center_distance_tol_um: number\n in standard: text\n in tol_zone_letter: text\n in tol_zone_grade: number\n in facewidth_mm: number\n in bearing_span_mm: number\n in fx_um: number\n in fx_prime_um: number\n in fy_um: number\n in fy_prime_um: number }\npart cell { h = gear_housing { center_distance_mm = 80, gear_grade = 6, center_distance_tol_um = 30, standard = \"ISO\", tol_zone_letter = \"js\", tol_zone_grade = 6, facewidth_mm = 8, bearing_span_mm = 16, fx_um = 10, fx_prime_um = 10, fy_um = 10, fy_prime_um = 10 } }",
        ),
    ];

    for (name, pack, expected_rules, body) in cases {
        let mut expected: Vec<String> = expected_rules.into_iter().map(str::to_owned).collect();
        expected.sort();
        let (passed, failed, _) = verify_loaded(name, body, pack);
        for rule in &expected {
            assert!(!passed.contains(rule), "{name}: unexpectedly passed {rule}");
        }
        assert_eq!(failed, expected, "{name}");
    }
}
