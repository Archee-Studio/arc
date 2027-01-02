use crate::codec::dxf::doc::{Doc, EntityKind, Handle, Vec2, Vec3};
use crate::codec::dxf::emit_ent::{Buf, write_entity};
use crate::codec::dxf::emit_obj::write_objects;

fn write_header(out: &mut Buf, doc: &Doc) {
    let h = &doc.header;
    out.pair(0, "SECTION");
    out.pair(2, "HEADER");
    out.pair(9, "$ACADVER");
    out.pair(1, "AC1032");
    out.pair(9, "$ACADMAINTVER");
    out.i(90, 377);
    out.pair(9, "$DWGCODEPAGE");
    out.pair(3, "ANSI_1252");
    out.pair(9, "$HANDSEED");
    out.hex(5, doc.handseed());
    out.pair(9, "$INSBASE");
    out.pt3(10, Vec3::ZERO);
    out.pair(9, "$EXTMIN");
    out.pt3(10, h.model_ext_min);
    out.pair(9, "$EXTMAX");
    out.pt3(10, h.model_ext_max);
    out.pair(9, "$LIMMIN");
    out.pt2(10, Vec2::new(0.0, 0.0));
    out.pair(9, "$LIMMAX");
    out.pt2(10, h.model_lim_max);
    out.pair(9, "$PEXTMIN");
    out.pt3(10, h.paper_ext_min);
    out.pair(9, "$PEXTMAX");
    out.pt3(10, h.paper_ext_max);
    out.pair(9, "$PLIMMIN");
    out.pt2(10, Vec2::new(0.0, 0.0));
    out.pair(9, "$PLIMMAX");
    out.pt2(10, h.paper_lim_max);
    out.pair(9, "$ORTHOMODE");
    out.i(70, 0);
    out.pair(9, "$LTSCALE");
    out.f(40, h.ltscale);
    out.pair(9, "$PSLTSCALE");
    out.b(70, h.psltscale);
    out.pair(9, "$CELTSCALE");
    out.f(40, 1.0);
    out.pair(9, "$TEXTSTYLE");
    out.pair(7, "Standard");
    out.pair(9, "$CLAYER");
    out.pair(8, "0");
    out.pair(9, "$CELTYPE");
    out.pair(6, "ByLayer");
    out.pair(9, "$CECOLOR");
    out.i(62, 256);
    out.pair(9, "$CELWEIGHT");
    out.i(370, -1);
    out.pair(9, "$DIMSTYLE");
    out.pair(2, "Standard");
    out.pair(9, "$DIMASSOC");
    out.i(280, i64::from(h.dimassoc));
    out.pair(9, "$INSUNITS");
    out.i(70, i64::from(h.insunits));
    out.pair(9, "$MEASUREMENT");
    out.i(70, i64::from(h.measurement));
    out.pair(9, "$TILEMODE");
    out.i(70, 1);
    out.pair(9, "$PSTYLEMODE");
    out.i(290, 1);
    out.pair(9, "$LWDISPLAY");
    out.i(290, 0);
    out.pair(9, "$VISRETAIN");
    out.i(70, 1);
    out.pair(9, "$MAXACTVP");
    out.i(70, 64);
    out.pair(9, "$WORLDVIEW");
    out.i(70, 1);
    out.pair(9, "$UCSORG");
    out.pt3(10, Vec3::ZERO);
    out.pair(9, "$UCSXDIR");
    out.pt3(10, Vec3::new(1.0, 0.0, 0.0));
    out.pair(9, "$UCSYDIR");
    out.pt3(10, Vec3::new(0.0, 1.0, 0.0));
    out.pair(0, "ENDSEC");
}

