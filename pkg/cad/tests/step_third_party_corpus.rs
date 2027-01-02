use std::path::Path;

use arc_cad::mcad::read_step;
use arc_kernel::mesh::validate_watertight;

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

#[test]
fn step_unit_conversion_spaced_inch_box() -> Result<(), String> {
    let doc = r#"ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('inch box'),'2;1');
FILE_NAME('inch_box.step','2026-01-01T00:00:00',(''),(''),'','','');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));
ENDSEC;
DATA;
#1 = ( GEOMETRIC_REPRESENTATION_CONTEXT ( 3 ) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT ( ( #2 ) ) GLOBAL_UNIT_ASSIGNED_CONTEXT ( ( #3, #4, #5 ) ) REPRESENTATION_CONTEXT ( 'NONE', 'WORKSPACE' ) );
#2 = UNCERTAINTY_MEASURE_WITH_UNIT ( LENGTH_MEASURE( 1.0E-5 ), #3, 'distance_accuracy_value', 'confusion accuracy' );
#3 = ( CONVERSION_BASED_UNIT ( 'INCH', #6 ) LENGTH_UNIT ( ) NAMED_UNIT ( #7 ) );
#4 = ( NAMED_UNIT ( * ) PLANE_ANGLE_UNIT ( ) SI_UNIT ( $, .RADIAN. ) );
#5 = ( NAMED_UNIT ( * ) SI_UNIT ( $, .STERADIAN. ) SOLID_ANGLE_UNIT ( ) );
#6 = LENGTH_MEASURE_WITH_UNIT ( LENGTH_MEASURE( 0.0254 ), #8 );
#7 = DIMENSIONAL_EXPONENTS ( 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0 );
#8 = ( LENGTH_UNIT ( ) NAMED_UNIT ( * ) SI_UNIT ( $, .METRE. ) );
#10 = CARTESIAN_POINT('',(0.,0.,0.));
#11 = CARTESIAN_POINT('',(1.,0.,0.));
#12 = CARTESIAN_POINT('',(1.,1.,0.));
#13 = CARTESIAN_POINT('',(0.,1.,0.));
#14 = CARTESIAN_POINT('',(0.,0.,1.));
#15 = CARTESIAN_POINT('',(1.,0.,1.));
#16 = CARTESIAN_POINT('',(1.,1.,1.));
#17 = CARTESIAN_POINT('',(0.,1.,1.));
#20 = DIRECTION('',(0.,0.,-1.));
#21 = DIRECTION('',(0.,0.,1.));
#22 = DIRECTION('',(0.,-1.,0.));
#23 = DIRECTION('',(0.,1.,0.));
#24 = DIRECTION('',(1.,0.,0.));
#25 = DIRECTION('',(-1.,0.,0.));
#30 = AXIS2_PLACEMENT_3D('',#10,#20,$);
#31 = AXIS2_PLACEMENT_3D('',#14,#21,$);
#32 = AXIS2_PLACEMENT_3D('',#10,#22,$);
#33 = AXIS2_PLACEMENT_3D('',#12,#23,$);
#34 = AXIS2_PLACEMENT_3D('',#11,#24,$);
#35 = AXIS2_PLACEMENT_3D('',#10,#25,$);
#40 = PLANE('',#30);
#41 = PLANE('',#31);
#42 = PLANE('',#32);
#43 = PLANE('',#33);
#44 = PLANE('',#34);
#45 = PLANE('',#35);
#50 = POLY_LOOP('',(#10,#13,#12,#11));
#51 = POLY_LOOP('',(#14,#15,#16,#17));
#52 = POLY_LOOP('',(#10,#11,#15,#14));
#53 = POLY_LOOP('',(#12,#13,#17,#16));
#54 = POLY_LOOP('',(#11,#12,#16,#15));
#55 = POLY_LOOP('',(#13,#10,#14,#17));
#60 = FACE_OUTER_BOUND('',#50,.T.);
#61 = FACE_OUTER_BOUND('',#51,.T.);
#62 = FACE_OUTER_BOUND('',#52,.T.);
#63 = FACE_OUTER_BOUND('',#53,.T.);
#64 = FACE_OUTER_BOUND('',#54,.T.);
#65 = FACE_OUTER_BOUND('',#55,.T.);
#70 = ADVANCED_FACE('',(#60),#40,.T.);
#71 = ADVANCED_FACE('',(#61),#41,.T.);
#72 = ADVANCED_FACE('',(#62),#42,.T.);
#73 = ADVANCED_FACE('',(#63),#43,.T.);
#74 = ADVANCED_FACE('',(#64),#44,.T.);
#75 = ADVANCED_FACE('',(#65),#45,.T.);
#80 = CLOSED_SHELL('',(#70,#71,#72,#73,#74,#75));
#81 = MANIFOLD_SOLID_BREP('inch_cube',#80);
#82 = ADVANCED_BREP_SHAPE_REPRESENTATION('inch_cube',(#81),#1);
ENDSEC;
END-ISO-10303-21;"#;
    let res = read_step(doc).map_err(|e| e.to_string())?;
    let expected = 25.4_f64 * 25.4_f64 * 25.4_f64;
    let rel = (res.total_volume - expected).abs() / expected;
    if rel > 1e-6 {
        return Err(format!("expected {expected:.3} mm^3, got {:.3}", res.total_volume));
    }
    let part = res.parts.first().ok_or("missing part")?;
    let wt = validate_watertight(&part.mesh).map_err(|e| e.to_string())?;
    if !wt.is_watertight {
        return Err(format!("expected watertight inch cube, open={}", wt.boundary_edges));
    }
    Ok(())
}

