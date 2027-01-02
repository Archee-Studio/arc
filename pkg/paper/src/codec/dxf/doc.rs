use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Handle(pub(crate) u64);

impl Handle {
    pub(crate) const NULL: Self = Self(0);

    pub(crate) const fn is_null(self) -> bool {
        self.0 == 0
    }

    pub(crate) const fn value(self) -> u64 {
        self.0
    }
}

impl std::fmt::Display for Handle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "0x{:X}", self.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Vec2 {
    pub(crate) x: f64,
    pub(crate) y: f64,
}

impl Vec2 {
    pub(crate) const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Vec3 {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) z: f64,
}

impl Vec3 {
    pub(crate) const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub(crate) const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Common {
    pub(crate) handle: Handle,
    pub(crate) owner: Handle,
    pub(crate) paper_space: bool,
    pub(crate) layer: String,
    pub(crate) linetype: Option<String>,
    pub(crate) linetype_scale: f64,
    pub(crate) line_weight: Option<i16>,
    pub(crate) color: Option<u8>,
    pub(crate) reactors: Vec<Handle>,
    pub(crate) xdictionary: Option<Handle>,
    pub(crate) xdata: Vec<(String, Vec<(i32, String)>)>,
}

impl Default for Common {
    fn default() -> Self {
        Self {
            handle: Handle::NULL,
            owner: Handle::NULL,
            paper_space: false,
            layer: "0".to_owned(),
            linetype: None,
            linetype_scale: 1.0,
            line_weight: None,
            color: None,
            reactors: Vec::new(),
            xdictionary: None,
            xdata: Vec::new(),
        }
    }
}

impl Common {
    pub(crate) fn upsert_xdata_string(&mut self, app: &str, value: String) {
        if let Some((_, entries)) = self.xdata.iter_mut().find(|(name, _)| name == app) {
            entries.clear();
            entries.push((1000, value));
        } else {
            self.xdata.push((app.to_owned(), vec![(1000, value)]));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextAlign {
    Left,
    Center,
    Right,
}

impl TextAlign {
    pub(crate) const fn code(self) -> i16 {
        match self {
            Self::Left => 0,
            Self::Center => 1,
            Self::Right => 2,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct LwVertex {
    pub(crate) p: Vec2,
    pub(crate) bulge: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct HatchLine {
    pub(crate) angle_rad: f64,
    pub(crate) base: Vec2,
    pub(crate) offset: Vec2,
}

#[derive(Clone, Debug)]
pub(crate) struct HatchPath {
    pub(crate) vertices: Vec<LwVertex>,
    pub(crate) boundary_handles: Vec<Handle>,
}

#[derive(Clone, Debug)]
pub(crate) struct HatchEntity {
    pub(crate) solid: bool,
    pub(crate) pattern_name: String,
    pub(crate) pattern_angle_rad: f64,
    pub(crate) pattern_scale: f64,
    pub(crate) double: bool,
    pub(crate) lines: Vec<HatchLine>,
    pub(crate) paths: Vec<HatchPath>,
    pub(crate) associative: bool,
    pub(crate) pixel_size: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct DimBase {
    pub(crate) block_name: String,
    pub(crate) def_pt: Vec3,
    pub(crate) text_mid: Vec3,
    pub(crate) user_text: String,
    pub(crate) style_name: String,
    pub(crate) actual: f64,
}

#[derive(Clone, Debug)]
pub(crate) enum DimKind {
    Linear {
        ext1: Vec3,
        ext2: Vec3,
        rotation_rad: f64,
    },
    Angular3Pt {
        vertex: Vec3,
        ext1: Vec3,
        ext2: Vec3,
    },
    Arc {
        center: Vec3,
        ext1: Vec3,
        ext2: Vec3,
        start_param: f64,
        end_param: f64,
    },
    Radius {
        chord_pt: Vec3,
    },
    Diameter {
        chord_pt: Vec3,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct AttDef {
    pub(crate) tag: String,
    pub(crate) prompt: String,
    pub(crate) value: String,
    pub(crate) insert: Vec3,
    pub(crate) align: Vec3,
    pub(crate) halign: TextAlign,
    pub(crate) height: f64,
    pub(crate) rotation_rad: f64,
    pub(crate) oblique_rad: f64,
    pub(crate) style: String,
}

#[derive(Clone, Debug)]
pub(crate) struct Attrib {
    pub(crate) common: Common,
    pub(crate) tag: String,
    pub(crate) value: String,
    pub(crate) insert: Vec3,
    pub(crate) align: Vec3,
    pub(crate) halign: TextAlign,
    pub(crate) height: f64,
    pub(crate) rotation_rad: f64,
    pub(crate) oblique_rad: f64,
    pub(crate) style: String,
}

#[derive(Clone, Debug)]
pub(crate) struct TableCell {
    pub(crate) text: String,
    pub(crate) alignment: i16,
    pub(crate) text_height: Option<f64>,
    pub(crate) merged: bool,
    pub(crate) col_span: i32,
    pub(crate) row_span: i32,
}

#[derive(Clone, Debug)]
pub(crate) struct TableEntity {
    pub(crate) insert: Vec3,
    pub(crate) block_name: String,
    pub(crate) block_handle: Handle,
    pub(crate) style_handle: Handle,
    pub(crate) col_widths: Vec<f64>,
    pub(crate) row_heights: Vec<f64>,
    pub(crate) rows: Vec<Vec<TableCell>>,
    pub(crate) xrecord_handle: Handle,
    pub(crate) content_handle: Handle,
    pub(crate) geometry_handle: Handle,
}

#[derive(Clone, Debug)]
pub(crate) struct ViewportEntity {
    pub(crate) id: i16,
    pub(crate) center: Vec3,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) view_center: Vec3,
    pub(crate) view_height: f64,
    pub(crate) status_flags: i32,
}

#[derive(Clone, Debug)]
pub(crate) enum EntityKind {
    Line {
        start: Vec3,
        end: Vec3,
    },
    Circle {
        center: Vec3,
        radius: f64,
    },
    Arc {
        center: Vec3,
        radius: f64,
        start_rad: f64,
        end_rad: f64,
    },
    Ellipse {
        center: Vec3,
        major: Vec3,
        ratio: f64,
        start_param: f64,
        end_param: f64,
    },
    LwPolyline {
        vertices: Vec<LwVertex>,
        closed: bool,
        constant_width: f64,
    },
    Text {
        value: String,
        insert: Vec3,
        align: Option<Vec3>,
        halign: TextAlign,
        height: f64,
        rotation_rad: f64,
        oblique_rad: f64,
        style: String,
    },
    Solid {
        a: Vec3,
        b: Vec3,
        c: Vec3,
    },
    Leader {
        vertices: Vec<Vec3>,
        dimstyle: String,
        text_height: f64,
        arrow_enabled: bool,
        creation_type: i16,
        annotation: Handle,
    },
    Dimension {
        base: DimBase,
        kind: DimKind,
    },
    Hatch(Box<HatchEntity>),
    AttDef(AttDef),
    Insert {
        block_name: String,
        insert: Vec3,
        scale: f64,
        rotation_rad: f64,
        attribs: Vec<Attrib>,
        seqend_handle: Handle,
    },
    Tolerance {
        insert: Vec3,
        text: String,
        x_dir: Vec3,
        dimstyle: String,
        text_height: f64,
    },
    Table(Box<TableEntity>),
    Viewport(Box<ViewportEntity>),
}

#[derive(Clone, Debug)]
pub(crate) struct Entity {
    pub(crate) common: Common,
    pub(crate) kind: EntityKind,
}

#[derive(Clone, Debug)]
pub(crate) struct LineType {
    pub(crate) handle: Handle,
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) elements: Vec<f64>,
    pub(crate) pattern_length: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Layer {
    pub(crate) handle: Handle,
    pub(crate) name: String,
    pub(crate) color: i16,
    pub(crate) line_weight: i16,
    pub(crate) linetype: String,
}

#[derive(Clone, Debug)]
pub(crate) struct TextStyle {
    pub(crate) handle: Handle,
    pub(crate) name: String,
    pub(crate) font_file: String,
    pub(crate) truetype: Option<String>,
    pub(crate) oblique_rad: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct DimStyle {
    pub(crate) handle: Handle,
    pub(crate) name: String,
    pub(crate) dimtxt: f64,
    pub(crate) dimasz: f64,
    pub(crate) dimexe: f64,
    pub(crate) dimexo: f64,
    pub(crate) dimgap: f64,
    pub(crate) dimdli: f64,
    pub(crate) dimtad: i16,
    pub(crate) dimtih: bool,
    pub(crate) dimtoh: bool,
    pub(crate) dimtfill: i16,
    pub(crate) dimscale: f64,
    pub(crate) dimlfac: f64,
    pub(crate) dimdec: i16,
    pub(crate) dimzin: i16,
    pub(crate) dimldrblk: Handle,
    pub(crate) dimdsep: i16,
    pub(crate) dimtxsty: Handle,
}

#[derive(Clone, Debug)]
pub(crate) struct BlockRecord {
    pub(crate) handle: Handle,
    pub(crate) begin_handle: Handle,
    pub(crate) end_handle: Handle,
    pub(crate) name: String,
    pub(crate) layout_handle: Handle,
    pub(crate) units: i16,
    pub(crate) paper_space: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct GroupObj {
    pub(crate) handle: Handle,
    pub(crate) owner: Handle,
    pub(crate) description: String,
    pub(crate) entities: Vec<Handle>,
}

#[derive(Clone, Debug)]
pub(crate) struct LayoutObj {
    pub(crate) handle: Handle,
    pub(crate) owner: Handle,
    pub(crate) name: String,
    pub(crate) block_record: Handle,
    pub(crate) paper_width: f64,
    pub(crate) paper_height: f64,
    pub(crate) paper_size: String,
    pub(crate) plot_style_sheet: String,
    pub(crate) is_model: bool,
    pub(crate) last_viewport: Handle,
}

#[derive(Clone, Debug)]
pub(crate) struct CellBorder {
    pub(crate) color: i16,
    pub(crate) weight: i16,
}

#[derive(Clone, Debug)]
pub(crate) struct TableStyleObj {
    pub(crate) handle: Handle,
    pub(crate) owner: Handle,
    pub(crate) text_style: String,
    pub(crate) text_height: f64,
    pub(crate) text_color: i16,
    pub(crate) margin: f64,
    pub(crate) outer: CellBorder,
    pub(crate) inner: CellBorder,
    pub(crate) is_standard: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct DimAssocRef {
    pub(crate) osnap_type: u8,
    pub(crate) xref: Handle,
    pub(crate) osnap_distance: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct DimAssocObj {
    pub(crate) handle: Handle,
    pub(crate) owner: Handle,
    pub(crate) reactor: Handle,
    pub(crate) dimension: Handle,
    pub(crate) associativity: i32,
    pub(crate) refs: [Vec<DimAssocRef>; 2],
}

#[derive(Clone, Debug)]
pub(crate) struct DictObj {
    pub(crate) handle: Handle,
    pub(crate) owner: Handle,
    pub(crate) hard_owner: bool,
    pub(crate) reactor: Option<Handle>,
    pub(crate) entries: Vec<(String, Handle)>,
}

impl DictObj {
    pub(crate) fn add_entry(&mut self, key: String, value: Handle) {
        self.entries.push((key, value));
    }

    pub(crate) fn get(&self, key: &str) -> Option<Handle> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| *v)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct XRecordObj {
    pub(crate) handle: Handle,
    pub(crate) owner: Handle,
    pub(crate) pairs: Vec<(i32, String)>,
}

#[derive(Clone, Debug)]
pub(crate) struct Header {
    pub(crate) model_ext_min: Vec3,
    pub(crate) model_ext_max: Vec3,
    pub(crate) model_lim_max: Vec2,
    pub(crate) paper_ext_min: Vec3,
    pub(crate) paper_ext_max: Vec3,
    pub(crate) paper_lim_max: Vec2,
    pub(crate) ltscale: f64,
    pub(crate) psltscale: bool,
    pub(crate) insunits: i16,
    pub(crate) measurement: i16,
    pub(crate) dimassoc: i16,
}

pub(crate) struct Handles {
    pub(crate) block_control: Handle,
    pub(crate) layer_control: Handle,
    pub(crate) style_control: Handle,
    pub(crate) ltype_control: Handle,
    pub(crate) view_control: Handle,
    pub(crate) ucs_control: Handle,
    pub(crate) vport_control: Handle,
    pub(crate) appid_control: Handle,
    pub(crate) dimstyle_control: Handle,
    pub(crate) nod: Handle,
    pub(crate) model_block: Handle,
    pub(crate) paper_block: Handle,
    pub(crate) group_dict: Handle,
    pub(crate) mlinestyle_dict: Handle,
    pub(crate) layout_dict: Handle,
    pub(crate) plotsettings_dict: Handle,
    pub(crate) plotstyle_dict: Handle,
    pub(crate) material_dict: Handle,
    pub(crate) color_dict: Handle,
    pub(crate) visualstyle_dict: Handle,
    pub(crate) mleaderstyle_dict: Handle,
    pub(crate) tablestyle_dict: Handle,
    pub(crate) vardict: Handle,
    pub(crate) mlinestyle_std: Handle,
    pub(crate) mleaderstyle_std: Handle,
    pub(crate) tablestyle_std: Handle,
    pub(crate) layout_model: Handle,
    pub(crate) layout_paper: Handle,
    pub(crate) placeholder_normal: Handle,
    pub(crate) vport_active: Handle,
    pub(crate) ltype_byblock: Handle,
    pub(crate) ltype_bylayer: Handle,
    pub(crate) ltype_cont: Handle,
    pub(crate) layer_0: Handle,
    pub(crate) style_std: Handle,
    pub(crate) dimstyle_std: Handle,
    pub(crate) appid_acad: Handle,
}

pub(crate) struct Doc {
    pub(super) next_handle: u64,
    pub(crate) handles: Handles,
    pub(crate) header: Header,
    pub(crate) vport_center: Vec2,
    pub(crate) vport_height: f64,
    pub(crate) line_types: Vec<LineType>,
    pub(crate) layers: Vec<Layer>,
    pub(crate) text_styles: Vec<TextStyle>,
    pub(crate) dim_styles: Vec<DimStyle>,
    pub(crate) app_ids: Vec<(Handle, String)>,
    pub(crate) blocks: Vec<BlockRecord>,
    pub(crate) entities: Vec<Entity>,
    pub(super) entity_index: BTreeMap<Handle, usize>,
    pub(crate) dicts: BTreeMap<Handle, DictObj>,
    pub(crate) groups: Vec<GroupObj>,
    pub(crate) layouts: Vec<LayoutObj>,
    pub(crate) table_styles: Vec<TableStyleObj>,
    pub(crate) dim_assocs: Vec<DimAssocObj>,
    pub(crate) xrecords: Vec<XRecordObj>,
}

impl Doc {
    pub(crate) fn allocate_handle(&mut self) -> Handle {
        let h = Handle(self.next_handle);
        self.next_handle += 1;
        h
    }

    pub(crate) fn handseed(&self) -> Handle {
        Handle(self.next_handle)
    }

    pub(crate) fn has_layer(&self, name: &str) -> bool {
        self.layers.iter().any(|l| l.name.eq_ignore_ascii_case(name))
    }

    pub(crate) fn has_line_type(&self, name: &str) -> bool {
        self.line_types
            .iter()
            .any(|l| l.name.eq_ignore_ascii_case(name))
    }

    pub(crate) fn has_app_id(&self, name: &str) -> bool {
        self.app_ids
            .iter()
            .any(|(_, n)| n.eq_ignore_ascii_case(name))
    }

    pub(crate) fn add_entity(&mut self, mut common: Common, kind: EntityKind) -> Handle {
        let handle = self.allocate_handle();
        if common.owner.is_null() {
            common.owner = self.handles.model_block;
        }
        common.paper_space = common.owner == self.handles.paper_block;
        common.handle = handle;
        let idx = self.entities.len();
        self.entities.push(Entity { common, kind });
        self.entity_index.insert(handle, idx);
        handle
    }

    pub(crate) fn get_entity_mut(&mut self, handle: Handle) -> Option<&mut Entity> {
        let idx = *self.entity_index.get(&handle)?;
        self.entities.get_mut(idx)
    }
}
