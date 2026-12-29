use crate::ink::flat::Ink;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TcvnLayerSpec {
    pub role: &'static str,
    pub name: &'static str,
    pub color: i16,
    pub width_hundredths_mm: i16,
}

pub const TCVN_COURSE_LAYERS: [TcvnLayerSpec; 8] = [
    TcvnLayerSpec { role: "outline", name: "Duong_dam", color: 7, width_hundredths_mm: 50 },
    TcvnLayerSpec { role: "hidden", name: "Duong_dut", color: 6, width_hundredths_mm: 25 },
    TcvnLayerSpec { role: "center", name: "Duong_tam", color: 1, width_hundredths_mm: 25 },
    TcvnLayerSpec { role: "thin", name: "Duong_manh", color: 3, width_hundredths_mm: 25 },
    TcvnLayerSpec { role: "dim", name: "Kich_thuoc", color: 3, width_hundredths_mm: 25 },
    TcvnLayerSpec { role: "hatch", name: "HATCH", color: 3, width_hundredths_mm: 25 },
    TcvnLayerSpec { role: "text", name: "Chu", color: 7, width_hundredths_mm: 25 },
    TcvnLayerSpec { role: "frame", name: "Khung_ten", color: 7, width_hundredths_mm: 70 },
];

#[must_use]
pub fn tcvn_layer_for_role(role: &str) -> Option<&'static str> {
    let key = role.trim().to_ascii_lowercase();
    if key == "cut" || key == "section" {
        return Some("Mat_cat");
    }
    TCVN_COURSE_LAYERS
        .iter()
        .find(|spec| spec.role == key)
        .map(|spec| spec.name)
}

#[cfg(test)]
#[must_use]
const fn tcvn_layer_name(ink: Ink) -> &'static str {
    match ink {
        Ink::Outline => "Duong_dam",
        Ink::Hidden => "Duong_dut",
        Ink::Center => "Duong_tam",
        Ink::Thin => "Duong_manh",
        Ink::Dim => "Kich_thuoc",
        Ink::Hatch => "HATCH",
        Ink::Text => "Chu",
        Ink::Frame => "Khung_ten",
    }
}

#[must_use]
pub(crate) const fn ink_label(ink: Ink) -> &'static str {
    match ink {
        Ink::Outline => "visible edge",
        Ink::Hidden => "hidden edge",
        Ink::Center => "axis",
        Ink::Hatch => "cut face",
        Ink::Thin => "thin line",
        Ink::Dim => "size",
        Ink::Text => "text",
        Ink::Frame => "frame",
    }
}

fn has_any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| text.contains(word))
}

#[must_use]
pub(crate) fn ink_from_linetype(linetype: &str) -> Option<Ink> {
    let lower = linetype.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "bylayer" || lower == "byblock" || lower == "continuous" {
        return None;
    }
    if has_any(&lower, &["center", "centre", "iso08"]) {
        Some(Ink::Center)
    } else if has_any(&lower, &["dash", "hidden", "iso02"]) {
        Some(Ink::Hidden)
    } else {
        None
    }
}

#[must_use]
pub(crate) fn ink_from_layer(layer: &str) -> Option<Ink> {
    let lower = layer.trim().to_ascii_lowercase();
    if has_any(&lower, &["dim", "kich_thuoc"]) {
        Some(Ink::Dim)
    } else if has_any(&lower, &["hatch", "section_fill", "mat_cat"]) {
        Some(Ink::Hatch)
    } else if has_any(&lower, &["center", "centre", "axis", "axes", "duong_tam"]) {
        Some(Ink::Center)
    } else if has_any(&lower, &["hidden", "duong_dut", "duong_khuat"]) {
        Some(Ink::Hidden)
    } else if has_any(&lower, &["frame", "khung", "border", "title", "viewport", "defpoints"]) {
        Some(Ink::Frame)
    } else if lower == "chu" || has_any(&lower, &["text", "note"]) {
        Some(Ink::Text)
    } else if has_any(&lower, &["thin", "leader", "duong_manh"]) {
        Some(Ink::Thin)
    } else if has_any(&lower, &["outline", "object", "duong_dam"]) {
        Some(Ink::Outline)
    } else {
        None
    }
}

