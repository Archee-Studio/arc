use arc_sdk::{
    API_VERSION, ArcClient, EmitView, encode_check_json, encode_emit_json, encode_map_json,
    encode_norm_ref_json,
};

const TURBOPUMP_ARCL: &str = r#"arcl 0.1.0

pub trait CryoLOX {
    temp: Temp
}

pub layer LoxEnv: CryoLOX {
    temp = 90.19 K
}

pub port Duct {
    domain: Fluid,
    dir: In,
    effort: Pressure,
    flow: MassFlow,
    required: bool = false,
}

pub part Inducer(
    flow: MassFlow = 42 kg/s given "engine cycle deck",
    delta_p: Pressure = 14 MPa assumed "preliminary inlet loss",
) {
    port suction: Duct
    port discharge: Duct
    let wall: Length = 6 mm per "NASA-STD-5012B:2019#4.2"
    invariant flow > 0 kg/s && delta_p > 0 MPa && wall >= 2 mm, "bounds"
}
"#;
const GEAR_ARCL: &str = r#"arcl 0.1.0

use std.ports.{Rotational}

use std.env.{EarthSeaLevel}

use pkg.iso.{IsoDrawing}

pub part HelicalStage(module: Length = 5 mm per "ISO 53-1:1998#4", pinion: Count = 29 given "pinion teeth", wheel: Count = 92 given "wheel teeth", torque: Torque = 1734 Nm given "pinion shaft torque", omega: AngularVelocity = 43.976 rpm given "pinion shaft speed") needs { EarthSeaLevel, IsoDrawing } {
    let ratio: Ratio = wheel / pinion
    port drive_in: Rotational(torque, omega, 85 mm)
    port drive_out: Rotational(torque * ratio, omega / ratio, 120 mm)
    connect drive_in -> drive_out
    invariant module > 0 mm per "ISO 53-1:1998#4", "positive module"
    invariant ratio > 1, "the stage slows the shaft down"
}
"#;

fn ensure(condition: bool, message: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.to_owned())
    }
}

fn check_example_pipeline(name: &str, source: &str, expect_strict_clean: bool) -> Result<(), String> {
    let mut client_a = ArcClient::in_memory();
    let mut client_b = ArcClient::in_memory();

    let checked = client_a
        .check(name, source)
        .map_err(|err| format!("{name} check failed: {err}"))?;
    ensure(checked.parts > 0, "expected checked parts")?;
    ensure(checked.ports > 0, "expected checked ports")?;
    ensure(checked.air_bytes > 0, "expected emitted air bytes")?;
    ensure(checked.seal_id.len() == 64, "expected 64-hex seal_id")?;
    ensure(checked.body_id.len() == 64, "expected 64-hex body_id")?;

    let check_json = encode_check_json(&checked);
    ensure(
        check_json.contains(&checked.seal_id),
        "check JSON missing seal_id",
    )?;

    let formatted = client_a
        .fmt(source)
        .map_err(|err| format!("{name} fmt failed: {err}"))?;
    ensure(!formatted.formatted.is_empty(), "formatted source empty")?;
    let formatted_again = client_a
        .fmt(&formatted.formatted)
        .map_err(|err| format!("{name} second fmt failed: {err}"))?;
    ensure(!formatted_again.changed, "fmt must be idempotent")?;

    let lint_normal = client_a
        .lint(&format!("{name}.arcl"), source, false)
        .map_err(|err| format!("{name} lint failed: {err}"))?;
    ensure(lint_normal.ok, "non-strict lint should be ok")?;

    let lint_strict = client_a
        .lint(&format!("{name}.arcl"), source, true)
        .map_err(|err| format!("{name} strict lint failed: {err}"))?;
    if expect_strict_clean {
        ensure(
            lint_strict.error_count == 0 && lint_strict.ok,
            "strict lint should report no errors",
        )?;
    } else {
        ensure(
            lint_strict.error_count > 0 && !lint_strict.ok,
            "strict lint should flag assumed parameters",
        )?;
    }

    let mapped = client_a
        .map(&format!("{name}.arcl"), source)
        .map_err(|err| format!("{name} map failed: {err}"))?;
    ensure(!mapped.parts.is_empty(), "map should discover parts")?;
    ensure(!mapped.ports.is_empty(), "map should discover ports")?;
    ensure(!mapped.norm_refs.is_empty(), "map should discover norm refs")?;
    let map_json = encode_map_json(&mapped);
    ensure(
        map_json.contains("\"norm_refs\""),
        "map JSON missing norm_refs",
    )?;

    let views = [
        EmitView::Ir,
        EmitView::Bom,
        EmitView::Glb,
        EmitView::Svg,
        EmitView::Dxf,
        EmitView::Step,
    ];
    let emitted_a = client_a
        .emit(name, source, "out", &views)
        .map_err(|err| format!("{name} emit A failed: {err}"))?;
    let emitted_b = client_b
        .emit(name, source, "out", &views)
        .map_err(|err| format!("{name} emit B failed: {err}"))?;

    ensure(
        emitted_a.world_digest == emitted_b.world_digest,
        "world_digest must be deterministic",
    )?;
    ensure(
        emitted_a.artifacts == emitted_b.artifacts,
        "emitted artifacts and BLAKE3 digests must be deterministic",
    )?;
    ensure(
        emitted_a.artifacts.len() == 8,
        "expected ir (2), bom (2), glb, svg, dxf, step artifacts",
    )?;
    for view in views {
        ensure(
            emitted_a.artifacts.iter().any(|art| art.view == view),
            "missing emitted artifact for requested view",
        )?;
    }

    for art in &emitted_a.artifacts {
        let stored = client_a
            .read_artifact(&art.path)
            .map_err(|err| format!("read_artifact failed for {}: {err}", art.path))?;
        ensure(
            stored.len() == art.bytes_len,
            "stored artifact length mismatch",
        )?;
        ensure(art.blake3_hex.len() == 64, "expected 64-hex artifact digest")?;
    }

    let emit_json = encode_emit_json(&emitted_a);
    ensure(
        emit_json.contains(&emitted_a.world_digest),
        "emit JSON missing world_digest",
    )?;

    Ok(())
}

