use std::f64::consts::{PI, TAU};
use std::path::Path;

use arc_cad::mcad::{
    emit_step_solids, parse_step, read_step, NamedSkin, StepReadPart, STEP_SCHEMA_AP242,
};
use arc_kernel::mesh::{Skin, Surface};
use arc_kernel::solid::V3;

fn check(cond: bool, msg: String) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg) }
}

fn check_near(actual: f64, expected: f64, tol: f64, label: &str) -> Result<(), String> {
    check((actual - expected).abs() <= tol, format!("{label}: got {actual:.6}, expected {expected:.6} (tol {tol})"))
}

fn check_bounds_near(part: &StepReadPart, lo: V3, hi: V3, tol: f64, label: &str) -> Result<(), String> {
    let b = part.bounds.ok_or_else(|| format!("{label}: missing bounds"))?;
    check_near(b.min.x, lo.x, tol, &format!("{label}.min.x"))?;
    check_near(b.min.y, lo.y, tol, &format!("{label}.min.y"))?;
    check_near(b.min.z, lo.z, tol, &format!("{label}.min.z"))?;
    check_near(b.max.x, hi.x, tol, &format!("{label}.max.x"))?;
    check_near(b.max.y, hi.y, tol, &format!("{label}.max.y"))?;
    check_near(b.max.z, hi.z, tol, &format!("{label}.max.z"))?;
    Ok(())
}

fn box_skin(off: V3, sx: f64, sy: f64, sz: f64) -> Skin {
    let pts = [
        V3::new(0.0, 0.0, 0.0), V3::new(sx, 0.0, 0.0), V3::new(sx, sy, 0.0), V3::new(0.0, sy, 0.0),
        V3::new(0.0, 0.0, sz), V3::new(sx, 0.0, sz), V3::new(sx, sy, sz), V3::new(0.0, sy, sz),
    ];
    Skin {
        points: pts.iter().map(|&p| p + off).collect(),
        faces: vec![[0,2,1],[0,3,2],[4,5,6],[4,6,7],[0,1,5],[0,5,4],[2,3,7],[2,7,6],[1,2,6],[1,6,5],[3,0,4],[3,4,7]],
        on: vec![0,0,1,1,2,2,3,3,4,4,5,5],
        surfaces: vec![
            Surface::Plane { at: off, normal: V3::new(0.0, 0.0, -1.0) },
            Surface::Plane { at: off + V3::new(0.0, 0.0, sz), normal: V3::Z },
            Surface::Plane { at: off, normal: V3::new(0.0, -1.0, 0.0) },
            Surface::Plane { at: off + V3::new(0.0, sy, 0.0), normal: V3::Y },
            Surface::Plane { at: off + V3::new(sx, 0.0, 0.0), normal: V3::X },
            Surface::Plane { at: off, normal: V3::new(-1.0, 0.0, 0.0) },
        ],
    }
}

fn cyl_skin(c: V3, r: f64, h: f64, segs: usize) -> Skin {
    let mut points = Vec::with_capacity(segs * 2);
    let n = f64::from(u32::try_from(segs).unwrap_or(1));
    for z in [c.z, c.z + h] {
        for j in 0..segs {
            let (sa, ca) = (TAU * f64::from(u32::try_from(j).unwrap_or(0)) / n).sin_cos();
            points.push(V3::new(c.x + r * ca, c.y + r * sa, z));
        }
    }
    let (mut faces, mut on) = (Vec::new(), Vec::new());
    for j in 1..segs.saturating_sub(1) {
        faces.push([0, j + 1, j]); on.push(0);
        faces.push([segs, segs + j, segs + j + 1]); on.push(1);
    }
    for j in 0..segs {
        let j2 = (j + 1) % segs;
        faces.push([j, j2, segs + j2]); on.push(2);
        faces.push([j, segs + j2, segs + j]); on.push(2);
    }
    let surfaces = vec![
        Surface::Plane { at: c, normal: V3::new(0.0, 0.0, -1.0) },
        Surface::Plane { at: c + V3::Z * h, normal: V3::Z },
        Surface::Cylinder { at: c, axis: V3::Z, radius: r },
    ];
    Skin { points, faces, on, surfaces }
}

