use acadrust::entities::table::{CellRange, CellStyle, CellStylePropertyFlags, Table, TableCell};
use acadrust::objects::{CellAlignment, ObjectType, RowCellStyle, TableCellBorder, TableStyle};
use acadrust::{Color, EntityType, Handle};

pub(crate) use crate::ink::flat::{Ink, P2};
pub(crate) use crate::ink::grid::{Grid, Slot};
pub(crate) use crate::ink::paper::{Anchor, Item, turned};
use crate::write::outfile::setup::{STYLE, block, weight};
use crate::write::outfile::{Made, Writer, coded};

const MARGIN: f64 = 0.5;
const DATA: i32 = 3;
const SHELF: &str = "ACAD_TABLESTYLE";

const fn aligned(anchor: Anchor) -> i32 {
    match anchor {
        Anchor::Left => 4,
        Anchor::Middle => 5,
        Anchor::Right => 6,
    }
}

impl Writer {
    fn lined(&self, ink: Ink) -> TableCellBorder {
        let pen = self.look.pen(ink);
        TableCellBorder::with_style(Color::from_index(pen.color), weight(pen.width))
    }

    fn styled(&mut self, text: f64) -> Made<Handle> {
        let name = format!("{STYLE} {text}");
        let shelf = self.doc.named_objects_dictionary();
        let shelf = shelf.and_then(|names| names.get(SHELF));
        let shelf = shelf.ok_or("the drawing has no shelf for table styles")?;
        if let Some(ObjectType::Dictionary(names)) = self.doc.objects.get(&shelf)
            && let Some(found) = names.get(&name)
        {
            return Ok(found);
        }
        let handle = self.doc.allocate_handle();
        let mut style = TableStyle::new(&name);
        style.handle = handle;
        style.owner_handle = shelf;
        style.set_margins(MARGIN);
        style.set_title_visible(false);
        style.set_header_visible(false);
        let (outer, inner) = (self.lined(Ink::Frame), self.lined(Ink::Dim));
        let row = RowCellStyle {
            text_style_name: STYLE.to_owned(),
            text_height: text,
            alignment: CellAlignment::MiddleCenter,
            text_color: Color::from_index(self.look.pen(Ink::Text).color),
            left_border: outer.clone(),
            right_border: outer.clone(),
            top_border: outer.clone(),
            bottom_border: outer,
            horizontal_inside_border: inner.clone(),
            vertical_inside_border: inner,
            ..RowCellStyle::new()
        };
        style.title_row_style = row.clone();
        style.header_row_style = row.clone();
        style.data_row_style = row;
        self.doc
            .objects
            .insert(handle, ObjectType::TableStyle(style));
        if let Some(ObjectType::Dictionary(names)) = self.doc.objects.get_mut(&shelf) {
            names.add_entry(name, handle);
        }
        Ok(handle)
    }

    pub(crate) fn table(
        &mut self,
        grid: &Grid,
        (low, parts): (P2, &[Item]),
        owner: Option<Handle>,
    ) -> Made<()> {
        let deep: f64 = grid.rows.iter().sum();
        self.tables += 1;
        let name = format!("*T{}", self.tables);
        let picture = block(&mut self.doc, &name)?;
        let size = std::mem::replace(&mut self.size, 1.0);
        for part in parts {
            self.item(&turned(part, 0.0, P2::new(0.0, -deep)), Some(picture))?;
        }
        self.size = size;
        let mut made = Table::new(
            self.v3(low.shift(0.0, deep)),
            grid.rows.len(),
            grid.columns.len(),
        );
        made.table_style_handle = Some(self.styled(grid.text)?);
        made.block_record_handle = Some(picture);
        made.block_name = name;
        for (column, width) in made.columns.iter_mut().zip(&grid.columns) {
            column.width = *width;
        }
        for (row, height) in made.rows.iter_mut().zip(&grid.rows) {
            row.height = *height;
            row.style_id = DATA;
        }
        for slot in &grid.slots {
            let cell = made.rows.get_mut(slot.row);
            if let Some(cell) = cell.and_then(|row| row.cells.get_mut(slot.column)) {
                *cell = celled(slot, grid.text);
            }
            if slot.down * slot.across > 1 {
                made.merge_cells(CellRange::new(
                    slot.row,
                    slot.column,
                    slot.row + slot.down - 1,
                    slot.column + slot.across - 1,
                ));
            }
        }
        self.put(EntityType::Table(Box::new(made)), Ink::Dim, owner)
            .map(|_| ())
    }
}

fn celled(slot: &Slot, usual: f64) -> TableCell {
    let text = slot.text.replace("\r\n", "\\P").replace(['\r', '\n'], "\\P");
    let mut cell = TableCell::text(&coded(&text));
    let mut style = CellStyle::new();
    style.alignment = aligned(slot.anchor);
    style.property_flags = CellStylePropertyFlags::ALIGNMENT;
    if (slot.height - usual).abs() > 1e-6 {
        style.text_height = slot.height;
        style.property_flags |= CellStylePropertyFlags::TEXT_HEIGHT;
    }
    cell.style = Some(style);
    cell
}