#[test]
fn step_bspline_surface_and_tjunction_box() -> Result<(), String> {
    let doc = r#"ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('bspline face and tjunction'),'2;1');
FILE_NAME('bsp_box.step','2026-01-01T00:00:00',(''),(''),'','','');
FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));
ENDSEC;
DATA;
#1 = ( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNIT_ASSIGNED_CONTEXT((#2,#3,#4)) REPRESENTATION_CONTEXT('','') );
#2 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );
#3 = ( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) );
#4 = ( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() );
#10 = CARTESIAN_POINT('',(0.,0.,0.));
#11 = CARTESIAN_POINT('',(10.,0.,0.));
#12 = CARTESIAN_POINT('',(10.,10.,0.));
#13 = CARTESIAN_POINT('',(0.,10.,0.));
#14 = CARTESIAN_POINT('',(0.,0.,5.));
#15 = CARTESIAN_POINT('',(10.,0.,5.));
#16 = CARTESIAN_POINT('',(10.,10.,5.));
#17 = CARTESIAN_POINT('',(0.,10.,5.));
#18 = CARTESIAN_POINT('',(5.,0.,0.));
#20 = DIRECTION('',(0.,0.,-1.));
#21 = DIRECTION('',(0.,-1.,0.));
#22 = DIRECTION('',(0.,1.,0.));
#23 = DIRECTION('',(1.,0.,0.));
#24 = DIRECTION('',(-1.,0.,0.));
#30 = AXIS2_PLACEMENT_3D('',#10,#20,$);
#32 = AXIS2_PLACEMENT_3D('',#10,#21,$);
#33 = AXIS2_PLACEMENT_3D('',#12,#22,$);
#34 = AXIS2_PLACEMENT_3D('',#11,#23,$);
#35 = AXIS2_PLACEMENT_3D('',#10,#24,$);
#40 = PLANE('',#30);
#41 = B_SPLINE_SURFACE_WITH_KNOTS('',1,1,((#14,#17),(#15,#16)),.UNSPECIFIED.,.F.,.F.,.F.,(2,2),(2,2),(0.,1.),(0.,1.),.UNSPECIFIED.);
#42 = PLANE('',#32);
#43 = PLANE('',#33);
#44 = PLANE('',#34);
#45 = PLANE('',#35);
#50 = POLY_LOOP('',(#10,#13,#12,#11));
#51 = POLY_LOOP('',(#14,#15,#16,#17));
#52 = POLY_LOOP('',(#10,#18,#11,#15,#14));
#53 = POLY_LOOP('',(#12,#13,#17,#16));
#54 = POLY_LOOP('',(#11,#12,#16,#15));
#55 = POLY_LOOP('',(#13,#10,#14,#17));
#60 = FACE_OUTER_BOUND('',#50,.T.);
#61 = FACE_OUTER_BOUND('',#51,.T.);
#62 = FACE_OUTER_BOUND('',#52,.T.);
#63 = FACE_OUTER_BOUND('',#53,.T.);
#64 = FACE_OUTER_BOUND('',#54,.T.);
#65 = FACE_OUTER_BOUND('',#55,.T.);
#70 = ADVANCED_FACE('',(#60),#40,.T.);
#71 = ADVANCED_FACE('',(#61),#41,.T.);
#72 = ADVANCED_FACE('',(#62),#42,.T.);
#73 = ADVANCED_FACE('',(#63),#43,.T.);
#74 = ADVANCED_FACE('',(#64),#44,.T.);
#75 = ADVANCED_FACE('',(#65),#45,.T.);
#80 = CLOSED_SHELL('',(#70,#71,#72,#73,#74,#75));
#81 = MANIFOLD_SOLID_BREP('bsp_box',#80);
#82 = ADVANCED_BREP_SHAPE_REPRESENTATION('bsp_box',(#81),#1);
ENDSEC;
END-ISO-10303-21;"#;
    let res = read_step(doc).map_err(|e| e.to_string())?;
    if res.surfaces.other != 1 {
        return Err(format!("expected 1 freeform surface, got {}", res.surfaces.other));
    }
    let rel = (res.total_volume - 500.0).abs() / 500.0;
    if rel > 1e-6 {
        return Err(format!("expected 500.0 mm^3, got {:.3}", res.total_volume));
    }
    let part = res.parts.first().ok_or("missing part")?;
    let wt = validate_watertight(&part.mesh).map_err(|e| e.to_string())?;
    if !wt.is_watertight || wt.boundary_edges != 0 {
        return Err(format!("expected watertight after T-junction split, open={}", wt.boundary_edges));
    }
    Ok(())
}