fn write_classes(out: &mut Buf, doc: &Doc) {
    let table_count = doc
        .entities
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Table(_)))
        .count();
    let dimassoc_count = doc.dim_assocs.len();
    out.pair(0, "SECTION");
    out.pair(2, "CLASSES");
    let defs: &[(&str, &str, &str, i64, usize, i64, i64)] = &[
        (
            "ACDBDICTIONARYWDFLT",
            "AcDbDictionaryWithDefault",
            "ObjectDBX Classes",
            0,
            1,
            0,
            0,
        ),
        (
            "LAYOUT",
            "AcDbLayout",
            "ObjectDBX Classes",
            0,
            doc.layouts.len(),
            0,
            0,
        ),
        (
            "ACDBPLACEHOLDER",
            "AcDbPlaceHolder",
            "ObjectDBX Classes",
            0,
            1,
            0,
            0,
        ),
        (
            "ACAD_TABLE",
            "AcDbTable",
            "ObjectDBX Classes",
            1025,
            table_count,
            0,
            1,
        ),
        (
            "TABLESTYLE",
            "AcDbTableStyle",
            "ObjectDBX Classes",
            4095,
            doc.table_styles.len(),
            0,
            0,
        ),
        (
            "MLEADERSTYLE",
            "AcDbMLeaderStyle",
            "ACDB_MLEADER_CLASS",
            4095,
            1,
            0,
            0,
        ),
        (
            "DIMASSOC",
            "AcDbDimAssoc",
            "AcDbDimAssoc|Product Desc:     AcDim ARX App For Dimension",
            0,
            dimassoc_count,
            0,
            0,
        ),
    ];
    for &(dxf_name, cpp_name, app, flags, count, proxy, is_ent) in defs {
        out.pair(0, "CLASS");
        out.pair(1, dxf_name);
        out.pair(2, cpp_name);
        out.pair(3, app);
        out.i(90, flags);
        out.u(91, count);
        out.i(280, proxy);
        out.i(281, is_ent);
    }
    if table_count > 0 {
        for (dxf_name, cpp_name) in [
            ("TABLECONTENT", "AcDbTableContent"),
            ("TABLEGEOMETRY", "AcDbTableGeometry"),
        ] {
            out.pair(0, "CLASS");
            out.pair(1, dxf_name);
            out.pair(2, cpp_name);
            out.pair(3, "ObjectDBX Classes");
            out.i(90, 0);
            out.u(91, table_count);
            out.i(280, 0);
            out.i(281, 0);
        }
    }
    out.pair(0, "ENDSEC");
}

fn write_table_head(out: &mut Buf, name: &str, handle: Handle, count: usize) {
    out.pair(0, "TABLE");
    out.pair(2, name);
    out.hex(5, handle);
    out.hex(330, Handle::NULL);
    out.pair(100, "AcDbSymbolTable");
    out.u(70, count);
}

