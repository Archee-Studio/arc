use crate::codec::dxf::doc::{Doc, EntityKind, Handle, TableEntity, TableStyleObj, Vec2, Vec3};
use crate::codec::dxf::emit_ent::Buf;

fn write_table_style(out: &mut Buf, ts: &TableStyleObj) {
    out.pair(0, "TABLESTYLE");
    out.hex(5, ts.handle);
    out.reactors(&[ts.owner]);
    out.hex(330, ts.owner);
    out.pair(100, "AcDbTableStyle");
    out.i(280, 0);
    out.pair(3, "");
    out.i(70, 0);
    out.i(71, if ts.is_standard { 0 } else { 3 });
    out.f(40, ts.margin);
    out.f(41, ts.margin);
    out.b(280, !ts.is_standard);
    out.b(281, !ts.is_standard);
    for row_idx in 0..3 {
        let align = if ts.is_standard && row_idx == 0 { 2 } else { 5 };
        let height = if ts.is_standard && row_idx == 0 {
            0.18
        } else {
            ts.text_height
        };
        out.pair(7, &ts.text_style);
        out.f(140, height);
        out.i(170, align);
        out.i(62, i64::from(ts.text_color));
        out.i(63, 7);
        out.i(283, 0);
        out.i(90, 512);
        out.i(91, 0);
        out.pair(1, "");
        for (i, border) in [
            &ts.outer,
            &ts.inner,
            &ts.outer,
            &ts.outer,
            &ts.inner,
            &ts.outer,
        ]
        .into_iter()
        .enumerate()
        {
            let code_off = i32::try_from(i).unwrap_or(0);
            out.i(274 + code_off, i64::from(border.weight));
            out.i(284 + code_off, 1);
            out.i(64 + code_off, i64::from(border.color));
        }
    }
}