#[test]
fn turbopump_end_to_end_pipeline() -> Result<(), String> {
    ensure(API_VERSION == "0.1.0", "API_VERSION mismatch")?;
    check_example_pipeline("turbopump", TURBOPUMP_ARCL, false)
}

#[test]
fn gear_end_to_end_pipeline() -> Result<(), String> {
    check_example_pipeline("gear", GEAR_ARCL, true)
}

#[test]
fn norm_ref_rewrite_eval_and_link_work() -> Result<(), String> {
    let client = ArcClient::in_memory();

    let norm = client
        .norm_ref("ISO 286-2:2010#Table-1")
        .map_err(|err| format!("norm_ref failed: {err}"))?;
    ensure(norm.body == "ISO", "norm body mismatch")?;
    ensure(norm.code == "286-2", "norm code mismatch")?;
    ensure(
        norm.edition.as_deref() == Some("2010"),
        "norm edition mismatch",
    )?;
    ensure(
        norm.clause.as_deref() == Some("Table-1"),
        "norm clause mismatch",
    )?;
    let norm_json = encode_norm_ref_json(&norm);
    ensure(
        norm_json.contains("\"canonical_id\":\"ISO 286-2:2010#Table-1\""),
        "norm_ref JSON mismatch",
    )?;

    let undated = "arcl 0.1.0\npub part Pin(d: Length = 20 mm per \"ISO 286-2#Table-1\") {}\n";
    let pinned = client
        .rewrite_pin_norm(undated, "ISO", "286-2", "2010")
        .map_err(|err| format!("rewrite_pin_norm failed: {err}"))?;
    ensure(pinned.edit_count == 1, "expected one rewrite edit")?;
    ensure(
        pinned.rewritten.contains("ISO 286-2:2010#Table-1"),
        "rewritten source missing pinned edition",
    )?;

    let eval_src = "arcl 0.1.0\npub part Spacer(od: Length = 40 mm, id: Length = 20 mm) {\n    let wall: Length = (od - id) / 2\n    invariant wall > 5 mm\n}\n";
    let eval_out = client
        .eval_part(eval_src, "Spacer")
        .map_err(|err| format!("eval_part failed: {err}"))?;
    ensure(eval_out.part_name == "Spacer", "eval part_name mismatch")?;
    ensure(
        eval_out.fields.contains_key("wall"),
        "eval output missing wall field",
    )?;
    ensure(
        eval_out.invariants_total == 1 && eval_out.invariants_passed == 1,
        "eval invariant check failed",
    )?;

    let missing_provider = client.link(&[("gear", GEAR_ARCL)]);
    ensure(
        missing_provider.is_err(),
        "link must reject unprovided effect needs",
    )?;

    let flange_a = "arcl 0.1.0\npub port DriveOut {\n    domain: Mechanical,\n    dir: Out,\n    effort: torque,\n    flow: angular_velocity,\n    required: bool = false,\n}\npub part InputHub(d: length = 40 mm) {\n    port out_shaft: DriveOut\n}\n";
    let flange_b = "arcl 0.1.0\npub port DriveIn {\n    domain: Mechanical,\n    dir: In,\n    effort: torque,\n    flow: angular_velocity,\n    required: bool = false,\n}\npub part OutputHub(d: length = 40 mm) {\n    port in_shaft: DriveIn\n}\n";
    let linked = client
        .link(&[("input_hub", flange_a), ("output_hub", flange_b)])
        .map_err(|err| format!("link failed: {err}"))?;
    ensure(linked.package_count == 2, "expected two linked packages")?;
    ensure(linked.port_count == 2, "expected two linked ports")?;
    ensure(
        linked.world_digest.len() == 64,
        "expected 64-hex linked digest",
    )?;

    Ok(())
}
