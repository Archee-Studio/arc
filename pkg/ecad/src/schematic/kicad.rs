use std::collections::BTreeMap;
use std::fmt::Write as _;

use arc_sys_fs::Fs;

use crate::error::EcadError;
use crate::schematic::{PinDirection, Schematic, Symbol};

fn escape_sexp(input: &str) -> String {
    input.replace('\\', "\\\\").replace('"', "\\\"")
}

fn deterministic_uuid(tag: &str) -> String {
    let hash = blake3::hash(tag.as_bytes());
    let b = hash.as_bytes();
    let get = |i: usize| b.get(i).copied().unwrap_or(0);
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-4{:01x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        get(0),
        get(1),
        get(2),
        get(3),
        get(4),
        get(5),
        get(6) & 0x0f,
        get(7),
        (get(8) & 0x3f) | 0x80,
        get(9),
        get(10),
        get(11),
        get(12),
        get(13),
        get(14),
        get(15)
    )
}

fn sheet_pin_shape(dir: PinDirection) -> &'static str {
    match dir {
        PinDirection::Input | PinDirection::PowerIn => "input",
        PinDirection::Output | PinDirection::PowerOut => "output",
        PinDirection::Bidirectional | PinDirection::Passive => "bidirectional",
    }
}

fn emit_lib_symbols(out: &mut String, sch: &Schematic) {
    let mut lib_map: BTreeMap<&str, &Symbol> = BTreeMap::new();
    for sym in &sch.symbols {
        let _ins = lib_map.entry(sym.lib_id.as_str()).or_insert(sym);
    }
    let _w0 = writeln!(out, "  (lib_symbols");
    for (lib_id, sym) in lib_map {
        let esc_id = escape_sexp(lib_id);
        let _ws0 = writeln!(out, "    (symbol \"{esc_id}\" (in_bom yes) (on_board yes)");
        let _wu = writeln!(out, "      (symbol \"{esc_id}_1_1\"");
        for pin in &sym.pins {
            let _wp = writeln!(
                out,
                "        (pin {} line (at {:.3} {:.3} {:.1}) (length 2.54) (name \"{}\" (effects (font (size 1.27 1.27)))) (number \"{}\" (effects (font (size 1.27 1.27)))))",
                pin.direction.as_kicad_str(),
                pin.offset.x_mm,
                pin.offset.y_mm,
                pin.rotation_deg,
                escape_sexp(&pin.name),
                escape_sexp(&pin.number)
            );
        }
        let _wu1 = writeln!(out, "      )");
        let _ws1 = writeln!(out, "    )");
    }
    let _w1 = writeln!(out, "  )");
}

