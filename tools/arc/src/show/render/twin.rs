use TwinError as E;
use arc_mesh::Skin;
use arc_solid::V3;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    io::Write as _,
};
const B64: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";
const REQ: [&str; 6] = [
    "IFCPROJECT",
    "IFCSITE",
    "IFCBUILDING",
    "IFCBUILDINGSTOREY",
    "IFCUNITASSIGNMENT",
    "IFCRELAGGREGATES",
];
const MD: usize = 1 << 20;
#[derive(Clone, Debug, PartialEq)]
pub struct TwinPart {
    pub name: String,
    pub material: String,
    pub mass_kg: f64,
    pub skin: Skin,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TwinError {
    MissingHeader(&'static str),
    MissingFooter(&'static str),
    MissingEntity(&'static str),
    InvalidGuid(String),
    InvalidEntityRef(String),
    InvalidFaceIndex(String),
    InvalidUsdHeader,
    MissingUsdField(&'static str),
    UsdMeshMismatch(String),
    NonFiniteValue(String),
}
impl fmt::Display for TwinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for TwinError {}
macro_rules! ef{($s:expr,$($t:tt)*)=>{{$s.e(&format!($($t)*))}};}
fn fz(v: f64) -> f64 {
    if !v.is_finite() || v.to_bits() == (-0.0_f64).to_bits() {
        0.0
    } else {
        v
    }
}
fn vt(a: usize, b: usize, c: usize, n: usize) -> bool {
    a < n && b < n && c < n && a != b && b != c && c != a
}
fn b64(i: u8) -> u8 {
    B64.get(usize::from(i & 63)).copied().unwrap_or(b'0')
}
fn ml(p: &TwinPart) -> &str {
    let s = p.material.trim();
    if s.is_empty() { "unspecified" } else { s }
}
fn h64(s: u64, d: &[u8]) -> u64 {
    let mut x = d
        .iter()
        .fold(s, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3))
        .wrapping_add(0x9E37_79B9_7F4A_7C15);
    for (sh, k) in [(30, 0xBF58_476D_1CE4_E5B9), (27, 0x94D0_49BB_1331_11EB)] {
        x = (x ^ (x >> sh)).wrapping_mul(k);
    }
    x ^ (x >> 31)
}
fn pu(o: &mut Vec<u8>, mut v: u64) {
    let (mut b, mut n) = ([0u8; 20], 0);
    for d in b.iter_mut().rev() {
        *d = b'0' + u8::try_from(v % 10).unwrap_or(0);
        n += 1;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    if let Some(s) = b.get(20 - n..) {
        o.extend(s);
    }
}
fn floor_u64(x: f64) -> Option<u64> {
    let bits = x.to_bits();
    let re = (bits >> 52) & 0x7ff;
    if re == 0 {
        return Some(0);
    }
    if !(1023..=1075).contains(&re) {
        return None;
    }
    let m = (1u64 << 52) | (bits & ((1u64 << 52) - 1));
    Some(m >> (52 - (re - 1023)))
}
fn pf(o: &mut Vec<u8>, r: f64, dot: u8) {
    let v = fz(r);
    if v.abs() <= 0.0 {
        o.push(b'0');
        if dot != 0 {
            o.push(dot);
        }
        return;
    }
    let av = v.abs();
    if (1e-6..4e9).contains(&av)
        && let Some(t) = floor_u64((av * 1e6 + 0.5).floor())
    {
        if v < 0.0 {
            o.push(b'-');
        }
        let (i, mut f) = (t / 1_000_000, t % 1_000_000);
        pu(o, i);
        if f == 0 {
            if dot != 0 {
                o.push(dot);
            }
            return;
        }
        let mut fb = *b".000000";
        for d in fb.iter_mut().skip(1).rev() {
            *d = b'0' + u8::try_from(f % 10).unwrap_or(0);
            f /= 10;
            if f == 0 {
                break;
            }
        }
        if let Some(s) = fb.get(..fb.iter().rposition(|&b| b != b'0').map_or(1, |k| k + 1)) {
            o.extend(s);
        }
        return;
    }
    let mut t = Vec::with_capacity(24);
    write!(t, "{v}").unwrap_or(());
    if dot == 0 {
        o.extend(t);
        return;
    }
    let p = t
        .iter()
        .position(|&b| matches!(b, b'e' | b'E'))
        .unwrap_or(t.len());
    if let Some(m) = t.get(..p) {
        o.extend(m);
        if !m.contains(&b'.') {
            o.push(b'.');
        }
    }
    if let Some(e) = t.get(p + 1..) {
        o.push(b'E');
        o.extend(e);
    }
}
fn p3u(o: &mut Vec<u8>, x: f64, y: f64, z: f64) {
    o.push(b'(');
    pf(o, x, 0);
    o.extend(b", ");
    pf(o, y, 0);
    o.extend(b", ");
    pf(o, z, 0);
    o.push(b')');
}
#[must_use]
pub fn ifc_guid(seed: &str) -> String {
    let hi = h64(0xCBF2_9CE4_8422_2325, seed.as_bytes());
    let lo = h64(0x8422_2325_CBF2_9CE4 ^ hi, seed.as_bytes());
    let mut b = [0u8; 16];
    let (h, l) = b.split_at_mut(8);
    h.copy_from_slice(&hi.to_be_bytes());
    l.copy_from_slice(&lo.to_be_bytes());
    let (f, mut o) = (b.first().copied().unwrap_or(0), Vec::with_capacity(22));
    o.extend([b64(f >> 6), b64(f)]);
    for &[x, y, z] in b.get(1..).unwrap_or(&[]).as_chunks::<3>().0 {
        o.extend([x >> 2, (x << 4) | (y >> 4), (y << 2) | (z >> 6), z].map(b64));
    }
    String::from_utf8(o).unwrap_or_default()
}
fn sq(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('\'');
    for c in s.chars() {
        match c {
            '\'' => o.push_str("''"),
            ' '..='~' => o.push(c),
            c if c.is_control() => o.push(' '),
            c => {
                o.push_str("\\X2\\");
                for &mut u in c.encode_utf16(&mut [0; 2]) {
                    for k in [12, 8, 4, 0] {
                        o.push(
                            B64.get(usize::from((u >> k) & 15))
                                .copied()
                                .map_or('0', char::from),
                        );
                    }
                }
                o.push_str("\\X0\\");
            }
        }
    }
    o.push('\'');
    o
}
fn usd_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            c if c.is_control() => o.push(' '),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}
fn uniq_id(raw: &str, fb: &str, used: &mut BTreeSet<String>) -> String {
    let mut b: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if b.is_empty() {
        b = fb.into();
    } else if b.bytes().next().is_some_and(|c| c.is_ascii_digit()) {
        b.insert(0, '_');
    }
    if used.insert(b.clone()) {
        return b;
    }
    (1..)
        .map(|n| format!("{b}_{n}"))
        .find(|c| used.insert(c.clone()))
        .unwrap_or(b)
}
struct Spf {
    o: Vec<u8>,
    n: u32,
    oh: u32,
}
impl Spf {
    fn id(&mut self) -> u32 {
        let i = self.n;
        self.n += 1;
        self.o.push(b'#');
        pu(&mut self.o, i.into());
        self.o.push(b'=');
        i
    }
    fn e(&mut self, b: &str) -> u32 {
        let i = self.id();
        self.o.extend(b.bytes());
        self.o.extend(b";\n");
        i
    }
    fn g(&mut self, k: &str, sd: &str, t: &str) -> u32 {
        ef!(self, "{k}('{}',#{},{t})", ifc_guid(sd), self.oh)
    }
    fn p(&mut self, k: &str, v: &str) -> u32 {
        ef!(self, "IFCPROPERTYSINGLEVALUE('{k}',$,{v},$)")
    }
    fn r(&mut self, k: &str, sd: &str, a: u32, b: u32, m: u8) {
        let t = if m == 0 {
            format!("$,$,#{a},(#{b})")
        } else {
            format!("$,$,(#{a}),#{b}")
        };
        self.g(k, sd, &t);
    }
}
fn ifc_mesh(s: &mut Spf, ctx: u32, pts: &[V3], faces: &[[usize; 3]]) -> (Option<u32>, usize) {
    let n = pts.len();
    if n == 0 || !faces.iter().any(|&[a, b, c]| vt(a, b, c, n)) {
        return (None, 0);
    }
    let pid = s.id();
    let o = &mut s.o;
    o.extend(b"IFCCARTESIANPOINTLIST3D((");
    for (i, p) in pts.iter().enumerate() {
        if i > 0 {
            o.push(b',');
        }
        o.push(b'(');
        pf(o, p.x, b'.');
        o.push(b',');
        pf(o, p.y, b'.');
        o.push(b',');
        pf(o, p.z, b'.');
        o.push(b')');
    }
    o.extend(b"));\n");
    let tid = s.id();
    let o = &mut s.o;
    o.extend(b"IFCTRIANGULATEDFACESET(#");
    pu(o, pid.into());
    o.extend(b",$,$,(");
    let mut fc = 0;
    for &[a, b, c] in faces {
        if vt(a, b, c, n) {
            if fc > 0 {
                o.push(b',');
            }
            o.push(b'(');
            pu(o, u64::try_from(a + 1).unwrap_or(0));
            o.push(b',');
            pu(o, u64::try_from(b + 1).unwrap_or(0));
            o.push(b',');
            pu(o, u64::try_from(c + 1).unwrap_or(0));
            o.push(b')');
            fc += 1;
        }
    }
    o.extend(b"),$);\n");
    let sr = ef!(
        s,
        "IFCSHAPEREPRESENTATION(#{ctx},'Body','Tessellation',(#{tid}))"
    );
    (Some(ef!(s, "IFCPRODUCTDEFINITIONSHAPE($,$,(#{sr}))")), fc)
}
#[must_use]
pub fn ifc4_spf(proj: &str, parts: &[TwinPart]) -> String {
    let (tp, tf) = parts.iter().fold((0, 0), |(p, f), x| {
        (p + x.skin.points.len(), f + x.skin.faces.len())
    });
    let (mut o, pt) = (
        Vec::with_capacity(2048 + parts.len() * 800 + tp * 34 + tf * 22),
        proj.trim(),
    );
    let nm = if pt.is_empty() {
        "arc_model.ifc".to_owned()
    } else {
        format!("{pt}.ifc")
    };
    write!(o,"ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');\nFILE_NAME({},'2026-01-01T00:00:00',(''),(''),'arc','arc','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n",sq(&nm)).unwrap_or(());
    let mut s = Spf { o, n: 1, oh: 0 };
    let [p, org] = [
        "IFCPERSON($,'arc',$,$,$,$,$,$)",
        "IFCORGANIZATION($,'arc',$,$,$)",
    ]
    .map(|r| s.e(r));
    let [pao, app] = [
        ef!(s, "IFCPERSONANDORGANIZATION(#{p},#{org},$)"),
        ef!(s, "IFCAPPLICATION(#{org},'1.0','arc','arc')"),
    ];
    s.oh = ef!(s, "IFCOWNERHISTORY(#{pao},#{app},$,.ADDED.,$,$,$,0)");
    let [ul, um, ua, uv, ur] = [
        "LENGTHUNIT.,.MILLI.,.METRE",
        "MASSUNIT.,.KILO.,.GRAM",
        "AREAUNIT.,$,.SQUARE_METRE",
        "VOLUMEUNIT.,$,.CUBIC_METRE",
        "PLANEANGLEUNIT.,$,.RADIAN",
    ]
    .map(|u| ef!(s, "IFCSIUNIT(*,.{u}.)"));
    let un = ef!(s, "IFCUNITASSIGNMENT((#{ul},#{um},#{ua},#{uv},#{ur}))");
    let [oo, z, x] = [
        "IFCCARTESIANPOINT((0.,0.,0.))",
        "IFCDIRECTION((0.,0.,1.))",
        "IFCDIRECTION((1.,0.,0.))",
    ]
    .map(|r| s.e(r));
    let ax = ef!(s, "IFCAXIS2PLACEMENT3D(#{oo},#{z},#{x})");
    let ctx = ef!(
        s,
        "IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#{ax},$)"
    );
    let mut pl = ef!(s, "IFCLOCALPLACEMENT($,#{ax})");
    let [sl, bl, tl] = [0, 0, 0].map(|_| {
        pl = ef!(s, "IFCLOCALPLACEMENT(#{pl},#{ax})");
        pl
    });
    let [pr, si, bd, st] = [
        (
            "IFCPROJECT",
            format!("project:{proj}"),
            format!(
                "{},$,$,$,$,(#{ctx}),#{un}",
                sq(if pt.is_empty() { "ArcProject" } else { proj })
            ),
        ),
        (
            "IFCSITE",
            format!("site:{proj}"),
            format!("'Site',$,$,#{sl},$,$,.ELEMENT.,$,$,$,$,$"),
        ),
        (
            "IFCBUILDING",
            format!("building:{proj}"),
            format!("'Building',$,$,#{bl},$,$,.ELEMENT.,$,$,$"),
        ),
        (
            "IFCBUILDINGSTOREY",
            format!("storey:{proj}"),
            format!("'Level 0',$,$,#{tl},$,$,.ELEMENT.,0."),
        ),
    ]
    .map(|(k, sd, t)| s.g(k, &sd, &t));
    for (t, a, b) in [("ps", pr, si), ("sb", si, bd), ("bs", bd, st)] {
        s.r("IFCRELAGGREGATES", &format!("a:{t}:{proj}"), a, b, 0);
    }
    let (mut mats, mut els, mut mb) = (
        BTreeMap::<&str, u32>::new(),
        Vec::with_capacity(parts.len()),
        Vec::with_capacity(24),
    );
    for (i, part) in parts.iter().enumerate() {
        let lp = ef!(s, "IFCLOCALPLACEMENT(#{tl},#{ax})");
        let (rep, fc) = ifc_mesh(&mut s, ctx, &part.skin.points, &part.skin.faces);
        let rp = rep.map_or_else(|| "$".into(), |id| format!("#{id}"));
        let sd = format!("{proj}:{i}:{}", part.name);
        let el = s.g(
            "IFCBUILDINGELEMENTPROXY",
            &format!("p:{sd}"),
            &format!("{},$,$,#{lp},{rp},$,$", sq(&part.name)),
        );
        let mn = ml(part);
        let mid = *mats
            .entry(mn)
            .or_insert_with(|| ef!(s, "IFCMATERIAL({})", sq(mn)));
        s.r("IFCRELASSOCIATESMATERIAL", &format!("m:{sd}"), el, mid, 1);
        mb.clear();
        pf(&mut mb, part.mass_kg.max(0.0), b'.');
        let ms = std::str::from_utf8(&mb).unwrap_or("0.");
        let [pm, pw, qf, pv] = [
            ("Material", format!("IFCTEXT({})", sq(mn))),
            ("MassKg", format!("IFCMASSMEASURE({ms})")),
            ("FaceCount", format!("IFCINTEGER({fc})")),
            (
                "VertexCount",
                format!("IFCINTEGER({})", part.skin.points.len()),
            ),
        ]
        .map(|(k, v)| s.p(k, &v));
        let ps = s.g(
            "IFCPROPERTYSET",
            &format!("ps:{sd}"),
            &format!("'Pset_ArcPart',$,(#{pm},#{pw},#{qf},#{pv})"),
        );
        let qw = ef!(s, "IFCQUANTITYWEIGHT('GrossWeight',$,$,{ms},$)");
        let qto = s.g(
            "IFCELEMENTQUANTITY",
            &format!("q:{sd}"),
            &format!("'Qto_ArcPartBaseQuantities',$,$,(#{qw})"),
        );
        for (t, v) in [("pr", ps), ("qr", qto)] {
            s.r("IFCRELDEFINESBYPROPERTIES", &format!("{t}:{sd}"), el, v, 1);
        }
        els.push(el);
    }
    if !els.is_empty() {
        s.id();
        write!(
            s.o,
            "IFCRELCONTAINEDINSPATIALSTRUCTURE('{}',#{},$,$,(",
            ifc_guid(&format!("in:{proj}")),
            s.oh
        )
        .unwrap_or(());
        for (i, &e) in els.iter().enumerate() {
            if i > 0 {
                s.o.push(b',');
            }
            s.o.push(b'#');
            pu(&mut s.o, e.into());
        }
        writeln!(s.o, "),#{st});").unwrap_or(());
    }
    s.o.extend(b"ENDSEC;\nEND-ISO-10303-21;\n");
    String::from_utf8(s.o).unwrap_or_default()
}
fn mat_pbr(name: &str) -> (&'static str, f64, f64) {
    let s = name.to_ascii_lowercase();
    for (ks, v) in [
        (&["copper"][..], ("0.85, 0.45, 0.3", 0.92, 0.28)),
        (&["brass", "bronze"], ("0.82, 0.65, 0.32", 0.9, 0.3)),
        (&["alu"], ("0.8, 0.82, 0.85", 0.88, 0.26)),
        (
            &["poly", "plast", "nylon"],
            ("0.28, 0.32, 0.38", 0.05, 0.55),
        ),
    ] {
        if ks.iter().any(|k| s.contains(k)) {
            return v;
        }
    }
    ("0.72, 0.74, 0.78", 0.85, 0.35)
}
fn usda_p(
    o: &mut Vec<u8>,
    rid: &str,
    mid: &str,
    pid: &str,
    lbl: &str,
    p: &TwinPart,
    ns: &mut Vec<V3>,
) {
    let (pts, n, mut fc) = (&p.skin.points, p.skin.points.len(), 0);
    ns.clear();
    ns.resize(n, V3::new(0.0, 0.0, 0.0));
    for &[a, b, c] in &p.skin.faces {
        if vt(a, b, c, n)
            && let (Some(&pa), Some(&pb), Some(&pc)) = (pts.get(a), pts.get(b), pts.get(c))
        {
            let f = (pb - pa).cross(pc - pa);
            for i in [a, b, c] {
                if let Some(s) = ns.get_mut(i) {
                    *s = *s + f;
                }
            }
            fc += 1;
        }
    }
    for v in ns.iter_mut() {
        *v = if v.dot(*v) > 1e-12 { v.unit() } else { V3::Z };
    }
    let (mut lo, mut hi) = pts
        .first()
        .copied()
        .map_or((V3::new(0.0, 0.0, 0.0), V3::new(0.0, 0.0, 0.0)), |q| (q, q));
    for &q in pts {
        lo = V3::new(lo.x.min(q.x), lo.y.min(q.y), lo.z.min(q.z));
        hi = V3::new(hi.x.max(q.x), hi.y.max(q.y), hi.z.max(q.z));
    }
    write!(o," def Xform \"{pid}\" (\n  prepend apiSchemas = [\"PhysicsRigidBodyAPI\", \"PhysicsMassAPI\"]\n  kind = \"component\"\n  customData = {{ string material = {} string sourceUnits = \"mm\" }}\n ) {{\n  float physics:mass = {}\n  def Mesh \"Geometry\" (\n   prepend apiSchemas = [\"MaterialBindingAPI\", \"PhysicsCollisionAPI\"]\n  ) {{\n   rel material:binding = </{rid}/Looks/{mid}>\n   uniform token subdivisionScheme = \"none\"\n   float3[] extent = [",usd_str(lbl),fz(p.mass_kg).max(0.0)).unwrap_or(());
    p3u(o, lo.x * 1e-3, lo.y * 1e-3, lo.z * 1e-3);
    o.extend(b", ");
    p3u(o, hi.x * 1e-3, hi.y * 1e-3, hi.z * 1e-3);
    o.extend(b"]\n   int[] faceVertexCounts = [");
    let mut ci = 0;
    while ci < fc {
        if ci > 0 {
            o.extend(b", ");
        }
        if fc - ci >= 8 {
            o.extend(b"3, 3, 3, 3, 3, 3, 3, 3");
            ci += 8;
        } else {
            o.push(b'3');
            ci += 1;
        }
    }
    o.extend(b"]\n   int[] faceVertexIndices = [");
    let mut em = 0;
    for &[a, b, c] in &p.skin.faces {
        if vt(a, b, c, n) {
            for (j, v) in [a, b, c].into_iter().enumerate() {
                if em > 0 || j > 0 {
                    o.extend(b", ");
                }
                pu(o, u64::try_from(v).unwrap_or(0));
            }
            em += 1;
        }
    }
    o.extend(b"]\n   point3f[] points = [");
    for (i, q) in pts.iter().enumerate() {
        if i > 0 {
            o.extend(b", ");
        }
        p3u(o, q.x * 1e-3, q.y * 1e-3, q.z * 1e-3);
    }
    o.extend(b"]\n   normal3f[] normals = [");
    for (i, v) in ns.iter().enumerate() {
        if i > 0 {
            o.extend(b", ");
        }
        p3u(o, v.x, v.y, v.z);
    }
    o.extend(b"] (interpolation = \"vertex\")\n  }\n }\n");
}
#[must_use]
pub fn usda_scene(root_name: &str, parts: &[TwinPart]) -> String {
    let (mut mu, mut mids) = (BTreeSet::new(), BTreeMap::<&str, String>::new());
    let rid = uniq_id(root_name, "ArcAssembly", &mut BTreeSet::new());
    let (tp, tf) = parts.iter().fold((0, 0), |(p, f), x| {
        (p + x.skin.points.len(), f + x.skin.faces.len())
    });
    let mut o = Vec::with_capacity(2048 + parts.len() * 768 + tp * 64 + tf * 26);
    write!(o,"#usda 1.0\n(\n defaultPrim = \"{rid}\"\n metersPerUnit = 1\n upAxis = \"Z\"\n)\ndef PhysicsScene \"PhysicsScene\" {{\n vector3f physics:gravityDirection = (0, 0, -1)\n float physics:gravityMagnitude = 9.81\n}}\ndef Xform \"{rid}\" (\n kind = \"assembly\"\n customData = {{ string sourceUnits = \"mm\" }}\n) {{\n def Scope \"Looks\" {{\n").unwrap_or(());
    for part in parts {
        let lbl = ml(part);
        if !mids.contains_key(lbl) {
            let (mid, (rgb, met, rgh)) = (uniq_id(lbl, "Material", &mut mu), mat_pbr(lbl));
            write!(o,"  def Material \"{mid}\" {{\n   token outputs:surface.connect = </{rid}/Looks/{mid}/S.outputs:surface>\n   def Shader \"S\" {{\n    uniform token info:id = \"UsdPreviewSurface\"\n    color3f inputs:diffuseColor = ({rgb})\n    float inputs:metallic = {met}\n    float inputs:roughness = {rgh}\n    token outputs:surface\n   }}\n  }}\n").unwrap_or(());
            mids.insert(lbl, mid);
        }
    }
    o.extend(b" }\n");
    let (mut used, mut ns) = (
        BTreeSet::from(["Looks".to_owned()]),
        Vec::with_capacity(parts.iter().map(|p| p.skin.points.len()).max().unwrap_or(0)),
    );
    for part in parts {
        let (pid, lbl) = (uniq_id(&part.name, "Part", &mut used), ml(part));
        usda_p(
            &mut o,
            &rid,
            mids.get(lbl).map_or("Material", String::as_str),
            &pid,
            lbl,
            part,
            &mut ns,
        );
    }
    o.extend(b"}\n");
    String::from_utf8(o).unwrap_or_default()
}
fn pu64(mut b: &[u8]) -> (u64, &[u8], usize) {
    let (mut v, mut n) = (0u64, 0);
    while let Some((&c, r)) = b.split_first() {
        if !c.is_ascii_digit() {
            break;
        }
        v = v.wrapping_mul(10).wrapping_add((c - b'0').into());
        n += 1;
        b = r;
    }
    (v, b, n)
}
fn sws(mut b: &[u8]) -> &[u8] {
    while let Some((&c, r)) = b.split_first() {
        if c.is_ascii_whitespace() {
            b = r;
        } else {
            break;
        }
    }
    b
}
fn dig(mut b: &[u8]) -> (&[u8], usize) {
    let mut n = 0;
    while let Some((&c, r)) = b.split_first() {
        if !c.is_ascii_digit() {
            break;
        }
        n += 1;
        b = r;
    }
    (b, n)
}
fn check_tfs(args: &str, pts: &BTreeMap<u32, usize>) -> Result<(), TwinError> {
    let fi = |s: &str| E::InvalidFaceIndex(s.into());
    let (p64, _, n) = pu64(
        args.as_bytes()
            .strip_prefix(b"#")
            .ok_or_else(|| fi("no ref"))?,
    );
    let pid = u32::try_from(p64)
        .ok()
        .filter(|_| n > 0)
        .ok_or_else(|| fi("bad ref"))?;
    let max = pts
        .get(&pid)
        .copied()
        .ok_or_else(|| E::InvalidEntityRef(format!("#{pid}")))?;
    let a = args
        .find("((")
        .and_then(|s| args.get(s + 2..))
        .ok_or_else(|| fi("no idx"))?;
    for tup in a
        .find("))")
        .and_then(|x| a.get(..x))
        .ok_or_else(|| fi("unclosed"))?
        .split("),(")
    {
        let (mut r, mut ar) = (tup.as_bytes(), 0);
        loop {
            let (v64, x, dn) = pu64(sws(r));
            let v = usize::try_from(v64)
                .ok()
                .filter(|_| dn > 0)
                .ok_or_else(|| fi(tup))?;
            if v == 0 || v > max {
                return Err(fi(&format!("{v} not in 1..={max}")));
            }
            ar += 1;
            r = sws(x);
            match r.split_first() {
                Some((b',', y)) => r = y,
                None => break,
                _ => return Err(fi(tup)),
            }
        }
        if ar != 3 {
            return Err(fi("arity"));
        }
    }
    Ok(())
}
pub fn verify_ifc4_spf(spf: &str) -> Result<(), TwinError> {
    let t = spf.trim();
    for h in ["ISO-10303-21;", "FILE_SCHEMA(('IFC4'));", "DATA;"] {
        if !t.contains(h) || (h == "ISO-10303-21;" && !t.starts_with(h)) {
            return Err(E::MissingHeader(h));
        }
    }
    if !t.ends_with("END-ISO-10303-21;") {
        return Err(E::MissingFooter("END-ISO-10303-21;"));
    }
    let data = t
        .split_once("DATA;")
        .and_then(|(_, r)| r.split_once("ENDSEC;"))
        .map(|(d, _)| d)
        .ok_or(E::MissingFooter("ENDSEC;"))?;
    let (mut d, mut sp, mut mask, mut pts, mut refs, mut tfs) = (
        Vec::<u8>::with_capacity(64),
        BTreeSet::new(),
        0u8,
        BTreeMap::new(),
        Vec::with_capacity(256),
        Vec::new(),
    );
    for l in data.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let bad = || E::InvalidEntityRef(l.into());
        let (is, rest) = l
            .strip_prefix('#')
            .and_then(|s| s.strip_suffix(';'))
            .and_then(|b| b.split_once('='))
            .ok_or_else(bad)?;
        let id: u32 = is.trim().parse().ok().ok_or_else(bad)?;
        let (k, w) = rest.split_once('(').ok_or_else(bad)?;
        let (kind, args) = (k.trim(), w.strip_suffix(')').ok_or_else(bad)?);
        let ix = usize::try_from(id).unwrap_or(MD);
        if ix >= MD {
            sp.insert(id);
        } else {
            if ix >> 3 >= d.len() {
                d.resize((ix >> 3) + 1, 0);
            }
            if let Some(s) = d.get_mut(ix >> 3) {
                *s |= 1 << (ix & 7);
            }
        }
        for (i, &r) in REQ.iter().enumerate() {
            if kind == r {
                mask |= 1 << i;
            }
        }
        if kind.starts_with("IFCREL")
            || REQ.iter().take(4).any(|&r| r == kind)
            || matches!(
                kind,
                "IFCBUILDINGELEMENTPROXY" | "IFCPROPERTYSET" | "IFCELEMENTQUANTITY"
            )
        {
            let g = args
                .strip_prefix('\'')
                .and_then(|s| s.split_once('\''))
                .map(|(g, _)| g)
                .ok_or_else(|| E::InvalidGuid(kind.into()))?;
            let mut gb = g.bytes();
            if !(g.len() == 22
                && gb.next().is_some_and(|c| matches!(c, b'0'..=b'3'))
                && gb.all(|c| B64.contains(&c)))
            {
                return Err(E::InvalidGuid(g.into()));
            }
        }
        let (mut ins, mut rem) = (false, args.as_bytes());
        while let Some((&b, r)) = rem.split_first() {
            rem = r;
            if b == b'\'' {
                ins = !ins;
            } else if !ins && b == b'#' {
                let (rid, x, n) = pu64(rem);
                if n > 0
                    && let Ok(v) = u32::try_from(rid)
                {
                    refs.push(v);
                }
                rem = x;
            }
        }
        if kind == "IFCCARTESIANPOINTLIST3D" {
            let ab = args.as_bytes();
            if !(ab.starts_with(b"((") && ab.ends_with(b"))")) {
                return Err(E::InvalidFaceIndex("bad pts".into()));
            }
            pts.insert(id, 1 + ab.windows(3).filter(|&w| w == b"),(").count());
        } else if kind == "IFCTRIANGULATEDFACESET" {
            tfs.push(args);
        }
    }
    for (i, &r) in REQ.iter().enumerate() {
        if mask & (1 << i) == 0 {
            return Err(E::MissingEntity(r));
        }
    }
    for r in refs {
        let i = usize::try_from(r).unwrap_or(MD);
        let ok = if i >= MD {
            sp.contains(&r)
        } else {
            d.get(i >> 3).is_some_and(|b| b & (1 << (i & 7)) != 0)
        };
        if !ok {
            return Err(E::InvalidEntityRef(format!("#{r}")));
        }
    }
    for a in tfs {
        check_tfs(a, &pts)?;
    }
    Ok(())
}
fn usd_arr<'a>(blk: &'a str, key: &str) -> Option<&'a [u8]> {
    let rb = blk.get(blk.find(key)? + key.len()..)?.as_bytes();
    let s = rb.iter().position(|&b| b == b'[')? + 1;
    rb.get(s..s + rb.get(s..)?.iter().position(|&b| b == b']')?)
}
fn count_t3(mut arr: &[u8], name: &str) -> Result<usize, TwinError> {
    let mut cnt = 0;
    while let Some(o) = arr.iter().position(|&b| b == b'(') {
        let mut r = arr.get(o + 1..).unwrap_or(&[]);
        for k in 0..3 {
            let orig = sws(r);
            let (x, d1) = dig(orig
                .strip_prefix(b"-")
                .or_else(|| orig.strip_prefix(b"+"))
                .unwrap_or(orig));
            let (x, d2) = x.strip_prefix(b".").map_or((x, 0), dig);
            r = if d1 + d2 > 0 && !matches!(x.first(), Some(b'e' | b'E')) {
                sws(x)
            } else {
                let e = orig
                    .iter()
                    .position(|&b| matches!(b, b',' | b')'))
                    .unwrap_or(orig.len());
                let tok = orig
                    .get(..e)
                    .and_then(|b| std::str::from_utf8(b).ok())
                    .unwrap_or("")
                    .trim();
                if tok.parse::<f64>().ok().is_some_and(f64::is_finite) {
                    orig.get(e..).unwrap_or(&[])
                } else {
                    return Err(E::NonFiniteValue(tok.into()));
                }
            };
            match (k < 2, r.split_first()) {
                (true, Some((b',', x))) | (false, Some((b')', x))) => r = x,
                _ => {
                    return Err(E::UsdMeshMismatch(if k < 2 {
                        format!("{name} dim")
                    } else {
                        name.into()
                    }));
                }
            }
        }
        cnt += 1;
        arr = r;
    }
    Ok(cnt)
}
fn sum_ints(mut bs: &[u8], lim: usize, k: u8) -> Result<(usize, usize), TwinError> {
    let (mut s, mut c) = (0, 0);
    while let Some((&b, r)) = bs.split_first() {
        if b.is_ascii_whitespace() || b == b',' {
            bs = r;
            continue;
        }
        let (v, x, dn) = pu64(bs);
        if dn == 0 {
            return Err(E::UsdMeshMismatch(String::from_utf8_lossy(bs).into()));
        }
        let n = usize::try_from(v).unwrap_or(usize::MAX);
        if k == 0 {
            if n < 3 {
                return Err(E::UsdMeshMismatch(format!("fvc {n}")));
            }
            s += n;
        } else if n >= lim {
            return Err(E::UsdMeshMismatch(format!("index {n} >= {lim}")));
        }
        c += 1;
        bs = x;
    }
    Ok((s, c))
}
pub fn verify_usda_scene(usda: &str) -> Result<(), TwinError> {
    if !usda.starts_with("#usda 1.0") {
        return Err(E::InvalidUsdHeader);
    }
    for req in [
        "defaultPrim =",
        "metersPerUnit =",
        "upAxis =",
        "def PhysicsScene",
        "PhysicsRigidBodyAPI",
        "PhysicsMassAPI",
        "UsdPreviewSurface",
    ] {
        if !usda.contains(req) {
            return Err(E::MissingUsdField(req));
        }
    }
    let mut seen = false;
    let mm = |s: String| E::UsdMeshMismatch(s);
    for chunk in usda.split("def Mesh ").skip(1) {
        seen = true;
        let blk = chunk.split_once("\n  }").map_or(chunk, |(h, _)| h);
        let get = |k: &str| usd_arr(blk, k).ok_or_else(|| mm(k.into()));
        let pn = count_t3(get("point3f[] points =")?, "points")?;
        if count_t3(get("float3[] extent =")?, "extent")? != 2 {
            return Err(mm("extent".into()));
        }
        let (want, _) = sum_ints(get("int[] faceVertexCounts =")?, 0, 0)?;
        let (_, got) = sum_ints(get("int[] faceVertexIndices =")?, pn, 1)?;
        if got != want {
            return Err(mm(format!(
                "faceVertexIndices len {got} != sum(faceVertexCounts) {want}"
            )));
        }
        if let Some(ns) = usd_arr(blk, "normal3f[] normals =")
            && count_t3(ns, "normals")? != pn
        {
            return Err(mm("normals".into()));
        }
    }
    if !seen {
        return Err(E::MissingUsdField("def Mesh"));
    }
    Ok(())
}
#[cfg(test)]
#[path = "twin.test.rs"]
mod tests;
