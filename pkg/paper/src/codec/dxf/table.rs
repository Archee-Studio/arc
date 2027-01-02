use crate::codec::dxf::doc::{
    CellBorder, Common, DictObj, EntityKind, Handle, TableCell, TableEntity, TableStyleObj,
    XRecordObj,
};
use crate::codec::dxf::setup::{STYLE, block, weight};
use crate::codec::dxf::{Writer, coded};
pub(crate) use crate::ink::flat::{Ink, P2};
pub(crate) use crate::ink::grid::{Grid, Slot};
pub(crate) use crate::ink::paper::{Anchor, Item, turned};

const MARGIN: f64 = 0.5;

const fn aligned(anchor: Anchor) -> i16 {
    match anchor {
        Anchor::Left => 4,
        Anchor::Middle => 5,
        Anchor::Right => 6,
    }
}

impl Writer {
    fn lined(&self, ink: Ink) -> CellBorder {
        let pen = self.look.pen(ink);
        CellBorder {
            color: pen.color,
            weight: weight(pen.width),
        }
    }

    fn styled(&mut self, text: f64) -> Handle {
        let name = format!("{STYLE} {text}");
        let shelf = self.doc.handles.tablestyle_dict;
        if let Some(found) = self.doc.dicts.get(&shelf).and_then(|d| d.get(&name)) {
            return found;
        }
        let handle = self.doc.allocate_handle();
        let outer = self.lined(Ink::Frame);
        let inner = self.lined(Ink::Dim);
        self.doc.table_styles.push(TableStyleObj {
            handle,
            owner: shelf,
            text_style: STYLE.to_owned(),
            text_height: text,
            text_color: self.look.pen(Ink::Text).color,
            margin: MARGIN,
            outer,
            inner,
            is_standard: false,
        });
        if let Some(dict) = self.doc.dicts.get_mut(&shelf) {
            dict.add_entry(name, handle);
        }
        handle
    }

    pub(crate) fn table(&mut self, grid: &Grid, (low, parts): (P2, &[Item]), owner: Option<Handle>) {
        let deep: f64 = grid.rows.iter().sum();
        self.tables += 1;
        let name = format!("*T{}", self.tables);
        let picture = block(&mut self.doc, &name);
        let size = std::mem::replace(&mut self.size, 1.0);
        for part in parts {
            let _ok = self.item(&turned(part, 0.0, P2::new(0.0, -deep)), Some(picture));
        }
        self.size = size;
        let style_handle = self.styled(grid.text);
        let mut rows: Vec<Vec<TableCell>> = vec![
            vec![
                TableCell {
                    text: String::new(),
                    alignment: 5,
                    text_height: None,
                    merged: false,
                    col_span: 1,
                    row_span: 1,
                };
                grid.columns.len()
            ];
            grid.rows.len()
        ];
        for slot in &grid.slots {
            if let Some(cell) = rows
                .get_mut(slot.row)
                .and_then(|row| row.get_mut(slot.column))
            {
                *cell = celled(slot, grid.text);
            }
            if slot.down * slot.across > 1 {
                for r in slot.row..(slot.row + slot.down).min(grid.rows.len()) {
                    for c in slot.column..(slot.column + slot.across).min(grid.columns.len()) {
                        if let Some(cell) = rows.get_mut(r).and_then(|row| row.get_mut(c)) {
                            if r == slot.row && c == slot.column {
                                cell.col_span = i32::try_from(slot.across).unwrap_or(1);
                                cell.row_span = i32::try_from(slot.down).unwrap_or(1);
                            } else {
                                cell.merged = true;
                            }
                        }
                    }
                }
            }
        }
        let xdict_handle = self.doc.allocate_handle();
        let xrecord_handle = self.doc.allocate_handle();
        let content_handle = self.doc.allocate_handle();
        let geometry_handle = self.doc.allocate_handle();
        let tbl = TableEntity {
            insert: self.v3(low.shift(0.0, deep)),
            block_name: name,
            block_handle: picture,
            style_handle,
            col_widths: grid.columns.clone(),
            row_heights: grid.rows.clone(),
            rows,
            xrecord_handle,
            content_handle,
            geometry_handle,
        };
        let common = Common {
            xdictionary: Some(xdict_handle),
            ..Common::default()
        };
        let ent_handle = self.put_common(common, EntityKind::Table(Box::new(tbl)), Ink::Dim, owner);
        let mut dict = DictObj {
            handle: xdict_handle,
            owner: ent_handle,
            hard_owner: true,
            reactor: None,
            entries: Vec::new(),
        };
        dict.add_entry("ACAD_XREC_ROUNDTRIP".to_owned(), xrecord_handle);
        self.doc.dicts.insert(xdict_handle, dict);
        let xr_pairs = vec![
            (102, "ACAD_ROUNDTRIP_2008_TABLE_ENTITY".to_owned()),
            (360, format!("{:X}", content_handle.value())),
            (70, "2".to_owned()),
            (90, "1".to_owned()),
            (10, "0.0".to_owned()),
            (20, "0.0".to_owned()),
            (30, "0.0".to_owned()),
            (90, "0".to_owned()),
            (90, "7".to_owned()),
            (361, format!("{:X}", geometry_handle.value())),
        ];
        self.doc.xrecords.push(XRecordObj {
            handle: xrecord_handle,
            owner: xdict_handle,
            pairs: xr_pairs,
        });
    }
}

fn celled(slot: &Slot, usual: f64) -> TableCell {
    let text = slot.text.replace("\r\n", "\\P").replace(['\r', '\n'], "\\P");
    let text_height = ((slot.height - usual).abs() > 1e-6).then_some(slot.height);
    TableCell {
        text: coded(&text),
        alignment: aligned(slot.anchor),
        text_height,
        merged: false,
        col_span: 1,
        row_span: 1,
    }
}
