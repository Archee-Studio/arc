use crate::codec::dxf::doc::{
    Common, DimKind, Entity, EntityKind, Handle, HatchEntity, TableEntity, Vec2, Vec3,
};

pub(crate) struct Buf(Vec<u8>);

impl Buf {
    pub(crate) fn with_capacity(cap: usize) -> Self {
        Self(Vec::with_capacity(cap))
    }

    pub(crate) fn into_bytes(self) -> Vec<u8> {
        self.0
    }

    pub(crate) fn pair(&mut self, code: i32, val: &str) {
        self.0.extend_from_slice(code.to_string().as_bytes());
        self.0.extend_from_slice(b"\r\n");
        self.0.extend_from_slice(val.as_bytes());
        self.0.extend_from_slice(b"\r\n");
    }

    pub(crate) fn i(&mut self, code: i32, val: i64) {
        self.pair(code, &val.to_string());
    }

    pub(crate) fn u(&mut self, code: i32, val: usize) {
        self.pair(code, &val.to_string());
    }

    pub(crate) fn b(&mut self, code: i32, val: bool) {
        self.pair(code, if val { "1" } else { "0" });
    }

    pub(crate) fn hex(&mut self, code: i32, handle: Handle) {
        self.pair(code, &format!("{:X}", handle.value()));
    }

    pub(crate) fn f(&mut self, code: i32, val: f64) {
        let clean = if val.is_finite() {
            if val == 0.0 { 0.0 } else { val }
        } else {
            0.0
        };
        let mut s = format!("{clean}");
        if !s.contains('.') && !s.contains('e') && !s.contains('E') {
            s.push_str(".0");
        }
        self.pair(code, &s);
    }

    pub(crate) fn deg(&mut self, code: i32, rad: f64) {
        let val = if rad.is_finite() {
            rad.to_degrees().rem_euclid(360.0)
        } else {
            0.0
        };
        self.f(code, val);
    }

    pub(crate) fn pt2(&mut self, base: i32, p: Vec2) {
        self.f(base, p.x);
        self.f(base + 10, p.y);
    }

    pub(crate) fn pt3(&mut self, base: i32, p: Vec3) {
        self.f(base, p.x);
        self.f(base + 10, p.y);
        self.f(base + 20, p.z);
    }

    pub(crate) fn reactors(&mut self, list: &[Handle]) {
        if list.is_empty() {
            return;
        }
        self.pair(102, "{ACAD_REACTORS");
        for h in list {
            self.hex(330, *h);
        }
        self.pair(102, "}");
    }

    pub(crate) fn xdict(&mut self, handle: Option<Handle>) {
        if let Some(h) = handle {
            self.pair(102, "{ACAD_XDICTIONARY");
            self.hex(360, h);
            self.pair(102, "}");
        }
    }

    pub(crate) fn xdata(&mut self, list: &[(String, Vec<(i32, String)>)]) {
        for (app, entries) in list {
            self.pair(1001, app);
            for (code, val) in entries {
                self.pair(*code, val);
            }
        }
    }
}

fn write_common(out: &mut Buf, common: &Common) {
    out.hex(5, common.handle);
    out.xdict(common.xdictionary);
    out.reactors(&common.reactors);
    out.hex(330, common.owner);
    out.pair(100, "AcDbEntity");
    if common.paper_space {
        out.i(67, 1);
    }
    out.pair(8, &common.layer);
    if let Some(lt) = &common.linetype {
        out.pair(6, lt);
    }
    if let Some(color) = common.color {
        out.i(62, i64::from(color));
    }
    if let Some(lw) = common.line_weight {
        out.i(370, i64::from(lw));
    }
    if (common.linetype_scale - 1.0).abs() > 1e-12 {
        out.f(48, common.linetype_scale);
    }
}