fn write_tables(out: &mut Buf, doc: &Doc) {
    let hd = &doc.handles;
    out.pair(0, "SECTION");
    out.pair(2, "TABLES");

    write_table_head(out, "VPORT", hd.vport_control, 1);
    out.pair(0, "VPORT");
    out.hex(5, hd.vport_active);
    out.hex(330, hd.vport_control);
    out.pair(100, "AcDbSymbolTableRecord");
    out.pair(100, "AcDbViewportTableRecord");
    out.pair(2, "*Active");
    out.i(70, 0);
    out.pt2(10, Vec2::new(0.0, 0.0));
    out.pt2(11, Vec2::new(1.0, 1.0));
    out.pt2(12, doc.vport_center);
    out.pt2(13, Vec2::new(0.0, 0.0));
    out.pt2(14, Vec2::new(0.5, 0.5));
    out.pt2(15, Vec2::new(10.0, 10.0));
    out.pt3(16, Vec3::new(0.0, 0.0, 1.0));
    out.pt3(17, Vec3::ZERO);
    out.f(40, doc.vport_height);
    out.f(41, 1.0);
    out.f(42, 50.0);
    out.f(43, 0.0);
    out.f(44, 0.0);
    out.f(50, 0.0);
    out.f(51, 0.0);
    out.i(71, 0);
    out.i(72, 100);
    out.i(73, 1);
    out.i(74, 3);
    out.i(75, 0);
    out.i(76, 0);
    out.i(77, 0);
    out.i(78, 0);
    out.i(281, 0);
    out.i(65, 1);
    out.pt3(110, Vec3::ZERO);
    out.pt3(111, Vec3::new(1.0, 0.0, 0.0));
    out.pt3(112, Vec3::new(0.0, 1.0, 0.0));
    out.i(79, 0);
    out.f(146, 0.0);
    out.i(60, 2);
    out.i(61, 5);
    out.i(292, 1);
    out.i(282, 1);
    out.f(141, 0.0);
    out.f(142, 0.0);
    out.i(63, 250);
    out.pair(0, "ENDTAB");

    write_table_head(out, "LTYPE", hd.ltype_control, doc.line_types.len());
    for lt in &doc.line_types {
        out.pair(0, "LTYPE");
        out.hex(5, lt.handle);
        out.hex(330, hd.ltype_control);
        out.pair(100, "AcDbSymbolTableRecord");
        out.pair(100, "AcDbLinetypeTableRecord");
        out.pair(2, &lt.name);
        out.i(70, 0);
        out.pair(3, &lt.description);
        out.i(72, 65);
        out.u(73, lt.elements.len());
        out.f(40, lt.pattern_length);
        for el in &lt.elements {
            out.f(49, *el);
            out.i(74, 0);
        }
    }
    out.pair(0, "ENDTAB");

    write_table_head(out, "LAYER", hd.layer_control, doc.layers.len());
    for layer in &doc.layers {
        out.pair(0, "LAYER");
        out.hex(5, layer.handle);
        out.hex(330, hd.layer_control);
        out.pair(100, "AcDbSymbolTableRecord");
        out.pair(100, "AcDbLayerTableRecord");
        out.pair(2, &layer.name);
        out.i(70, 0);
        out.i(62, i64::from(layer.color));
        out.pair(6, &layer.linetype);
        out.i(370, i64::from(layer.line_weight));
        out.hex(390, hd.placeholder_normal);
        out.i(290, 1);
    }
    out.pair(0, "ENDTAB");

    write_table_head(out, "STYLE", hd.style_control, doc.text_styles.len());
    for st in &doc.text_styles {
        out.pair(0, "STYLE");
        out.hex(5, st.handle);
        out.hex(330, hd.style_control);
        out.pair(100, "AcDbSymbolTableRecord");
        out.pair(100, "AcDbTextStyleTableRecord");
        out.pair(2, &st.name);
        out.i(70, 0);
        out.f(40, 0.0);
        out.f(41, 1.0);
        out.deg(50, st.oblique_rad);
        out.i(71, 0);
        out.f(42, 2.5);
        out.pair(3, &st.font_file);
        out.pair(4, "");
        if let Some(tt) = &st.truetype {
            out.pair(1001, "ACAD");
            out.pair(1000, tt);
            out.i(1071, 34);
        }
    }
    out.pair(0, "ENDTAB");

    write_table_head(out, "VIEW", hd.view_control, 0);
    out.pair(0, "ENDTAB");

    write_table_head(out, "UCS", hd.ucs_control, 0);
    out.pair(0, "ENDTAB");

    write_table_head(out, "APPID", hd.appid_control, doc.app_ids.len());
    for (handle, name) in &doc.app_ids {
        out.pair(0, "APPID");
        out.hex(5, *handle);
        out.hex(330, hd.appid_control);
        out.pair(100, "AcDbSymbolTableRecord");
        out.pair(100, "AcDbRegAppTableRecord");
        out.pair(2, name);
        out.i(70, 0);
    }
    out.pair(0, "ENDTAB");

    write_table_head(out, "DIMSTYLE", hd.dimstyle_control, doc.dim_styles.len());
    out.pair(100, "AcDbDimStyleTable");
    out.i(71, 1);
    for ds in &doc.dim_styles {
        out.pair(0, "DIMSTYLE");
        out.hex(105, ds.handle);
        out.hex(330, hd.dimstyle_control);
        out.pair(100, "AcDbSymbolTableRecord");
        out.pair(100, "AcDbDimStyleTableRecord");
        out.pair(2, &ds.name);
        out.i(70, 0);
        out.f(40, ds.dimscale);
        out.f(41, ds.dimasz);
        out.f(42, ds.dimexo);
        out.f(43, ds.dimdli);
        out.f(44, ds.dimexe);
        out.f(140, ds.dimtxt);
        out.f(141, 0.09);
        out.f(143, 25.4);
        out.f(144, ds.dimlfac);
        out.f(146, 1.0);
        out.f(147, ds.dimgap);
        out.i(69, i64::from(ds.dimtfill));
        out.b(73, ds.dimtih);
        out.b(74, ds.dimtoh);
        out.i(77, i64::from(ds.dimtad));
        out.i(78, i64::from(ds.dimzin));
        out.i(172, 0);
        out.i(173, 1);
        out.i(271, i64::from(ds.dimdec));
        out.i(272, i64::from(ds.dimdec));
        out.i(273, 2);
        out.i(274, 3);
        out.i(277, 2);
        out.i(278, i64::from(ds.dimdsep));
        out.i(284, 8);
        out.i(289, 3);
        out.hex(340, ds.dimtxsty);
        if !ds.dimldrblk.is_null() {
            out.hex(341, ds.dimldrblk);
        }
        out.i(371, -2);
        out.i(372, -2);
    }
    out.pair(0, "ENDTAB");

    write_table_head(out, "BLOCK_RECORD", hd.block_control, doc.blocks.len());
    for br in &doc.blocks {
        out.pair(0, "BLOCK_RECORD");
        out.hex(5, br.handle);
        out.hex(330, hd.block_control);
        out.pair(100, "AcDbSymbolTableRecord");
        out.pair(100, "AcDbBlockTableRecord");
        out.pair(2, &br.name);
        out.hex(340, br.layout_handle);
        out.i(70, i64::from(br.units));
        out.i(280, 1);
        out.i(281, 0);
    }
    out.pair(0, "ENDTAB");
    out.pair(0, "ENDSEC");
}