fn facet_sphere_skin(n_lat: usize, n_lon: usize, r: f64) -> Skin {
    let (mut points, mut faces, mut on, mut surfaces) = (vec![V3::new(0.0, 0.0, -r)], Vec::new(), Vec::new(), Vec::new());
    for i in 1..n_lat {
        let (sp, cp) = (-PI * 0.5 + PI * f64::from(u32::try_from(i).unwrap_or(1)) / f64::from(u32::try_from(n_lat).unwrap_or(2))).sin_cos();
        for j in 0..n_lon {
            let (st, ct) = (TAU * f64::from(u32::try_from(j).unwrap_or(0)) / f64::from(u32::try_from(n_lon).unwrap_or(1))).sin_cos();
            points.push(V3::new(r * cp * ct, r * cp * st, r * sp));
        }
    }
    points.push(V3::new(0.0, 0.0, r));
    let north = points.len() - 1;
    let mut tri = |a: usize, b: usize, c: usize| {
        let (pa, pb, pc) = (points.get(a).copied().unwrap_or_default(), points.get(b).copied().unwrap_or_default(), points.get(c).copied().unwrap_or_default());
        let idx = surfaces.len();
        surfaces.push(Surface::Plane { at: pa, normal: (pb - pa).cross(pc - pa).unit() });
        faces.push([a, b, c]); on.push(idx);
    };
    for j in 0..n_lon { tri(0, 1 + (j + 1) % n_lon, 1 + j); }
    for i in 0..n_lat.saturating_sub(2) {
        let (r0, r1) = (1 + i * n_lon, 1 + (i + 1) * n_lon);
        for j in 0..n_lon {
            let j2 = (j + 1) % n_lon;
            tri(r0 + j, r0 + j2, r1 + j2); tri(r0 + j, r1 + j2, r1 + j);
        }
    }
    let last = 1 + n_lat.saturating_sub(2) * n_lon;
    for j in 0..n_lon { tri(last + j, last + (j + 1) % n_lon, north); }
    Skin { points, faces, on, surfaces }
}

fn step_doc(body: &str, name: &str) -> String {
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('{name}'),'2;1');\n\
FILE_NAME('{name}.step','2026-01-01T00:00:00',('arc'),('arc'),'arc','arc','');\n\
FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));\n\
ENDSEC;\nDATA;\n{body}\nENDSEC;\nEND-ISO-10303-21;\n"
    )
}