fn write_table_aux(out: &mut Buf, tbl: &TableEntity) {
    let xdict = tbl.xrecord_handle;
    out.pair(0, "TABLECONTENT");
    out.hex(5, tbl.content_handle);
    out.reactors(&[xdict]);
    out.hex(330, xdict);
    out.pair(100, "AcDbLinkedData");
    out.pair(1, "");
    out.pair(300, "");
    out.pair(100, "AcDbLinkedTableData");
    out.u(90, tbl.col_widths.len());
    for (ci, width) in tbl.col_widths.iter().enumerate() {
        out.pair(300, "COLUMN");
        out.pair(1, "LINKEDTABLEDATACOLUMN_BEGIN");
        out.pair(300, "");
        out.i(91, 0);
        out.pair(301, "CUSTOMDATA");
        out.pair(1, "DATAMAP_BEGIN");
        out.i(90, 0);
        out.pair(309, "DATAMAP_END");
        out.pair(309, "LINKEDTABLEDATACOLUMN_END");
        out.pair(1, "FORMATTEDTABLEDATACOLUMN_BEGIN");
        out.pair(300, "COLUMNTABLEFORMAT");
        out.pair(1, "TABLEFORMAT_BEGIN");
        out.i(90, 3);
        out.i(170, 0);
        out.pair(309, "TABLEFORMAT_END");
        out.pair(309, "FORMATTEDTABLEDATACOLUMN_END");
        out.pair(1, "TABLECOLUMN_BEGIN");
        out.u(90, ci);
        out.f(40, *width);
        out.pair(309, "TABLECOLUMN_END");
    }
    out.u(90, tbl.row_heights.len());
    for (ri, (row, height)) in tbl.rows.iter().zip(&tbl.row_heights).enumerate() {
        out.pair(301, "ROW");
        out.pair(1, "LINKEDTABLEDATAROW_BEGIN");
        out.u(90, row.len());
        for cell in row {
            out.pair(300, "CELL");
            out.pair(1, "LINKEDTABLEDATACELL_BEGIN");
            out.i(90, 0);
            out.pair(300, "");
            out.i(91, 0);
            out.pair(301, "CUSTOMDATA");
            out.pair(1, "DATAMAP_BEGIN");
            out.i(90, 0);
            out.pair(309, "DATAMAP_END");
            out.i(92, 0);
            out.i(95, 1);
            out.pair(302, "CONTENT");
            out.pair(1, "CELLCONTENT_BEGIN");
            out.i(90, 1);
            out.pair(300, "VALUE");
            out.i(93, 0);
            out.i(90, 4);
            out.pair(1, &cell.text);
            out.i(94, 0);
            out.pair(300, "");
            out.pair(302, &cell.text);
            out.pair(304, "ACVALUE_END");
            out.i(91, 0);
            out.pair(309, "CELLCONTENT_END");
            out.pair(1, "FORMATTEDCELLCONTENT_BEGIN");
            out.i(170, 0);
            out.pair(309, "FORMATTEDCELLCONTENT_END");
            out.pair(309, "LINKEDTABLEDATACELL_END");
            out.pair(1, "FORMATTEDTABLEDATACELL_BEGIN");
            out.pair(300, "CELLTABLEFORMAT");
            out.pair(1, "TABLEFORMAT_BEGIN");
            out.i(90, 1);
            out.i(170, 1);
            out.i(91, 0);
            out.i(92, 16);
            out.i(62, 0);
            out.i(93, 1);
            out.pair(300, "CONTENTFORMAT");
            out.pair(1, "CONTENTFORMAT_BEGIN");
            out.i(90, 0);
            out.i(91, 0);
            out.i(92, 0);
            out.i(93, 0);
            out.pair(300, "");
            out.f(40, 0.0);
            out.f(140, 1.0);
            out.i(94, i64::from(cell.alignment));
            out.i(62, 0);
            out.hex(340, Handle::NULL);
            out.f(144, cell.text_height.unwrap_or(0.18));
            out.pair(309, "CONTENTFORMAT_END");
            out.i(171, 0);
            out.i(94, 0);
            out.pair(309, "TABLEFORMAT_END");
            out.pair(309, "FORMATTEDTABLEDATACELL_END");
            out.pair(1, "TABLECELL_BEGIN");
            out.i(90, 0);
            out.i(91, 0);
            out.pair(309, "TABLECELL_END");
        }
        out.i(90, 0);
        out.pair(301, "CUSTOMDATA");
        out.pair(1, "DATAMAP_BEGIN");
        out.i(90, 0);
        out.pair(309, "DATAMAP_END");
        out.pair(309, "LINKEDTABLEDATAROW_END");
        out.pair(1, "FORMATTEDTABLEDATAROW_BEGIN");
        out.pair(300, "ROWTABLEFORMAT");
        out.pair(1, "TABLEFORMAT_BEGIN");
        out.i(90, 2);
        out.i(170, 0);
        out.pair(309, "TABLEFORMAT_END");
        out.pair(309, "FORMATTEDTABLEDATAROW_END");
        out.pair(1, "TABLEROW_BEGIN");
        out.u(90, ri);
        out.f(40, *height);
        out.pair(309, "TABLEROW_END");
    }
    out.i(92, 0);
    out.pair(100, "AcDbFormattedTableData");
    out.pair(300, "TABLEFORMAT");
    out.pair(1, "TABLEFORMAT_BEGIN");
    out.i(90, 4);
    out.i(170, 0);
    out.pair(309, "TABLEFORMAT_END");
    out.i(90, 0);
    out.pair(100, "AcDbTableContent");
    out.hex(340, tbl.style_handle);
    out.pair(0, "TABLEGEOMETRY");
    out.hex(5, tbl.geometry_handle);
    out.hex(330, xdict);
    out.pair(100, "AcDbTableGeometry");
    out.u(90, tbl.row_heights.len());
    out.u(91, tbl.col_widths.len());
    out.u(92, tbl.row_heights.len() * tbl.col_widths.len());
    for _ in 0..(tbl.row_heights.len() * tbl.col_widths.len()) {
        out.i(93, 0);
        out.f(40, 0.0);
        out.f(41, 0.0);
        out.hex(330, Handle::NULL);
        out.i(94, 0);
    }
}

