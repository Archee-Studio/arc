use super::{AssemblyStepInput, StepOrder, build_assembly_booklet};

fn step(
    step_no: u32,
    part_path: &str,
    part_name: &str,
    axis: [f64; 3],
    mass_kg: f64,
    fastener_size: Option<&str>,
    fit_note: Option<&str>,
) -> AssemblyStepInput {
    AssemblyStepInput {
        step_no,
        part_path: part_path.to_owned(),
        part_name: part_name.to_owned(),
        axis,
        mass_kg,
        fastener_size: fastener_size.map(str::to_owned),
        fit_note: fit_note.map(str::to_owned),
    }
}

fn sample_disassembly() -> Vec<AssemblyStepInput> {
    vec![
        step(
            1,
            "unit.cap_screws",
            "Cap screws",
            [0.0, 0.0, 1.0],
            0.2,
            Some("M8x25"),
            None,
        ),
        step(
            2,
            "unit.cover",
            "End cover",
            [0.0, 0.0, 1.0],
            2.4,
            None,
            Some("slip fit"),
        ),
        step(
            3,
            "unit.ring",
            "Support ring",
            [0.0, 0.0, 1.0],
            1.1,
            None,
            Some("H7/p6 press fit"),
        ),
        step(
            4,
            "unit.base",
            "Main frame",
            [0.0, 0.0, 0.0],
            22.5,
            None,
            None,
        ),
    ]
}

#[test]
fn reverses_disassembly_order_and_infers_iso_898_torques() {
    let booklet = build_assembly_booklet(
        "Drive Unit <Rev A>",
        &sample_disassembly(),
        StepOrder::Disassembly,
    );
    assert_eq!(booklet.total_steps, 4);
    let [base, ring, _cover, screws] = booklet.steps.as_slice() else {
        panic!("expected 4 steps");
    };
    assert_eq!(base.step_no, 1);
    assert_eq!(base.part_path, "unit.base");
    assert_eq!(base.insert_direction, "Datum placement");
    assert_eq!(base.exploded_offset_mm, [0.0, 0.0, 0.0]);
    assert!(
        base.caution
            .as_deref()
            .is_some_and(|c| c.contains("Heavy lift (22.5 kg)"))
    );

    assert_eq!(ring.part_path, "unit.ring");
    assert!(ring.tool_required.contains("Arbor press"));
    assert!(
        ring.caution
            .as_deref()
            .is_some_and(|c| c.contains("Press fit"))
    );

    assert_eq!(screws.part_path, "unit.cap_screws");
    assert_eq!(screws.torque_nm, Some(24.6));
    assert_eq!(screws.tool_required, "6 mm hex key / 13 mm socket");
    assert!(screws.exploded_offset_mm[2] > 100.0);
}

#[test]
fn renders_markdown_and_exploded_svg_with_balloons_and_arrows() {
    let booklet = build_assembly_booklet(
        "Drive Unit <Rev A>",
        &sample_disassembly(),
        StepOrder::Disassembly,
    );
    assert!(
        booklet
            .tools_list
            .iter()
            .any(|t| t.contains("6 mm hex key"))
    );
    assert!(booklet.tools_list.iter().any(|t| t.contains("Arbor press")));
    assert!(booklet.markdown.contains("# Drive Unit <Rev A>"));
    assert!(booklet.markdown.contains("24.6 Nm"));
    assert!(booklet.markdown.contains("Heavy lift"));
    assert!(booklet.markdown.contains("Press fit"));

    assert!(booklet.exploded_svg.contains("<svg"));
    assert!(booklet.exploded_svg.contains("</svg>"));
    assert!(booklet.exploded_svg.contains("Drive Unit &lt;Rev A&gt;"));
    assert!(booklet.exploded_svg.contains("marker-end=\"url(#arrow)\""));
    assert!(booklet.exploded_svg.contains("<circle"));
    assert!(booklet.exploded_svg.contains(">1<"));
    assert!(booklet.exploded_svg.contains(">4<"));
}

#[test]
fn verifies_full_iso_898_class_8_8_torque_table() {
    let cases = [
        ("M3", 1.2, "2.5 mm"),
        ("M4", 2.9, "3 mm"),
        ("M5", 5.9, "4 mm"),
        ("M6x20", 10.1, "5 mm"),
        ("DIN 912 M8 x 30", 24.6, "6 mm"),
        ("M10", 48.0, "8 mm"),
        ("m12-1.75", 84.0, "10 mm"),
        ("M16", 206.0, "14 mm"),
    ];
    let inputs: Vec<AssemblyStepInput> = cases
        .iter()
        .enumerate()
        .map(|(i, &(size, _, _))| {
            let n = u32::try_from(i + 1).unwrap_or(1);
            step(
                n,
                &format!("p.s{n}"),
                size,
                [1.0, 0.0, 0.0],
                0.1,
                Some(size),
                None,
            )
        })
        .collect();
    let booklet = build_assembly_booklet("Torque Check", &inputs, StepOrder::Assembly);
    assert_eq!(booklet.total_steps, cases.len());
    for (s, &(label, torque, key_prefix)) in booklet.steps.iter().zip(cases.iter()) {
        assert_eq!(s.torque_nm, Some(torque), "torque mismatch for {label}");
        assert!(
            s.tool_required.starts_with(key_prefix),
            "tool mismatch for {label}: {}",
            s.tool_required
        );
    }
}

#[test]
fn handles_oblique_axis_empty_input_and_deduplicates_tools() {
    let empty = build_assembly_booklet("Empty", &[], StepOrder::Assembly);
    assert_eq!(empty.total_steps, 0);
    assert!(empty.tools_list.is_empty());
    assert!(empty.exploded_svg.contains("No assembly steps provided."));

    let inputs = vec![
        step(1, "a.b1", "Screw A", [1.0, 0.0, 1.0], 0.1, Some("M6"), None),
        step(
            2,
            "a.b2",
            "Screw B",
            [0.0, -1.0, 0.0],
            0.1,
            Some("M6x16"),
            None,
        ),
        step(
            3,
            "a.b3",
            "Custom Stud",
            [0.0, 0.0, -1.0],
            0.1,
            Some("M20"),
            None,
        ),
    ];
    let booklet = build_assembly_booklet("Mixed & Fasteners", &inputs, StepOrder::Assembly);
    assert_eq!(booklet.tools_list.len(), 2);
    assert!(booklet.steps[0].insert_direction.starts_with("+X/+Z"));
    assert_eq!(booklet.steps[1].insert_direction, "-Y");
    assert_eq!(booklet.steps[2].torque_nm, None);
    assert!(booklet.exploded_svg.contains("Mixed &amp; Fasteners"));
}