#[test]
fn step_reader_parses_housing_plate_with_through_bore() -> Result<(), String> {
    let body = "/* vendor comment */\n\
#10=CARTESIAN_POINT('',(0.,0.,0.));#11=DIRECTION('',(0.,0.,1.));#12=DIRECTION('',(1.,0.,0.));\n\
#14=CARTESIAN_POINT('',(20.,0.,0.));#15=CARTESIAN_POINT('',(20.,20.,0.));#16=CARTESIAN_POINT('',(0.,20.,0.));\n\
#17=CARTESIAN_POINT('',(0.,0.,10.));#18=CARTESIAN_POINT('',(20.,0.,10.));#19=CARTESIAN_POINT('',(20.,20.,10.));#20=CARTESIAN_POINT('',(0.,20.,10.));\n\
#21=VERTEX_POINT('',#10);#22=VERTEX_POINT('',#14);#23=VERTEX_POINT('',#15);#24=VERTEX_POINT('',#16);\n\
#25=VERTEX_POINT('',#17);#26=VERTEX_POINT('',#18);#27=VERTEX_POINT('',#19);#28=VERTEX_POINT('',#20);\n\
#29=DIRECTION('',(0.,1.,0.));#30=DIRECTION('',(-1.,0.,0.));#31=DIRECTION('',(0.,-1.,0.));#32=DIRECTION('',(0.,0.,-1.));\n\
#33=VECTOR('',#12,1.);#34=VECTOR('',#29,1.);#35=VECTOR('',#30,1.);#36=VECTOR('',#31,1.);#37=VECTOR('',#11,1.);\n\
#38=LINE('',#10,#33);#39=LINE('',#14,#34);#40=LINE('',#15,#35);#41=LINE('',#16,#36);\n\
#42=LINE('',#17,#33);#43=LINE('',#18,#34);#44=LINE('',#19,#35);#45=LINE('',#20,#36);\n\
#46=LINE('',#10,#37);#47=LINE('',#14,#37);#48=LINE('',#15,#37);#49=LINE('',#16,#37);\n\
#50=EDGE_CURVE('',#21,#22,#38,.T.);#51=EDGE_CURVE('',#22,#23,#39,.T.);#52=EDGE_CURVE('',#23,#24,#40,.T.);#53=EDGE_CURVE('',#24,#21,#41,.T.);\n\
#54=EDGE_CURVE('',#25,#26,#42,.T.);#55=EDGE_CURVE('',#26,#27,#43,.T.);#56=EDGE_CURVE('',#27,#28,#44,.T.);#57=EDGE_CURVE('',#28,#25,#45,.T.);\n\
#58=EDGE_CURVE('',#21,#25,#46,.T.);#59=EDGE_CURVE('',#22,#26,#47,.T.);#60=EDGE_CURVE('',#23,#27,#48,.T.);#61=EDGE_CURVE('',#24,#28,#49,.T.);\n\
#62=AXIS2_PLACEMENT_3D('',#10,#32,#12);#63=AXIS2_PLACEMENT_3D('',#17,#11,#12);#64=AXIS2_PLACEMENT_3D('',#10,#31,#12);\n\
#65=AXIS2_PLACEMENT_3D('',#16,#29,#12);#66=AXIS2_PLACEMENT_3D('',#14,#12,#29);#67=AXIS2_PLACEMENT_3D('',#10,#30,#29);\n\
#68=PLANE('',#62);#69=PLANE('',#63);#70=PLANE('',#64);#71=PLANE('',#65);#72=PLANE('',#66);#73=PLANE('',#67);\n\
#130=CARTESIAN_POINT('',(10.,10.,0.));#131=CARTESIAN_POINT('',(10.,10.,10.));\n\
#132=CARTESIAN_POINT('',(14.,10.,0.));#133=CARTESIAN_POINT('',(14.,10.,10.));\n\
#134=VERTEX_POINT('',#132);#135=VERTEX_POINT('',#133);\n\
#136=AXIS2_PLACEMENT_3D('',#130,#11,#12);#137=AXIS2_PLACEMENT_3D('',#131,#11,#12);\n\
#138=CIRCLE('',#136,4.);#139=CIRCLE('',#137,4.);\n\
#140=EDGE_CURVE('',#134,#134,#138,.T.);#141=EDGE_CURVE('',#135,#135,#139,.T.);#142=CYLINDRICAL_SURFACE('',#136,4.);\n\
#74=ORIENTED_EDGE('',*,*,#50,.F.);#75=ORIENTED_EDGE('',*,*,#53,.F.);#76=ORIENTED_EDGE('',*,*,#52,.F.);#77=ORIENTED_EDGE('',*,*,#51,.F.);\n\
#78=EDGE_LOOP('',(#74,#75,#76,#77));#79=FACE_OUTER_BOUND('',#78,.T.);\n\
#143=ORIENTED_EDGE('',*,*,#140,.T.);#144=EDGE_LOOP('',(#143));#145=FACE_BOUND('',#144,.T.);\n\
#80=ADVANCED_FACE('',(#79,#145),#68,.T.);\n\
#81=ORIENTED_EDGE('',*,*,#54,.T.);#82=ORIENTED_EDGE('',*,*,#55,.T.);#83=ORIENTED_EDGE('',*,*,#56,.T.);#84=ORIENTED_EDGE('',*,*,#57,.T.);\n\
#85=EDGE_LOOP('',(#81,#82,#83,#84));#86=FACE_OUTER_BOUND('',#85,.T.);\n\
#146=ORIENTED_EDGE('',*,*,#141,.F.);#147=EDGE_LOOP('',(#146));#148=FACE_BOUND('',#147,.T.);\n\
#87=ADVANCED_FACE('',(#86,#148),#69,.T.);\n\
#88=ORIENTED_EDGE('',*,*,#50,.T.);#89=ORIENTED_EDGE('',*,*,#59,.T.);#90=ORIENTED_EDGE('',*,*,#54,.F.);#91=ORIENTED_EDGE('',*,*,#58,.F.);\n\
#92=EDGE_LOOP('',(#88,#89,#90,#91));#93=FACE_BOUND('',#92,.T.);#94=ADVANCED_FACE('',(#93),#70,.T.);\n\
#95=ORIENTED_EDGE('',*,*,#52,.T.);#96=ORIENTED_EDGE('',*,*,#60,.F.);#97=ORIENTED_EDGE('',*,*,#56,.F.);#98=ORIENTED_EDGE('',*,*,#61,.T.);\n\
#99=EDGE_LOOP('',(#95,#96,#97,#98));#100=FACE_BOUND('',#99,.T.);#101=ADVANCED_FACE('',(#100),#71,.T.);\n\
#102=ORIENTED_EDGE('',*,*,#51,.T.);#103=ORIENTED_EDGE('',*,*,#60,.T.);#104=ORIENTED_EDGE('',*,*,#55,.F.);#105=ORIENTED_EDGE('',*,*,#59,.F.);\n\
#106=EDGE_LOOP('',(#102,#103,#104,#105));#107=FACE_BOUND('',#106,.T.);#108=ADVANCED_FACE('',(#107),#72,.T.);\n\
#109=ORIENTED_EDGE('',*,*,#53,.T.);#110=ORIENTED_EDGE('',*,*,#58,.T.);#111=ORIENTED_EDGE('',*,*,#57,.F.);#112=ORIENTED_EDGE('',*,*,#61,.F.);\n\
#113=EDGE_LOOP('',(#109,#110,#111,#112));#114=FACE_BOUND('',#113,.T.);#115=ADVANCED_FACE('',(#114),#73,.T.);\n\
#149=ORIENTED_EDGE('',*,*,#140,.F.);#150=ORIENTED_EDGE('',*,*,#141,.T.);\n\
#151=EDGE_LOOP('',(#149));#152=EDGE_LOOP('',(#150));#153=FACE_BOUND('',#151,.T.);#154=FACE_BOUND('',#152,.T.);\n\
#155=ADVANCED_FACE('',(#153,#154),#142,.F.);\n\
#116=CLOSED_SHELL('',(#80,#87,#94,#101,#108,#115,#155));#117=MANIFOLD_SOLID_BREP('housing_plate',#116);";
    let parsed = read_step(&step_doc(body, "housing_plate")).map_err(|e| e.to_string())?;
    check(parsed.schema == STEP_SCHEMA_AP242, format!("schema={}", parsed.schema))?;
    let part = parsed.parts.first().ok_or("missing part")?;
    check(part.name == "housing_plate" && !part.is_tessellated, format!("name={}", part.name))?;
    check(part.surfaces.plane == 6 && part.surfaces.cylinder == 1, format!("surfs={:?}", part.surfaces))?;
    check_bounds_near(part, V3::new(0.0, 0.0, 0.0), V3::new(20.0, 20.0, 10.0), 0.1, "plate")?;
    check_near(part.volume, 4000.0 - PI * 160.0, 30.0, "plate.volume")
}