fn write_blocks(out: &mut Buf, doc: &Doc) {
    let hd = &doc.handles;
    out.pair(0, "SECTION");
    out.pair(2, "BLOCKS");
    for br in &doc.blocks {
        out.pair(0, "BLOCK");
        out.hex(5, br.begin_handle);
        out.hex(330, br.handle);
        out.pair(100, "AcDbEntity");
        if br.paper_space {
            out.i(67, 1);
        }
        out.pair(8, "0");
        out.pair(100, "AcDbBlockBegin");
        out.pair(2, &br.name);
        let anon = br.name.starts_with('*')
            && br.handle != hd.model_block
            && br.handle != hd.paper_block;
        out.i(70, i64::from(anon));
        out.pt3(10, Vec3::ZERO);
        out.pair(3, &br.name);
        out.pair(1, "");
        if br.handle != hd.model_block && br.handle != hd.paper_block {
            for ent in doc.entities.iter().filter(|e| e.common.owner == br.handle) {
                write_entity(out, ent);
            }
        }
        out.pair(0, "ENDBLK");
        out.hex(5, br.end_handle);
        out.hex(330, br.handle);
        out.pair(100, "AcDbEntity");
        if br.paper_space {
            out.i(67, 1);
        }
        out.pair(8, "0");
        out.pair(100, "AcDbBlockEnd");
    }
    out.pair(0, "ENDSEC");
}

pub(crate) fn emit_dxf(doc: &Doc) -> Vec<u8> {
    let mut out = Buf::with_capacity(65_536);
    write_header(&mut out, doc);
    write_classes(&mut out, doc);
    write_tables(&mut out, doc);
    write_blocks(&mut out, doc);
    out.pair(0, "SECTION");
    out.pair(2, "ENTITIES");
    let hd = &doc.handles;
    for ent in &doc.entities {
        if ent.common.owner == hd.model_block || ent.common.owner == hd.paper_block {
            write_entity(&mut out, ent);
        }
    }
    out.pair(0, "ENDSEC");
    write_objects(&mut out, doc);
    out.pair(0, "EOF");
    out.into_bytes()
}
