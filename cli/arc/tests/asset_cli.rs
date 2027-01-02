use arc_cad::mcad::{encode_glb, emit_step_mesh, encode_usda};
use arc_cli::run_cli;
use arc_kernel::geom::{BrepArena, Transform3, Vec3};
use arc_kernel::mesh::{TessOptions, tessellate_solid};
use arc_sys::fs::{Fs, MemFs};
use arc_sys::io::json::parse_json;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn box_mesh() -> Result<arc_kernel::mesh::TriMesh, String> {
    let mut arena = BrepArena::new();
    let solid = arena
        .make_box("manifold.block", Vec3::new(10.0, 20.0, 30.0), Transform3::IDENTITY)
        .map_err(|e| e.to_string())?;
    tessellate_solid(&arena, solid, TessOptions::default()).map_err(|e| e.to_string())
}

#[test]
fn cli_show_check_build_roundtrip_glb_and_step() -> Result<(), String> {
    let mesh = box_mesh()?;
    let glb = encode_glb("manifold_block", &mesh).map_err(|e| e.to_string())?;
    let step = emit_step_mesh("manifold_block", &mesh).map_err(|e| e.to_string())?;

    let mut fs = MemFs::new();
    fs.write_atomic("block.glb", &glb).map_err(|e| e.to_string())?;
    fs.write_atomic("block.step", step.as_bytes()).map_err(|e| e.to_string())?;

    let show_glb = run_cli(&args(&["--format=json", "show", "block.glb"]), &mut fs);
    if show_glb.exit_code != 0 {
        return Err(format!("show glb failed: {}", show_glb.stderr));
    }
    let show_j = parse_json(show_glb.stdout.trim()).map_err(|e| e.to_string())?;
    if show_j.get_str("format") != Some("glb") || show_j.get_i64("triangles") != Some(12) {
        return Err(format!("unexpected show glb json: {}", show_glb.stdout));
    }

    let check_glb = run_cli(&args(&["--format=json", "check", "block.glb"]), &mut fs);
    if check_glb.exit_code != 0 {
        return Err(format!("check glb failed: {} {}", check_glb.stdout, check_glb.stderr));
    }
    let check_j = parse_json(check_glb.stdout.trim()).map_err(|e| e.to_string())?;
    if check_j.get_bool("watertight") != Some(true)
        || check_j.get_i64("open_edges") != Some(0)
        || check_j.get_i64("degenerate_tris") != Some(0)
    {
        return Err(format!("unexpected check glb json: {}", check_glb.stdout));
    }

    let glb_to_gltf = run_cli(
        &args(&["--format=json", "build", "block.glb", "--to", "gltf", "-o", "out.gltf"]),
        &mut fs,
    );
    if glb_to_gltf.exit_code != 0 || !fs.exists("out.gltf").map_err(|e| e.to_string())? {
        return Err(format!("glb->gltf failed: {}", glb_to_gltf.stderr));
    }

    let show_gltf = run_cli(&args(&["--format=json", "show", "out.gltf"]), &mut fs);
    if show_gltf.exit_code != 0 {
        return Err(format!("show gltf failed: {}", show_gltf.stderr));
    }

    let gltf_to_stl = run_cli(
        &args(&["--format=json", "build", "out.gltf", "--to", "stl", "-o", "out.stl"]),
        &mut fs,
    );
    if gltf_to_stl.exit_code != 0 || !fs.exists("out.stl").map_err(|e| e.to_string())? {
        return Err(format!("gltf->stl failed: {}", gltf_to_stl.stderr));
    }

    let step_show = run_cli(&args(&["--format=json", "show", "block.step"]), &mut fs);
    if step_show.exit_code != 0 {
        return Err(format!("show step failed: {}", step_show.stderr));
    }
    let step_check = run_cli(&args(&["--format=json", "check", "block.step"]), &mut fs);
    if step_check.exit_code != 0 {
        return Err(format!("check step failed: {} {}", step_check.stdout, step_check.stderr));
    }
    let step_to_glb = run_cli(
        &args(&["--format=json", "build", "block.step", "--to", "glb", "-o", "from_step.glb"]),
        &mut fs,
    );
    if step_to_glb.exit_code != 0 || !fs.exists("from_step.glb").map_err(|e| e.to_string())? {
        return Err(format!("step->glb failed: {}", step_to_glb.stderr));
    }
    let check_from_step = run_cli(&args(&["--format=json", "check", "from_step.glb"]), &mut fs);
    if check_from_step.exit_code != 0 {
        return Err(format!("check from_step.glb failed: {}", check_from_step.stdout));
    }

    let glb_to_obj = run_cli(
        &args(&["build", "block.glb", "--to", "obj", "-o", "out.obj"]),
        &mut fs,
    );
    if glb_to_obj.exit_code != 0 {
        return Err(format!("glb->obj failed: {}", glb_to_obj.stderr));
    }
    let glb_to_3mf = run_cli(
        &args(&["build", "block.glb", "--to", "3mf", "-o", "out.3mf"]),
        &mut fs,
    );
    if glb_to_3mf.exit_code != 0 {
        return Err(format!("glb->3mf failed: {}", glb_to_3mf.stderr));
    }
    Ok(())
}