pub(crate) fn write_objects(out: &mut Buf, doc: &Doc) {
    let hd = &doc.handles;
    out.pair(0, "SECTION");
    out.pair(2, "OBJECTS");

    for dict in doc.dicts.values() {
        out.pair(0, "DICTIONARY");
        out.hex(5, dict.handle);
        if let Some(r) = dict.reactor {
            out.reactors(&[r]);
        }
        out.hex(330, dict.owner);
        out.pair(100, "AcDbDictionary");
        out.b(280, dict.hard_owner);
        out.i(281, 1);
        for (k, v) in &dict.entries {
            out.pair(3, k);
            out.hex(if dict.hard_owner { 360 } else { 350 }, *v);
        }
    }

    out.pair(0, "ACDBDICTIONARYWDFLT");
    out.hex(5, hd.plotstyle_dict);
    out.hex(330, hd.nod);
    out.pair(100, "AcDbDictionary");
    out.i(281, 1);
    out.pair(3, "Normal");
    out.hex(350, hd.placeholder_normal);
    out.pair(100, "AcDbDictionaryWithDefault");
    out.hex(340, hd.placeholder_normal);

    out.pair(0, "MLINESTYLE");
    out.hex(5, hd.mlinestyle_std);
    out.hex(330, hd.mlinestyle_dict);
    out.pair(100, "AcDbMlineStyle");
    out.pair(2, "Standard");
    out.i(70, 0);
    out.pair(3, "");
    out.i(62, 256);
    out.f(51, 90.0);
    out.f(52, 90.0);
    out.i(71, 2);
    out.f(49, 0.5);
    out.i(62, 256);
    out.pair(6, "BYLAYER");
    out.f(49, -0.5);
    out.i(62, 256);
    out.pair(6, "BYLAYER");

    out.pair(0, "MLEADERSTYLE");
    out.hex(5, hd.mleaderstyle_std);
    out.hex(330, hd.mleaderstyle_dict);
    out.pair(100, "AcDbMLeaderStyle");
    out.i(179, 2);
    out.i(170, 2);
    out.i(171, 0);
    out.i(172, 0);
    out.i(90, 2);
    out.f(40, 0.0);
    out.f(41, 0.0);
    out.i(173, 1);
    out.i(91, -1056964608);
    out.hex(340, hd.style_std);
    out.i(92, -2);
    out.i(290, 1);
    out.f(42, 0.09);
    out.i(291, 1);
    out.f(43, 0.36);
    out.pair(3, "");
    out.f(44, 0.18);
    out.pair(300, "");
    out.hex(342, hd.style_std);
    out.i(174, 1);
    out.i(178, 1);
    out.i(175, 1);
    out.i(176, 0);
    out.i(93, -1056964608);
    out.f(45, 0.18);
    out.i(292, 0);
    out.i(297, 0);
    out.f(46, 0.0);
    out.i(94, -1056964608);
    out.f(47, 1.0);
    out.f(49, 1.0);
    out.f(140, 1.0);
    out.i(293, 0);
    out.f(141, 0.0);
    out.i(294, 0);
    out.i(177, 0);
    out.f(142, 1.0);
    out.i(295, 0);
    out.i(296, 0);
    out.f(143, 0.125);
    out.i(271, 0);
    out.i(272, 4);
    out.i(273, 0);
    out.i(298, 0);

    for ts in &doc.table_styles {
        write_table_style(out, ts);
    }

    for lay in &doc.layouts {
        out.pair(0, "LAYOUT");
        out.hex(5, lay.handle);
        out.reactors(&[lay.owner]);
        out.hex(330, lay.owner);
        out.pair(100, "AcDbPlotSettings");
        out.pair(1, "");
        out.pair(2, "");
        out.pair(4, &lay.paper_size);
        out.pair(6, "");
        out.pair(7, &lay.plot_style_sheet);
        for c in 40..=43 {
            out.f(c, 0.0);
        }
        out.f(44, lay.paper_width);
        out.f(45, lay.paper_height);
        for c in [46, 47, 48, 49, 140, 141] {
            out.f(c, 0.0);
        }
        out.f(142, 1.0);
        out.f(143, 1.0);
        out.f(147, 1.0);
        out.f(148, 0.0);
        out.f(149, 0.0);
        out.i(70, if lay.is_model { 1024 } else { 0 });
        out.i(72, if lay.is_model { 0 } else { 1 });
        out.i(73, 0);
        out.i(74, 5);
        out.i(75, if lay.is_model { 0 } else { 16 });
        out.i(76, 0);
        out.i(77, 0);
        out.i(78, 300);
        out.pair(100, "AcDbLayout");
        out.pair(1, &lay.name);
        out.i(70, i64::from(lay.is_model));
        out.i(71, i64::from(!lay.is_model));
        out.pt2(10, Vec2::new(0.0, 0.0));
        out.pt2(11, Vec2::new(lay.paper_width, lay.paper_height));
        out.pt3(12, Vec3::ZERO);
        out.pt3(14, Vec3::ZERO);
        out.pt3(
            15,
            if lay.is_model {
                Vec3::new(12.0, 9.0, 0.0)
            } else {
                Vec3::new(lay.paper_width, lay.paper_height, 0.0)
            },
        );
        out.f(146, 0.0);
        out.pt3(13, Vec3::ZERO);
        out.pt3(16, Vec3::new(1.0, 0.0, 0.0));
        out.pt3(17, Vec3::new(0.0, 1.0, 0.0));
        out.i(76, 0);
        out.hex(330, lay.block_record);
        if !lay.last_viewport.is_null() {
            out.hex(331, lay.last_viewport);
        }
    }

    out.pair(0, "ACDBPLACEHOLDER");
    out.hex(5, hd.placeholder_normal);
    out.reactors(&[hd.plotstyle_dict]);
    out.hex(330, hd.plotstyle_dict);

    for grp in &doc.groups {
        out.pair(0, "GROUP");
        out.hex(5, grp.handle);
        out.hex(330, grp.owner);
        out.pair(100, "AcDbGroup");
        out.pair(300, &grp.description);
        out.i(70, 0);
        out.i(71, 1);
        for ent in &grp.entities {
            out.hex(340, *ent);
        }
    }

    for da in &doc.dim_assocs {
        out.pair(0, "DIMASSOC");
        out.hex(5, da.handle);
        out.reactors(&[da.reactor]);
        out.hex(330, da.owner);
        out.pair(100, "AcDbDimAssoc");
        out.hex(330, da.dimension);
        out.i(90, i64::from(da.associativity));
        out.i(70, 0);
        out.i(71, 0);
        for slot in &da.refs {
            for r in slot {
                out.pair(1, "AcDbOsnapPointRef");
                out.i(72, i64::from(r.osnap_type));
                out.hex(331, r.xref);
                out.i(73, 0);
                out.i(91, 0);
                out.f(40, r.osnap_distance);
                out.pt3(10, Vec3::ZERO);
                out.i(75, 0);
            }
        }
    }

    for xr in &doc.xrecords {
        out.pair(0, "XRECORD");
        out.hex(5, xr.handle);
        out.hex(330, xr.owner);
        out.pair(100, "AcDbXrecord");
        out.i(280, 0);
        for (code, val) in &xr.pairs {
            out.pair(*code, val);
        }
    }

    for ent in &doc.entities {
        if let EntityKind::Table(tbl) = &ent.kind {
            write_table_aux(out, tbl);
        }
    }

    out.pair(0, "ENDSEC");
}
