use std::collections::BTreeMap;

use crate::codec::dxf::doc::{
    BlockRecord, CellBorder, DimStyle, Doc, Handle, Handles, Layer, LayoutObj, LineType,
    TableStyleObj, TextStyle, Vec2, Vec3,
};

impl Doc {
    pub(crate) fn new() -> Self {
        let mut next = 1_u64;
        let mut alloc = || {
            let h = Handle(next);
            next += 1;
            h
        };
        let handles = Handles {
            block_control: alloc(),
            layer_control: alloc(),
            style_control: alloc(),
            ltype_control: alloc(),
            view_control: alloc(),
            ucs_control: alloc(),
            vport_control: alloc(),
            appid_control: alloc(),
            dimstyle_control: alloc(),
            nod: alloc(),
            model_block: alloc(),
            paper_block: alloc(),
            group_dict: alloc(),
            mlinestyle_dict: alloc(),
            layout_dict: alloc(),
            plotsettings_dict: alloc(),
            plotstyle_dict: alloc(),
            material_dict: alloc(),
            color_dict: alloc(),
            visualstyle_dict: alloc(),
            mleaderstyle_dict: alloc(),
            tablestyle_dict: alloc(),
            vardict: alloc(),
            mlinestyle_std: alloc(),
            mleaderstyle_std: alloc(),
            tablestyle_std: alloc(),
            layout_model: alloc(),
            layout_paper: alloc(),
            placeholder_normal: alloc(),
            vport_active: alloc(),
            ltype_byblock: alloc(),
            ltype_bylayer: alloc(),
            ltype_cont: alloc(),
            layer_0: alloc(),
            style_std: alloc(),
            dimstyle_std: alloc(),
            appid_acad: alloc(),
        };
        let model_begin = alloc();
        let model_end = alloc();
        let paper_begin = alloc();
        let paper_end = alloc();
        let mut doc = Self {
            next_handle: next,
            handles,
            header: crate::codec::dxf::doc::Header {
                model_ext_min: Vec3::ZERO,
                model_ext_max: Vec3::ZERO,
                model_lim_max: Vec2::new(420.0, 297.0),
                paper_ext_min: Vec3::ZERO,
                paper_ext_max: Vec3::new(420.0, 297.0, 0.0),
                paper_lim_max: Vec2::new(420.0, 297.0),
                ltscale: 1.0,
                psltscale: false,
                insunits: 4,
                measurement: 1,
                dimassoc: 2,
            },
            vport_center: Vec2::new(210.0, 148.5),
            vport_height: 311.85,
            line_types: Vec::new(),
            layers: Vec::new(),
            text_styles: Vec::new(),
            dim_styles: Vec::new(),
            app_ids: Vec::new(),
            blocks: Vec::new(),
            entities: Vec::new(),
            entity_index: BTreeMap::new(),
            dicts: BTreeMap::new(),
            groups: Vec::new(),
            layouts: Vec::new(),
            table_styles: Vec::new(),
            dim_assocs: Vec::new(),
            xrecords: Vec::new(),
        };
        doc.seed_defaults(model_begin, model_end, paper_begin, paper_end);
        doc
    }

    fn seed_defaults(
        &mut self,
        model_begin: Handle,
        model_end: Handle,
        paper_begin: Handle,
        paper_end: Handle,
    ) {
        self.line_types.push(LineType {
            handle: self.handles.ltype_byblock,
            name: "ByBlock".to_owned(),
            description: String::new(),
            elements: Vec::new(),
            pattern_length: 0.0,
        });
        self.line_types.push(LineType {
            handle: self.handles.ltype_bylayer,
            name: "ByLayer".to_owned(),
            description: String::new(),
            elements: Vec::new(),
            pattern_length: 0.0,
        });
        self.line_types.push(LineType {
            handle: self.handles.ltype_cont,
            name: "Continuous".to_owned(),
            description: "Solid line".to_owned(),
            elements: Vec::new(),
            pattern_length: 0.0,
        });
        self.layers.push(Layer {
            handle: self.handles.layer_0,
            name: "0".to_owned(),
            color: 7,
            line_weight: -3,
            linetype: "Continuous".to_owned(),
        });
        self.text_styles.push(TextStyle {
            handle: self.handles.style_std,
            name: "Standard".to_owned(),
            font_file: "txt".to_owned(),
            truetype: None,
            oblique_rad: 0.0,
        });
        self.dim_styles.push(DimStyle {
            handle: self.handles.dimstyle_std,
            name: "Standard".to_owned(),
            dimtxt: 0.18,
            dimasz: 0.18,
            dimexe: 1.25,
            dimexo: 0.625,
            dimgap: 0.625,
            dimdli: 3.75,
            dimtad: 0,
            dimtih: true,
            dimtoh: true,
            dimtfill: 0,
            dimscale: 1.0,
            dimlfac: 1.0,
            dimdec: 4,
            dimzin: 0,
            dimldrblk: Handle::NULL,
            dimdsep: 46,
            dimtxsty: self.handles.style_std,
        });
        self.app_ids.push((self.handles.appid_acad, "ACAD".to_owned()));
        self.blocks.push(BlockRecord {
            handle: self.handles.model_block,
            begin_handle: model_begin,
            end_handle: model_end,
            name: "*Model_Space".to_owned(),
            layout_handle: self.handles.layout_model,
            units: 0,
            paper_space: false,
        });
        self.blocks.push(BlockRecord {
            handle: self.handles.paper_block,
            begin_handle: paper_begin,
            end_handle: paper_end,
            name: "*Paper_Space".to_owned(),
            layout_handle: self.handles.layout_paper,
            units: 0,
            paper_space: true,
        });
        self.seed_objects();
    }