#[test]
fn cli_usda_show_check_and_roundtrip_conversions() -> Result<(), String> {
    let mesh = box_mesh()?;
    let usda = encode_usda("manifold_block", &mesh).map_err(|e| e.to_string())?;
    let step = emit_step_mesh("manifold_block", &mesh).map_err(|e| e.to_string())?;

    let mut fs = MemFs::new();
    fs.write_atomic("block.usda", usda.as_bytes()).map_err(|e| e.to_string())?;
    fs.write_atomic("block.step", step.as_bytes()).map_err(|e| e.to_string())?;

    let show_usd = run_cli(&args(&["--format=json", "show", "block.usda"]), &mut fs);
    if show_usd.exit_code != 0 {
        return Err(format!("show usda failed: {}", show_usd.stderr));
    }
    let show_j = parse_json(show_usd.stdout.trim()).map_err(|e| e.to_string())?;
    if show_j.get_str("format") != Some("usda") || show_j.get_i64("triangles") != Some(12) {
        return Err(format!("unexpected show usda json: {}", show_usd.stdout));
    }

    let check_usd = run_cli(&args(&["--format=json", "check", "block.usda"]), &mut fs);
    if check_usd.exit_code != 0 {
        return Err(format!("check usda failed: {} {}", check_usd.stdout, check_usd.stderr));
    }
    let check_j = parse_json(check_usd.stdout.trim()).map_err(|e| e.to_string())?;
    if check_j.get_bool("watertight") != Some(true)
        || check_j.get_i64("open_edges") != Some(0)
        || check_j.get_i64("degenerate_tris") != Some(0)
    {
        return Err(format!("unexpected check usda json: {}", check_usd.stdout));
    }

    for (target, out) in [
        ("glb", "from_usd.glb"),
        ("stl", "from_usd.stl"),
        ("obj", "from_usd.obj"),
        ("3mf", "from_usd.3mf"),
    ] {
        let res = run_cli(
            &args(&["build", "block.usda", "--to", target, "-o", out]),
            &mut fs,
        );
        if res.exit_code != 0 || !fs.exists(out).map_err(|e| e.to_string())? {
            return Err(format!("usda->{target} failed: {}", res.stderr));
        }
    }

    let check_glb = run_cli(&args(&["--format=json", "check", "from_usd.glb"]), &mut fs);
    if check_glb.exit_code != 0 {
        return Err(format!("check from_usd.glb failed: {}", check_glb.stdout));
    }

    let step_to_usda = run_cli(
        &args(&["build", "block.step", "--to", "usda", "-o", "from_step.usda"]),
        &mut fs,
    );
    if step_to_usda.exit_code != 0 || !fs.exists("from_step.usda").map_err(|e| e.to_string())? {
        return Err(format!("step->usda failed: {}", step_to_usda.stderr));
    }
    let glb_to_usda = run_cli(
        &args(&["build", "from_usd.glb", "--to", "usda", "-o", "from_glb.usda"]),
        &mut fs,
    );
    if glb_to_usda.exit_code != 0 || !fs.exists("from_glb.usda").map_err(|e| e.to_string())? {
        return Err(format!("glb->usda failed: {}", glb_to_usda.stderr));
    }
    let check_from_glb = run_cli(&args(&["--format=json", "check", "from_glb.usda"]), &mut fs);
    if check_from_glb.exit_code != 0 {
        return Err(format!("check from_glb.usda failed: {}", check_from_glb.stdout));
    }
    Ok(())
}