#[test]
fn step_reader_parses_cone_sphere_and_torus_solids() -> Result<(), String> {
    let body = "\
#1=CARTESIAN_POINT('',(0.,0.,0.));#2=DIRECTION('',(0.,0.,1.));#3=DIRECTION('',(1.,0.,0.));#4=DIRECTION('',(0.,0.,-1.));\n\
#5=AXIS2_PLACEMENT_3D('',#1,#2,#3);#6=AXIS2_PLACEMENT_3D('',#1,#4,#3);#7=CARTESIAN_POINT('',(0.,0.,10.));#8=AXIS2_PLACEMENT_3D('',#7,#2,#3);\n\
#9=CARTESIAN_POINT('',(5.,0.,0.));#10=CARTESIAN_POINT('',(3.,0.,10.));#11=VERTEX_POINT('',#9);#12=VERTEX_POINT('',#10);\n\
#13=CIRCLE('',#5,5.);#14=CIRCLE('',#8,3.);#15=EDGE_CURVE('',#11,#11,#13,.T.);#16=EDGE_CURVE('',#12,#12,#14,.T.);\n\
#17=CONICAL_SURFACE('',#6,5.,0.19739555985);#18=PLANE('',#6);#19=PLANE('',#8);\n\
#20=ORIENTED_EDGE('',*,*,#15,.T.);#21=ORIENTED_EDGE('',*,*,#16,.F.);#22=EDGE_LOOP('',(#20));#23=EDGE_LOOP('',(#21));\n\
#24=FACE_BOUND('',#22,.T.);#25=FACE_BOUND('',#23,.T.);#26=ADVANCED_FACE('',(#24,#25),#17,.T.);\n\
#27=ORIENTED_EDGE('',*,*,#15,.F.);#28=EDGE_LOOP('',(#27));#29=FACE_BOUND('',#28,.T.);#30=ADVANCED_FACE('',(#29),#18,.T.);\n\
#31=ORIENTED_EDGE('',*,*,#16,.T.);#32=EDGE_LOOP('',(#31));#33=FACE_BOUND('',#32,.T.);#34=ADVANCED_FACE('',(#33),#19,.T.);\n\
#35=CLOSED_SHELL('',(#26,#30,#34));#36=MANIFOLD_SOLID_BREP('cone_frustum',#35);\n\
#40=CARTESIAN_POINT('',(20.,0.,5.));#41=AXIS2_PLACEMENT_3D('',#40,#2,#3);#42=SPHERICAL_SURFACE('',#41,5.);\n\
#43=CARTESIAN_POINT('',(20.,0.,10.));#44=VERTEX_POINT('',#43);#45=VERTEX_LOOP('',#44);#46=FACE_BOUND('',#45,.T.);\n\
#47=ADVANCED_FACE('',(#46),#42,.T.);#48=CLOSED_SHELL('',(#47));#49=MANIFOLD_SOLID_BREP('ball',#48);\n\
#60=CARTESIAN_POINT('',(50.,0.,0.));#61=AXIS2_PLACEMENT_3D('',#60,#2,#3);#62=TOROIDAL_SURFACE('',#61,10.,2.);\n\
#63=CARTESIAN_POINT('',(62.,0.,0.));#64=VERTEX_POINT('',#63);#65=VERTEX_LOOP('',#64);#66=FACE_BOUND('',#65,.T.);\n\
#67=ADVANCED_FACE('',(#66),#62,.T.);#68=CLOSED_SHELL('',(#67));#69=MANIFOLD_SOLID_BREP('ring_seal',#68);";
    let parsed = read_step(&step_doc(body, "primitives")).map_err(|e| e.to_string())?;
    check(parsed.parts.len() == 3, format!("parts={}", parsed.parts.len()))?;
    check(parsed.surfaces.cone == 1 && parsed.surfaces.sphere == 1 && parsed.surfaces.torus == 1, format!("surfs={:?}", parsed.surfaces))?;
    check_near(parsed.parts.first().ok_or("cone")?.volume, PI * 10.0 / 3.0 * 49.0, 40.0, "cone.vol")?;
    check_near(parsed.parts.get(1).ok_or("ball")?.volume, 4.0 / 3.0 * PI * 125.0, 60.0, "ball.vol")?;
    check_near(parsed.parts.get(2).ok_or("ring")?.volume, 2.0 * PI * PI * 40.0, 80.0, "ring.vol")
}