    fn seed_objects(&mut self) {
        let hd = &self.handles;
        let nod_entries = vec![
            ("ACAD_GROUP".to_owned(), hd.group_dict),
            ("ACAD_MLINESTYLE".to_owned(), hd.mlinestyle_dict),
            ("ACAD_LAYOUT".to_owned(), hd.layout_dict),
            ("ACAD_PLOTSETTINGS".to_owned(), hd.plotsettings_dict),
            ("ACAD_PLOTSTYLENAME".to_owned(), hd.plotstyle_dict),
            ("ACAD_MATERIAL".to_owned(), hd.material_dict),
            ("ACAD_COLOR".to_owned(), hd.color_dict),
            ("ACAD_VISUALSTYLE".to_owned(), hd.visualstyle_dict),
            ("ACAD_MLEADERSTYLE".to_owned(), hd.mleaderstyle_dict),
            ("ACAD_TABLESTYLE".to_owned(), hd.tablestyle_dict),
            ("AcDbVariableDictionary".to_owned(), hd.vardict),
        ];
        let nod = hd.nod;
        let (mlinestyle_dict, mlinestyle_std) = (hd.mlinestyle_dict, hd.mlinestyle_std);
        let (layout_dict, layout_model, layout_paper) =
            (hd.layout_dict, hd.layout_model, hd.layout_paper);
        let (mleaderstyle_dict, mleaderstyle_std) = (hd.mleaderstyle_dict, hd.mleaderstyle_std);
        let (tablestyle_dict, tablestyle_std) = (hd.tablestyle_dict, hd.tablestyle_std);
        let (model_block, paper_block) = (hd.model_block, hd.paper_block);
        let sub_dicts = [
            (hd.group_dict, Vec::new()),
            (mlinestyle_dict, vec![("Standard".to_owned(), mlinestyle_std)]),
            (
                layout_dict,
                vec![
                    ("Model".to_owned(), layout_model),
                    ("Layout1".to_owned(), layout_paper),
                ],
            ),
            (hd.plotsettings_dict, Vec::new()),
            (hd.material_dict, Vec::new()),
            (hd.color_dict, Vec::new()),
            (hd.visualstyle_dict, Vec::new()),
            (mleaderstyle_dict, vec![("Standard".to_owned(), mleaderstyle_std)]),
            (tablestyle_dict, vec![("Standard".to_owned(), tablestyle_std)]),
            (hd.vardict, Vec::new()),
        ];
        self.dicts.insert(
            nod,
            crate::codec::dxf::doc::DictObj {
                handle: nod,
                owner: Handle::NULL,
                hard_owner: false,
                reactor: None,
                entries: nod_entries,
            },
        );
        for (h, entries) in sub_dicts {
            self.dicts.insert(
                h,
                crate::codec::dxf::doc::DictObj {
                    handle: h,
                    owner: nod,
                    hard_owner: false,
                    reactor: None,
                    entries,
                },
            );
        }
        self.table_styles.push(TableStyleObj {
            handle: tablestyle_std,
            owner: tablestyle_dict,
            text_style: "Standard".to_owned(),
            text_height: 0.25,
            text_color: 0,
            margin: 0.06,
            outer: CellBorder { color: 0, weight: -2 },
            inner: CellBorder { color: 0, weight: -2 },
            is_standard: true,
        });
        self.layouts.push(LayoutObj {
            handle: layout_model,
            owner: layout_dict,
            name: "Model".to_owned(),
            block_record: model_block,
            paper_width: 0.0,
            paper_height: 0.0,
            paper_size: String::new(),
            plot_style_sheet: String::new(),
            is_model: true,
            last_viewport: Handle::NULL,
        });
        self.layouts.push(LayoutObj {
            handle: layout_paper,
            owner: layout_dict,
            name: "Layout1".to_owned(),
            block_record: paper_block,
            paper_width: 420.0,
            paper_height: 297.0,
            paper_size: String::new(),
            plot_style_sheet: "monochrome.ctb".to_owned(),
            is_model: false,
            last_viewport: Handle::NULL,
        });
    }
}