fn write_hatch(out: &mut Buf, hatch: &HatchEntity) {
    out.pair(100, "AcDbHatch");
    out.pt3(10, Vec3::ZERO);
    out.pt3(210, Vec3::new(0.0, 0.0, 1.0));
    out.pair(2, if hatch.solid { "SOLID" } else { &hatch.pattern_name });
    out.b(70, hatch.solid);
    out.b(71, hatch.associative);
    out.u(91, hatch.paths.len());
    for path in &hatch.paths {
        let has_bulge = path.vertices.iter().any(|v| v.bulge.abs() > 1e-12);
        out.i(92, 7);
        out.b(72, has_bulge);
        out.b(73, true);
        out.u(93, path.vertices.len());
        for v in &path.vertices {
            out.pt2(10, v.p);
            if has_bulge {
                out.f(42, v.bulge);
            }
        }
        out.u(97, path.boundary_handles.len());
        for h in &path.boundary_handles {
            out.hex(330, *h);
        }
    }
    out.i(75, 0);
    out.i(76, 1);
    if !hatch.solid {
        out.deg(52, hatch.pattern_angle_rad);
        out.f(41, hatch.pattern_scale);
        out.b(77, hatch.double);
        out.u(78, hatch.lines.len());
        for line in &hatch.lines {
            out.deg(53, line.angle_rad);
            out.f(43, line.base.x);
            out.f(44, line.base.y);
            out.f(45, line.offset.x);
            out.f(46, line.offset.y);
            out.i(79, 0);
        }
    }
    out.f(47, hatch.pixel_size);
    out.i(98, 0);
}

fn write_table(out: &mut Buf, tbl: &TableEntity) {
    out.pair(100, "AcDbBlockReference");
    out.pair(2, &tbl.block_name);
    out.pt3(10, tbl.insert);
    out.pt3(210, Vec3::new(0.0, 0.0, 1.0));
    out.pair(100, "AcDbTable");
    out.hex(342, tbl.style_handle);
    out.hex(343, tbl.block_handle);
    out.i(280, 0);
    out.pt3(11, Vec3::new(1.0, 0.0, 0.0));
    out.i(90, 0);
    out.u(91, tbl.row_heights.len());
    out.u(92, tbl.col_widths.len());
    out.i(93, 0);
    out.i(94, 0);
    out.i(95, 0);
    out.i(96, 0);
    for h in &tbl.row_heights {
        out.f(141, *h);
    }
    for w in &tbl.col_widths {
        out.f(142, *w);
    }
    for row in &tbl.rows {
        for cell in row {
            out.i(171, 1);
            out.i(172, 0);
            out.b(173, cell.merged);
            out.i(174, 0);
            out.i(175, i64::from(cell.col_span));
            out.i(176, i64::from(cell.row_span));
            let flags: i64 = if cell.text_height.is_some() { 3 } else { 1 };
            out.i(91, flags);
            out.i(92, 0);
            out.i(178, 0);
            out.f(145, 0.0);
            out.pair(301, "CELL_VALUE");
            out.i(93, 0);
            out.i(90, 4);
            out.pair(1, &cell.text);
            out.i(94, 0);
            out.pair(300, "");
            out.pair(302, &cell.text);
            out.pair(304, "ACVALUE_END");
            out.f(140, cell.text_height.unwrap_or(0.18));
            out.i(170, i64::from(cell.alignment));
            out.i(64, 0);
            out.i(63, 0);
            out.i(283, 1);
            out.i(69, 0);
            out.i(279, -1);
            out.i(289, 0);
            out.i(65, 0);
            out.i(275, -1);
            out.i(285, 0);
            out.i(66, 0);
            out.i(276, -1);
            out.i(286, 0);
            out.i(68, 0);
            out.i(278, -1);
            out.i(288, 0);
        }
    }
}