#[must_use]
pub(crate) fn ink_from_layer_and_line(layer: &str, linetype: &str) -> Option<Ink> {
    ink_from_linetype(linetype).or_else(|| ink_from_layer(layer))
}

#[must_use]
pub fn classify_layer(layer: &str) -> &'static str {
    ink_from_layer(layer).map_or("unknown", ink_label)
}

#[cfg(test)]
mod tests {
    use super::{
        TCVN_COURSE_LAYERS, classify_layer, ink_from_layer, ink_from_layer_and_line,
        tcvn_layer_for_role, tcvn_layer_name,
    };
    use crate::codec::acadrust::ops::read_doc_bytes;
    use crate::codec::{AcadrustCodec, CadCodec};
    use crate::error::PaperError;
    use crate::ink::flat::Ink;
    use crate::ink::paper::Item;

    #[test]
    fn tcvn_course_layers_round_trip() {
        for ink in [
            Ink::Outline,
            Ink::Hidden,
            Ink::Center,
            Ink::Thin,
            Ink::Dim,
            Ink::Hatch,
            Ink::Text,
            Ink::Frame,
        ] {
            let name = tcvn_layer_name(ink);
            assert_eq!(ink_from_layer(name), Some(ink), "{name}");
        }
        for spec in TCVN_COURSE_LAYERS {
            assert_eq!(tcvn_layer_for_role(spec.role), Some(spec.name));
            assert!(ink_from_layer(spec.name).is_some(), "{}", spec.name);
        }
        assert_eq!(tcvn_layer_for_role("cut"), Some("Mat_cat"));
        assert_eq!(ink_from_layer("Mat_cat"), Some(Ink::Hatch));
        assert_eq!(ink_from_layer("Duong_khuat"), Some(Ink::Hidden));
        assert_eq!(ink_from_layer("Chuck"), None);
        assert_eq!(classify_layer("UNKNOWN_CUSTOM"), "unknown");
        assert_eq!(
            ink_from_layer_and_line("0", "ACAD_ISO02W100"),
            Some(Ink::Hidden)
        );
        assert_eq!(
            ink_from_layer_and_line("0", "ACAD_ISO08W100"),
            Some(Ink::Center)
        );
    }

    fn check(cond: bool, msg: &str) -> Result<(), PaperError> {
        if cond {
            Ok(())
        } else {
            Err(PaperError::Design(msg.to_owned()))
        }
    }

    #[test]
    fn tcvn_dxf_emits_named_coloured_layers() -> Result<(), PaperError> {
        let src = "arcl 0.1.0\n\nuse std.mcad.shape.{cylinder, tube}\nuse std.paper.sheet.{Cad}\n\npub part Flange(outer: Length = 80 mm, bore: Length = 24 mm) {\n    disc = tube(d: outer, bore: bore, length: 16 mm)\n    hole = cut(cylinder(d: 10 mm, length: 16 mm))\n    join hole on disc { across = 26 mm, count = 4 }\n    cad = Cad { sheet: \"A3\", standard: \"TCVN\", language: \"en\", views: [\"front\", \"top\"] }\n}\n";
        let read = |_: &str| Some(src.to_owned());
        let bytes = crate::model("tcvn_flange.arcl", &read)?.draw().dxf()?;
        let doc = read_doc_bytes(&bytes)?;
        for spec in TCVN_COURSE_LAYERS {
            if spec.role == "thin" {
                continue;
            }
            let layer = doc
                .layers
                .get(spec.name)
                .ok_or_else(|| PaperError::Design(format!("missing layer {}", spec.name)))?;
            check(
                layer.color == acadrust::Color::from_index(spec.color),
                spec.name,
            )?;
            check(
                layer.line_weight == acadrust::LineWeight::Value(spec.width_hundredths_mm),
                spec.name,
            )?;
        }
        check(doc.layers.get("OUTLINE").is_none(), "OUTLINE present")?;
        let drawn = doc
            .model_space_entities()
            .filter(|entity| entity.common().layer == "Duong_dam")
            .count();
        check(drawn > 0, "no Duong_dam entities")?;
        let decoded = AcadrustCodec::new().decode(&bytes)?;
        check(
            decoded
                .items
                .iter()
                .any(|item| matches!(item, Item::Stroke(s) if s.ink == Ink::Center)),
            "missing decoded Center stroke",
        )?;
        Ok(())
    }
}