#[test]
fn report_third_party_step_corpus() -> Result<(), String> {
    let Some(raw) = std::env::var_os("ARC_THIRD_PARTY_STEP_DIR") else {
        return Ok(());
    };
    let dir = Path::new(&raw);
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_file() {
            entries.push(path);
        }
    }
    entries.sort();
    let only_filter = std::env::var("ARC_STEP_FILTER").ok();
    let mut ok_count = 0_usize;
    let mut err_count = 0_usize;
    let mut wt_count = 0_usize;
    for path in entries {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_owned();
        if let Some(ref flt) = only_filter
            && !name.contains(flt.as_str())
        {
            continue;
        }
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                err_count = err_count.saturating_add(1);
                println!(
                    "{{\"file\":\"{}\",\"ok\":false,\"stage\":\"io\",\"err\":\"{}\"}}",
                    json_escape(&name),
                    json_escape(&e.to_string())
                );
                continue;
            }
        };
        let text = String::from_utf8_lossy(&bytes);
        match read_step(&text) {
            Ok(res) => {
                ok_count = ok_count.saturating_add(1);
                let mut tris = 0_usize;
                let mut verts = 0_usize;
                let mut open_edges = 0_usize;
                let mut nonmanifold = 0_usize;
                let mut all_wt = true;
                for p in &res.parts {
                    tris = tris.saturating_add(p.mesh.triangle_count());
                    verts = verts.saturating_add(p.mesh.vertex_count());
                    match validate_watertight(&p.mesh) {
                        Ok(wt) => {
                            if !wt.is_watertight {
                                all_wt = false;
                            }
                            open_edges = open_edges.saturating_add(wt.boundary_edges);
                            nonmanifold = nonmanifold.saturating_add(wt.non_manifold_edges);
                        }
                        Err(_) => {
                            all_wt = false;
                        }
                    }
                }
                if all_wt && open_edges == 0 {
                    wt_count = wt_count.saturating_add(1);
                }
                println!(
                    "{{\"file\":\"{}\",\"ok\":true,\"parts\":{},\"tris\":{tris},\"verts\":{verts},\"wt\":{all_wt},\"open\":{open_edges},\"nm\":{nonmanifold},\"vol\":{:.6},\"plane\":{},\"cyl\":{},\"cone\":{},\"sph\":{},\"tor\":{},\"other\":{},\"schema\":\"{}\"}}",
                    json_escape(&name),
                    res.parts.len(),
                    res.total_volume,
                    res.surfaces.plane,
                    res.surfaces.cylinder,
                    res.surfaces.cone,
                    res.surfaces.sphere,
                    res.surfaces.torus,
                    res.surfaces.other,
                    json_escape(&res.schema),
                );
            }
            Err(err) => {
                err_count = err_count.saturating_add(1);
                println!(
                    "{{\"file\":\"{}\",\"ok\":false,\"stage\":\"read\",\"err\":\"{}\"}}",
                    json_escape(&name),
                    json_escape(&err.to_string())
                );
            }
        }
    }
    eprintln!("CORPUS_SUMMARY ok={ok_count} err={err_count} wt={wt_count}");
    Ok(())
}