pub(crate) fn write_entity(out: &mut Buf, entity: &Entity) {
    let type_name = match &entity.kind {
        EntityKind::Line { .. } => "LINE",
        EntityKind::Circle { .. } => "CIRCLE",
        EntityKind::Arc { .. } => "ARC",
        EntityKind::Ellipse { .. } => "ELLIPSE",
        EntityKind::LwPolyline { .. } => "LWPOLYLINE",
        EntityKind::Text { .. } => "TEXT",
        EntityKind::Solid { .. } => "SOLID",
        EntityKind::Leader { .. } => "LEADER",
        EntityKind::Dimension { .. } => "DIMENSION",
        EntityKind::Hatch(_) => "HATCH",
        EntityKind::AttDef(_) => "ATTDEF",
        EntityKind::Insert { .. } => "INSERT",
        EntityKind::Tolerance { .. } => "TOLERANCE",
        EntityKind::Table(_) => "ACAD_TABLE",
        EntityKind::Viewport(_) => "VIEWPORT",
    };
    out.pair(0, type_name);
    write_common(out, &entity.common);
    match &entity.kind {
        EntityKind::Line { start, end } => {
            out.pair(100, "AcDbLine");
            out.pt3(10, *start);
            out.pt3(11, *end);
        }
        EntityKind::Circle { center, radius } => {
            out.pair(100, "AcDbCircle");
            out.pt3(10, *center);
            out.f(40, *radius);
        }
        EntityKind::Arc {
            center,
            radius,
            start_rad,
            end_rad,
        } => {
            out.pair(100, "AcDbCircle");
            out.pt3(10, *center);
            out.f(40, *radius);
            out.pair(100, "AcDbArc");
            out.deg(50, *start_rad);
            out.deg(51, *end_rad);
        }
        EntityKind::Ellipse {
            center,
            major,
            ratio,
            start_param,
            end_param,
        } => {
            out.pair(100, "AcDbEllipse");
            out.pt3(10, *center);
            out.pt3(11, *major);
            out.f(40, *ratio);
            out.f(41, *start_param);
            out.f(42, *end_param);
        }
        EntityKind::LwPolyline {
            vertices,
            closed,
            constant_width,
        } => {
            out.pair(100, "AcDbPolyline");
            out.u(90, vertices.len());
            out.b(70, *closed);
            out.f(38, 0.0);
            if constant_width.abs() > 1e-12 {
                out.f(43, *constant_width);
            }
            for v in vertices {
                out.pt2(10, v.p);
                out.f(40, 0.0);
                out.f(41, 0.0);
                out.f(42, v.bulge);
            }
        }
        EntityKind::Text {
            value,
            insert,
            align,
            halign,
            height,
            rotation_rad,
            oblique_rad,
            style,
        } => {
            out.pair(100, "AcDbText");
            out.pt3(10, *insert);
            out.f(40, *height);
            out.pair(1, value);
            out.deg(50, *rotation_rad);
            out.deg(51, *oblique_rad);
            out.pair(7, style);
            out.i(72, i64::from(halign.code()));
            if let Some(pt) = align {
                out.pt3(11, *pt);
            }
            out.pair(100, "AcDbText");
            out.i(73, 0);
        }
        EntityKind::Solid { a, b, c } => {
            out.pair(100, "AcDbTrace");
            out.pt3(10, *a);
            out.pt3(11, *b);
            out.pt3(12, *c);
            out.pt3(13, *c);
        }
        EntityKind::Leader {
            vertices,
            dimstyle,
            text_height,
            arrow_enabled,
            creation_type,
            annotation,
        } => {
            out.pair(100, "AcDbLeader");
            out.pair(3, dimstyle);
            out.b(71, *arrow_enabled);
            out.i(72, 0);
            out.i(73, i64::from(*creation_type));
            out.i(74, 0);
            out.i(75, 0);
            out.f(40, *text_height);
            out.f(41, 0.0);
            out.u(76, vertices.len());
            for v in vertices {
                out.pt3(10, *v);
            }
            out.pt3(210, Vec3::new(0.0, 0.0, 1.0));
            out.pt3(211, Vec3::new(1.0, 0.0, 0.0));
            out.pt3(212, Vec3::ZERO);
            out.pt3(213, Vec3::ZERO);
            if !annotation.is_null() {
                out.hex(340, *annotation);
            }
            out.i(77, 256);
        }
        EntityKind::Dimension { base, kind } => {
            out.pair(100, "AcDbDimension");
            out.i(280, 0);
            out.pair(2, &base.block_name);
            out.pt3(10, base.def_pt);
            out.pt2(11, Vec2::new(base.text_mid.x, base.text_mid.y));
            out.f(31, base.text_mid.z);
            let dim_type: i64 = match kind {
                DimKind::Linear { .. } => 32,
                DimKind::Angular3Pt { .. } => 5,
                DimKind::Arc { .. } => 8,
                DimKind::Radius { .. } => 4,
                DimKind::Diameter { .. } => 3,
            };
            out.i(70, dim_type | 128);
            out.f(42, base.actual);
            out.i(73, 0);
            out.i(74, 0);
            out.i(75, 0);
            out.f(53, 0.0);
            out.i(71, 5);
            out.i(72, 1);
            out.pair(3, &base.style_name);
            out.pair(1, &base.user_text);
            match kind {
                DimKind::Linear {
                    ext1,
                    ext2,
                    rotation_rad,
                } => {
                    out.pair(100, "AcDbAlignedDimension");
                    out.pt3(13, *ext1);
                    out.pt3(14, *ext2);
                    out.deg(50, *rotation_rad);
                    out.pair(100, "AcDbRotatedDimension");
                }
                DimKind::Angular3Pt { vertex, ext1, ext2 } => {
                    out.pair(100, "AcDb3PointAngularDimension");
                    out.pt3(13, *ext1);
                    out.pt3(14, *ext2);
                    out.pt3(15, *vertex);
                }
                DimKind::Arc {
                    center,
                    ext1,
                    ext2,
                    start_param,
                    end_param,
                } => {
                    out.pair(100, "AcDbArcDimension");
                    out.pt3(13, *ext1);
                    out.pt3(14, *ext2);
                    out.pt3(15, *center);
                    out.f(40, *start_param);
                    out.f(41, *end_param);
                    out.i(70, 0);
                    out.b(71, false);
                }
                DimKind::Radius { chord_pt } => {
                    out.pair(100, "AcDbRadialDimension");
                    out.pt3(15, *chord_pt);
                    out.f(40, 0.0);
                }
                DimKind::Diameter { chord_pt } => {
                    out.pair(100, "AcDbDiametricDimension");
                    out.pt3(15, *chord_pt);
                    out.f(40, 0.0);
                }
            }
        }
        EntityKind::Hatch(hatch) => write_hatch(out, hatch),
        EntityKind::AttDef(def) => {
            out.pair(100, "AcDbText");
            out.pt3(10, def.insert);
            out.f(40, def.height);
            out.pair(1, &def.value);
            out.deg(50, def.rotation_rad);
            out.f(41, 1.0);
            out.deg(51, def.oblique_rad);
            out.pair(7, &def.style);
            out.i(71, 0);
            out.i(72, i64::from(def.halign.code()));
            out.pt3(11, def.align);
            out.pt3(210, Vec3::new(0.0, 0.0, 1.0));
            out.pair(100, "AcDbAttributeDefinition");
            out.i(280, 0);
            out.pair(3, &def.prompt);
            out.pair(2, &def.tag);
            out.i(70, 0);
            out.i(73, 0);
            out.i(74, 0);
            out.i(280, 0);
        }
        EntityKind::Insert {
            block_name,
            insert,
            scale,
            rotation_rad,
            attribs,
            seqend_handle,
        } => {
            out.pair(100, "AcDbBlockReference");
            if !attribs.is_empty() {
                out.i(66, 1);
            }
            out.pair(2, block_name);
            out.pt3(10, *insert);
            if (*scale - 1.0).abs() > 1e-12 {
                out.f(41, *scale);
                out.f(42, *scale);
                out.f(43, *scale);
            }
            if rotation_rad.abs() > 1e-12 {
                out.deg(50, *rotation_rad);
            }
            out.xdata(&entity.common.xdata);
            if !attribs.is_empty() {
                for att in attribs {
                    out.pair(0, "ATTRIB");
                    write_common(out, &att.common);
                    out.pair(100, "AcDbText");
                    out.pt3(10, att.insert);
                    out.f(40, att.height);
                    out.pair(1, &att.value);
                    out.deg(50, att.rotation_rad);
                    out.f(41, 1.0);
                    out.deg(51, att.oblique_rad);
                    out.pair(7, &att.style);
                    out.i(71, 0);
                    out.i(72, i64::from(att.halign.code()));
                    out.pt3(11, att.align);
                    out.pt3(210, Vec3::new(0.0, 0.0, 1.0));
                    out.pair(100, "AcDbAttribute");
                    out.i(280, 0);
                    out.pair(2, &att.tag);
                    out.i(70, 0);
                    out.i(73, 0);
                    out.i(74, 0);
                    out.i(280, 0);
                }
                out.pair(0, "SEQEND");
                out.hex(5, *seqend_handle);
                out.hex(330, entity.common.handle);
                out.pair(100, "AcDbEntity");
                if entity.common.paper_space {
                    out.i(67, 1);
                }
                out.pair(8, &entity.common.layer);
            }
            return;
        }
        EntityKind::Tolerance {
            insert,
            text,
            x_dir,
            dimstyle,
            text_height,
        } => {
            out.pair(100, "AcDbFcf");
            out.pair(3, dimstyle);
            out.pt3(10, *insert);
            out.pair(1, text);
            out.pt3(210, Vec3::new(0.0, 0.0, 1.0));
            out.pt3(11, *x_dir);
            out.xdata(&entity.common.xdata);
            out.pair(1001, "ACAD");
            out.pair(1000, "DSTYLE");
            out.pair(1002, "{");
            out.i(1070, 140);
            out.f(1040, *text_height);
            out.pair(1002, "}");
            return;
        }
        EntityKind::Table(tbl) => write_table(out, tbl),
        EntityKind::Viewport(vp) => {
            out.pair(100, "AcDbViewport");
            out.pt3(10, vp.center);
            out.f(40, vp.width);
            out.f(41, vp.height);
            out.i(68, i64::from(vp.id));
            out.i(69, i64::from(vp.id));
            out.pt2(12, Vec2::new(vp.view_center.x, vp.view_center.y));
            out.pt2(13, Vec2::new(0.0, 0.0));
            out.pt2(14, Vec2::new(10.0, 10.0));
            out.pt2(15, Vec2::new(10.0, 10.0));
            out.pt3(16, Vec3::new(0.0, 0.0, 1.0));
            out.pt3(17, Vec3::ZERO);
            out.f(42, 50.0);
            out.f(43, 0.0);
            out.f(44, 0.0);
            out.f(45, vp.view_height);
            out.f(50, 0.0);
            out.f(51, 0.0);
            out.i(72, 1000);
            out.i(90, i64::from(vp.status_flags));
            out.pair(1, "");
            out.i(281, 0);
            out.i(71, 0);
            out.i(74, 0);
            out.pt3(110, Vec3::ZERO);
            out.pt3(111, Vec3::new(1.0, 0.0, 0.0));
            out.pt3(112, Vec3::new(0.0, 1.0, 0.0));
            out.i(79, 0);
            out.f(146, 0.0);
            out.i(170, 0);
            out.i(61, 5);
            out.i(292, 1);
            out.i(282, 1);
            out.f(141, 0.0);
            out.f(142, 0.0);
        }
    }
    out.xdata(&entity.common.xdata);
}