pub fn emit_kicad_sch(sch: &Schematic) -> Result<String, EcadError> {
    if sch.title.trim().is_empty() {
        return Err(EcadError::SchematicValidation {
            reason: "schematic title must not be empty".to_owned(),
        });
    }
    let mut out = String::new();
    let root_uuid = deterministic_uuid(&format!("root:{}", sch.title));
    let _w0 = writeln!(
        out,
        "(kicad_sch (version 20231120) (generator \"arc-ecad\") (generator_version \"{}\")",
        escape_sexp(&sch.version)
    );
    let _wu = writeln!(out, "  (uuid \"{root_uuid}\")");
    let _wp = writeln!(out, "  (paper \"A3\")");
    let _wt = writeln!(
        out,
        "  (title_block (title \"{}\"))",
        escape_sexp(&sch.title)
    );

    emit_lib_symbols(&mut out, sch);

    for (idx, wire) in sch.wires.iter().enumerate() {
        let uuid = deterministic_uuid(&format!(
            "wire:{idx}:{:.3}:{:.3}:{:.3}:{:.3}",
            wire.start.x_mm, wire.start.y_mm, wire.end.x_mm, wire.end.y_mm
        ));
        let _ww = writeln!(
            out,
            "  (wire (pts (xy {:.3} {:.3}) (xy {:.3} {:.3})) (stroke (width 0) (type default)) (uuid \"{uuid}\"))",
            wire.start.x_mm, wire.start.y_mm, wire.end.x_mm, wire.end.y_mm
        );
    }

    for (idx, label) in sch.net_labels.iter().enumerate() {
        let uuid = deterministic_uuid(&format!("label:{idx}:{}", label.name));
        let esc = escape_sexp(&label.name);
        if label.is_global {
            let _wl = writeln!(
                out,
                "  (global_label \"{esc}\" (shape bidirectional) (at {:.3} {:.3} 0) (effects (font (size 1.27 1.27))) (uuid \"{uuid}\"))",
                label.position.x_mm, label.position.y_mm
            );
        } else {
            let _wl = writeln!(
                out,
                "  (label \"{esc}\" (at {:.3} {:.3} 0) (effects (font (size 1.27 1.27))) (uuid \"{uuid}\"))",
                label.position.x_mm, label.position.y_mm
            );
        }
    }

    let mut symbols: Vec<&Symbol> = sch.symbols.iter().collect();
    symbols.sort_by(|a, b| a.ref_des.cmp(&b.ref_des));
    for sym in symbols {
        let sym_uuid = deterministic_uuid(&format!("sym:{}:{}", sym.sheet_path, sym.ref_des));
        let _ws0 = writeln!(
            out,
            "  (symbol (lib_id \"{}\") (at {:.3} {:.3} {:.1}) (unit 1) (in_bom yes) (on_board yes) (uuid \"{sym_uuid}\")",
            escape_sexp(&sym.lib_id),
            sym.position.x_mm,
            sym.position.y_mm,
            sym.rotation_deg
        );
        let _wr = writeln!(
            out,
            "    (property \"Reference\" \"{}\" (at {:.3} {:.3} 0))",
            escape_sexp(&sym.ref_des),
            sym.position.x_mm,
            sym.position.y_mm - 2.54
        );
        let _wv = writeln!(
            out,
            "    (property \"Value\" \"{}\" (at {:.3} {:.3} 0))",
            escape_sexp(&sym.value),
            sym.position.x_mm,
            sym.position.y_mm + 2.54
        );
        let _wf = writeln!(
            out,
            "    (property \"Footprint\" \"{}\" (at {:.3} {:.3} 0) (effects (font (size 1.27 1.27)) hide))",
            escape_sexp(&sym.footprint),
            sym.position.x_mm,
            sym.position.y_mm + 5.08
        );
        for pin in &sym.pins {
            let pin_uuid = deterministic_uuid(&format!("pin:{}:{}", sym.ref_des, pin.number));
            let _wpin = writeln!(
                out,
                "    (pin \"{}\" (uuid \"{pin_uuid}\"))",
                escape_sexp(&pin.number)
            );
            if pin.no_connect {
                let wpos = sym.pin_world_pos(pin);
                let nc_uuid = deterministic_uuid(&format!("nc:{}:{}", sym.ref_des, pin.number));
                let _wnc = writeln!(
                    out,
                    "    (no_connect (at {:.3} {:.3}) (uuid \"{nc_uuid}\"))",
                    wpos.x_mm, wpos.y_mm
                );
            }
        }
        let _ws1 = writeln!(out, "  )");
    }

    for (idx, rail) in sch.power_rails.iter().enumerate() {
        let pwr_uuid = deterministic_uuid(&format!("pwr:{idx}:{}", rail.name));
        let esc = escape_sexp(&rail.name);
        let _wpwr = writeln!(
            out,
            "  (symbol (lib_id \"power:{esc}\") (at {:.3} {:.3} 0) (unit 1) (in_bom no) (on_board no) (uuid \"{pwr_uuid}\") (property \"Reference\" \"#PWR{:03}\") (property \"Value\" \"{esc}\"))",
            rail.position.x_mm,
            rail.position.y_mm,
            idx.saturating_add(1)
        );
    }

    for sheet in &sch.sheets {
        let uuid = deterministic_uuid(&format!("sheet:{}:{}", sheet.parent_path, sheet.name));
        let _wh0 = writeln!(
            out,
            "  (sheet (at {:.3} {:.3}) (size {:.3} {:.3}) (uuid \"{uuid}\")",
            sheet.position.x_mm, sheet.position.y_mm, sheet.width_mm, sheet.height_mm
        );
        let _whn = writeln!(
            out,
            "    (property \"Sheetname\" \"{}\")",
            escape_sexp(&sheet.name)
        );
        let _whf = writeln!(
            out,
            "    (property \"Sheetfile\" \"{}\")",
            escape_sexp(&sheet.filename)
        );
        for spin in &sheet.sheet_pins {
            let sp_uuid = deterministic_uuid(&format!("sheetpin:{}:{}", sheet.name, spin.name));
            let _wsp = writeln!(
                out,
                "    (pin \"{}\" {} (at {:.3} {:.3} 0) (uuid \"{sp_uuid}\"))",
                escape_sexp(&spin.name),
                sheet_pin_shape(spin.direction),
                spin.position.x_mm,
                spin.position.y_mm
            );
        }
        let _wh1 = writeln!(out, "  )");
    }

    let _wend = writeln!(out, ")");
    Ok(out)
}

pub fn write_kicad_sch(
    fs: &mut impl Fs,
    path: &str,
    sch: &Schematic,
) -> Result<[u8; 32], EcadError> {
    let text = emit_kicad_sch(sch)?;
    let bytes = text.as_bytes();
    let digest = *blake3::hash(bytes).as_bytes();
    fs.write_atomic(path, bytes)?;
    Ok(digest)
}