#[test]
fn step_roundtrip_multi_primitive_assembly_and_tessellated_solid() -> Result<(), String> {
    let parts: Vec<NamedSkin> = vec![
        ("housing.block_a".to_owned(), box_skin(V3::new(0.0, 0.0, 0.0), 30.0, 20.0, 15.0)),
        ("housing.block_b".to_owned(), box_skin(V3::new(60.0, 0.0, 0.0), 30.0, 20.0, 15.0)),
        ("shaft.pin".to_owned(), cyl_skin(V3::new(120.0, 10.0, 0.0), 6.0, 40.0, 24)),
        ("gear.faceted".to_owned(), facet_sphere_skin(32, 36, 18.0)),
    ];
    let bytes = emit_step_solids("roundtrip_asm", &parts).map_err(|e| e.to_string())?;
    let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    check(parse_step(&text).map_err(|e| e.to_string())?.header.schema == STEP_SCHEMA_AP242, "bad schema".to_owned())?;
    let read = read_step(&text).map_err(|e| e.to_string())?;
    check(read.parts.len() == 4 && read.total_volume > 0.0, format!("parts={} vol={}", read.parts.len(), read.total_volume))?;
    check(read.parts.iter().filter(|p| p.is_tessellated).count() == 1, "expected 1 tess part".to_owned())?;
    check(read.surfaces.cylinder >= 1 && read.surfaces.plane >= 6, format!("surfs={:?}", read.surfaces))?;
    let find = |n: &str| read.parts.iter().find(|p| p.name == n);
    let ba = find("housing.block_a").ok_or("block_a")?;
    let bb = find("housing.block_b").ok_or("block_b")?;
    let pin = find("shaft.pin").ok_or("pin")?;
    let gear = find("gear.faceted").ok_or("gear")?;
    check_bounds_near(ba, V3::new(0.0, 0.0, 0.0), V3::new(30.0, 20.0, 15.0), 0.1, "block_a")?;
    check_bounds_near(bb, V3::new(60.0, 0.0, 0.0), V3::new(90.0, 20.0, 15.0), 0.1, "block_b")?;
    check_bounds_near(pin, V3::new(114.0, 4.0, 0.0), V3::new(126.0, 16.0, 40.0), 0.1, "pin")?;
    check_bounds_near(gear, V3::new(-18.0, -18.0, -18.0), V3::new(18.0, 18.0, 18.0), 0.1, "gear")?;
    check_near(ba.volume, 9000.0, 1.0, "block_a.vol")?;
    check_near(bb.volume, 9000.0, 1.0, "block_b.vol")?;
    check_near(pin.volume, PI * 36.0 * 40.0, 150.0, "pin.vol")?;
    check(gear.volume > 20000.0, format!("gear.vol={}", gear.volume))
}

#[test]
fn step_reader_reads_real_split_reducer_base_step() -> Result<(), String> {
    let Some(raw) = std::env::var_os("ARC_TEST_STEP_PATH") else {
        return Ok(());
    };
    let path = Path::new(&raw);
    if !path.exists() {
        return Ok(());
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let read = read_step(&text).map_err(|e| e.to_string())?;
    let part = read.parts.first().ok_or("missing split_reducer.base")?;
    check(read.parts.len() == 1 && part.mesh.triangle_count() > 500, format!("tris={}", part.mesh.triangle_count()))?;
    check(part.surfaces.plane == 444 && part.surfaces.cylinder == 178 && part.surfaces.torus == 31 && part.surfaces.cone == 28 && part.surfaces.sphere == 2, format!("surfs={:?}", part.surfaces))?;
    check(part.bounds.is_some() && part.volume.is_finite() && part.volume.abs() > 1000.0, format!("vol={}", part.volume))
}
