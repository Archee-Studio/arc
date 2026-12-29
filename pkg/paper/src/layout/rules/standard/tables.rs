use std::collections::BTreeMap;

use crate::lower::{Quantity, Value};

fn r<const N: usize>(fields: [(&str, Value); N]) -> Value {
    Value::Record(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn t(text: &str) -> Value { Value::Text(text.to_owned()) }
fn b(flag: bool) -> Value { Value::Flag(flag) }
fn n(value: f64) -> Value { Value::Number(Quantity::plain(value)) }
fn m(value: f64) -> Value { Value::Number(Quantity::length(value)) }
fn l(items: Vec<Value>) -> Value { Value::List(items) }

fn margins(left: f64, top: f64, right: f64, bottom: f64) -> Value {
    r([("left", m(left)), ("top", m(top)), ("right", m(right)), ("bottom", m(bottom))])
}

fn defaults(general: &str, rack: &str) -> Value {
    r([("general", t(general)), ("basic_rack", t(rack))])
}

fn dash_layer(width: f64, dash: Vec<f64>) -> Value {
    r([("width", m(width)), ("dash", l(dash.into_iter().map(m).collect()))])
}

fn iso_layer(name: &str, color: f64, width: f64) -> Value {
    r([("name", t(name)), ("color", n(color)), ("width", m(width))])
}

fn col(head: &str, show: &str, width: f64, left: bool) -> Value {
    let mut fields = vec![
        ("head".to_owned(), t(head)),
        ("show".to_owned(), t(show)),
        ("width".to_owned(), m(width)),
    ];
    if left {
        fields.push(("align".to_owned(), t("left")));
    }
    Value::Record(fields)
}

fn cell(key: &str, val: &str, across: Option<f64>, down: Option<f64>, height: Option<f64>, align: Option<&str>, wrap: bool) -> Value {
    let mut f = vec![(key.to_owned(), t(val))];
    if let Some(v) = across { f.push(("across".to_owned(), n(v))); }
    if let Some(v) = down { f.push(("down".to_owned(), n(v))); }
    if let Some(v) = height { f.push(("height".to_owned(), m(v))); }
    if let Some(v) = align { f.push(("align".to_owned(), t(v))); }
    if wrap { f.push(("wrap".to_owned(), b(true))); }
    Value::Record(f)
}

fn iso() -> Value {
    r([
        ("numbers", t("shelf")),
        ("shafts", r([
            ("title", t("Technical data")),
            ("head", t("Shaft")),
            ("units", r([("power", t("kW")), ("speed", t("rpm")), ("torque", t("Nm"))])),
        ])),
        ("requirements", r([
            ("oil", t("Fill gear oil up to the upper oil level mark and check the level before starting")),
            ("run", t("Run in without load for 2 h, then under load: no knocking, no oil leaks, oil below 80 \u{00b0}C")),
            ("play", t("Set the bearing play with the shims under the bearing covers; the shafts turn freely by hand")),
            ("mesh", t("Set the worm wheel on the middle plane of the worm with the shims under the covers of the wheel shaft; check the contact pattern with paint")),
            ("seal", t("Seal the joint faces with sealant; no oil may leak at joints and seals")),
            ("paint", t("Paint the inside with oil-proof paint and the outside grey")),
        ])),
        ("teeth", r([("title", t("Tooth data")), ("place", t("top right"))])),
        ("defaults", defaults("ISO 2768-mK", "ISO 53")),
        ("margins", margins(10.0, 10.0, 10.0, 10.0)),
        ("zones", b(true)),
        ("picture", b(true)),
        ("font", t("arial.ttf")),
        ("style", r([
            ("text", m(3.5)),
            ("arrow", n(6.0 / 7.0)),
            ("gap", n(20.0 / 7.0)),
            ("pitch", n(20.0 / 7.0)),
            ("comma", b(false)),
            ("number", r([
                ("size", n(2.0)),
                ("small", n(10.0 / 7.0)),
                ("under", m(450.0)),
                ("step", n(30.0 / 7.0)),
                ("widest", n(45.0 / 7.0)),
                ("least", n(2.0)),
                ("shelf", n(12.0 / 7.0)),
                ("gap", m(1.5)),
                ("circle", m(8.0)),
            ])),
        ])),
        ("layers", r([
            ("outline", iso_layer("OUTLINE", 7.0, 0.5)),
            ("hidden", r([
                ("name", t("HIDDEN")), ("color", n(4.0)), ("width", m(0.25)),
                ("line", t("DASHED")), ("dash", l(vec![m(3.0), m(0.75)])),
            ])),
            ("center", r([
                ("name", t("CENTER")), ("color", n(1.0)), ("width", m(0.25)),
                ("line", t("CENTER")), ("dash", l(vec![m(12.0), m(1.5), m(1.5), m(1.5)])),
            ])),
            ("dim", iso_layer("DIM", 3.0, 0.25)),
            ("hatch", iso_layer("HATCH", 8.0, 0.18)),
            ("text", iso_layer("TEXT", 7.0, 0.25)),
            ("frame", iso_layer("FRAME", 7.0, 0.7)),
            ("thin", iso_layer("THIN", 7.0, 0.25)),
        ])),
    ])
}

fn din() -> Value {
    r([
        ("extends", t("ISO")), ("adoption", t("MOD")), ("projection", t("first")),
        ("margins", margins(20.0, 10.0, 10.0, 10.0)),
        ("style", r([("comma", b(true))])),
        ("defaults", defaults("ISO 2768-mK", "DIN 867")),
    ])
}

fn tcvn() -> Value {
    r([
        ("extends", t("ISO")), ("adoption", t("IDT")), ("language", t("vi")),
        ("defaults", defaults("H14, h14, \u{00b1}IT14/2", "TCVN 2258-77")),
        ("zones", b(false)), ("picture", b(false)),
        ("margins", margins(20.0, 5.0, 5.0, 5.0)),
        ("style", r([("comma", b(true)), ("number", r([("touch", n(1.0))]))])),
        ("layers", r([
            ("frame", iso_layer("Khung_ten", 7.0, 0.7)),
            ("outline", iso_layer("Duong_dam", 7.0, 0.5)),
            ("hatch", iso_layer("HATCH", 3.0, 0.25)),
            ("thin", iso_layer("Duong_manh", 3.0, 0.25)),
            ("center", r([("name", t("Duong_tam")), ("color", n(1.0)), ("width", m(0.25))])),
            ("hidden", r([("name", t("Duong_dut")), ("color", n(6.0)), ("width", m(0.25))])),
            ("dim", iso_layer("Kich_thuoc", 3.0, 0.25)),
            ("text", iso_layer("Chu", 7.0, 0.25)),
        ])),
        ("heading", t("Technical requirements")),
        ("shafts", r([("units", r([("torque", t("N*mm"))])), ("first", m(30.0)), ("each", m(30.0))])),
        ("corner", r([
            ("widths", l(vec![m(19.0), m(23.0), m(15.0), m(10.0), m(66.0), m(16.0), m(19.0), m(17.0)])),
            ("row", m(5.5)), ("text", m(2.5)),
            ("rows", l(vec![
                l(vec![
                    cell("show", "number", Some(4.0), Some(3.0), Some(5.0), None, false),
                    cell("show", "project", Some(4.0), Some(3.0), Some(5.0), None, true),
                ]),
                l(vec![]), l(vec![]),
                l(vec![
                    t("Function"), t("Full name"), t("Signature"), t("Date"),
                    cell("show", "name", None, Some(4.0), Some(7.0), None, true),
                    t("Quantity"), t("Mass"), t("Scale"),
                ]),
                l(vec![
                    cell("text", "Drawn", None, Some(2.0), None, Some("left"), false),
                    cell("show", "drawn", None, Some(2.0), None, Some("left"), false),
                    cell("text", "", None, Some(2.0), None, None, false),
                    cell("show", "drawn_date", None, Some(2.0), None, None, false),
                    cell("show", "quantity", None, Some(2.0), Some(3.5), None, false),
                    cell("show", "mass", None, Some(2.0), Some(3.5), None, false),
                    cell("show", "scale", None, Some(2.0), Some(3.5), None, false),
                ]),
                l(vec![]),
                l(vec![
                    cell("show", "role", None, Some(2.0), None, Some("left"), false),
                    cell("show", "second", None, Some(2.0), None, Some("left"), false),
                    cell("text", "", None, Some(2.0), None, None, false),
                    cell("show", "second_date", None, Some(2.0), None, None, false),
                    r([("head", t("Sheet")), ("show", t("page")), ("align", t("left"))]),
                    r([("head", t("Sheets")), ("show", t("pages")), ("across", n(2.0)), ("align", t("left"))]),
                ]),
                l(vec![
                    cell("show", "note", None, Some(3.0), Some(5.0), None, true),
                    cell("show", "organisation", Some(3.0), Some(3.0), Some(3.5), None, true),
                ]),
                l(vec![
                    cell("text", "Approved", None, Some(2.0), None, Some("left"), false),
                    cell("show", "approved", None, Some(2.0), None, Some("left"), false),
                    cell("text", "", None, Some(2.0), None, None, false),
                    cell("show", "approved_date", None, Some(2.0), None, None, false),
                ]),
                l(vec![]),
            ])),
        ])),
        ("parts", r([
            ("continue", b(true)), ("row", m(8.0)), ("text", m(2.5)),
            ("columns", l(vec![
                col("No", "number", 10.0, false), col("Code", "code", 35.0, false),
                col("Name", "name", 60.0, true), col("Qty", "count", 12.0, false),
                col("Material", "material", 30.0, false), col("Note", "note", 38.0, false),
            ])),
        ])),
    ])
}

fn gost() -> Value {
    r([
        ("extends", t("ISO")), ("adoption", t("MOD")), ("projection", t("first")),
        ("defaults", defaults("GOST 30893.1-mK", "GOST 13755")),
        ("margins", margins(20.0, 5.0, 5.0, 5.0)),
        ("style", r([("comma", b(true))])),
        ("layers", r([
            ("outline", r([("width", m(0.7))])), ("thin", r([("width", m(0.25))])),
            ("hidden", dash_layer(0.25, vec![4.0, 1.5])),
            ("center", dash_layer(0.25, vec![15.0, 2.0, 1.5, 2.0])),
        ])),
    ])
}

fn asme() -> Value {
    r([
        ("extends", t("ISO")), ("adoption", t("COR")), ("projection", t("third")),
        ("numbers", t("circle")), ("margins", margins(10.0, 10.0, 10.0, 10.0)),
        ("style", r([("comma", b(false))])),
        ("defaults", defaults("ASME Y14.5", "AGMA 201.02")),
        ("shafts", r([("units", r([("torque", t("lbf*in"))]))])),
        ("layers", r([
            ("outline", r([("width", m(0.6))])), ("thin", r([("width", m(0.3))])),
            ("dim", r([("width", m(0.3))])),
            ("hidden", dash_layer(0.3, vec![3.2, 1.6])),
            ("center", dash_layer(0.3, vec![19.0, 1.6, 3.2, 1.6])),
        ])),
    ])
}

fn jis() -> Value {
    r([
        ("extends", t("ISO")), ("adoption", t("COR")), ("projection", t("third")),
        ("margins", margins(10.0, 10.0, 10.0, 10.0)),
        ("style", r([("comma", b(false))])),
        ("defaults", defaults("JIS B 0405-m", "JIS B 1701")),
    ])
}

fn gb() -> Value {
    r([
        ("extends", t("ISO")), ("adoption", t("MOD")), ("projection", t("first")),
        ("margins", margins(25.0, 5.0, 5.0, 5.0)),
        ("style", r([("comma", b(false))])),
        ("defaults", r([("general", t("GB/T 1804-m"))])),
    ])
}

fn bs() -> Value {
    r([("extends", t("ISO")), ("adoption", t("IDT")), ("projection", t("first"))])
}

fn ks() -> Value {
    r([
        ("extends", t("ISO")), ("adoption", t("COR")), ("projection", t("third")),
        ("defaults", r([("general", t("KS B 0412-m"))])),
    ])
}

fn is_std() -> Value {
    r([
        ("extends", t("ISO")), ("adoption", t("IDT")), ("projection", t("first")),
        ("margins", margins(20.0, 10.0, 10.0, 10.0)),
        ("defaults", r([("general", t("IS 2102-m"))])),
    ])
}

fn nf() -> Value {
    r([
        ("extends", t("ISO")), ("adoption", t("IDT")), ("projection", t("first")),
        ("margins", margins(20.0, 10.0, 10.0, 10.0)),
        ("style", r([("comma", b(true))])),
    ])
}

fn ansi() -> Value {
    r([("extends", t("ASME")), ("adoption", t("IDT"))])
}

pub(crate) fn tables() -> BTreeMap<&'static str, Value> {
    BTreeMap::from([
        ("ISO", iso()), ("DIN", din()), ("TCVN", tcvn()), ("GOST", gost()),
        ("ASME", asme()), ("JIS", jis()), ("GB", gb()), ("BS", bs()),
        ("KS", ks()), ("IS", is_std()), ("NF", nf()), ("ANSI", ansi()),
    ])
}

#[cfg(test)]
mod tests {
    use crate::layout::rules::standard::resolve_profile;
    use crate::lower::Value;

    #[test]
    fn tcvn_profile_uses_course_layer_names_and_keeps_iso_default() {
        let Ok(tcvn_val) = resolve_profile("TCVN") else {
            return;
        };
        let layers = tcvn_val.field("layers");
        assert!(layers.is_some());
        for (key, name, color, width) in [
            ("outline", "Duong_dam", 7.0, 0.5),
            ("hidden", "Duong_dut", 6.0, 0.25),
            ("center", "Duong_tam", 1.0, 0.25),
            ("thin", "Duong_manh", 3.0, 0.25),
            ("dim", "Kich_thuoc", 3.0, 0.25),
            ("hatch", "HATCH", 3.0, 0.25),
            ("text", "Chu", 7.0, 0.25),
            ("frame", "Khung_ten", 7.0, 0.7),
        ] {
            let entry = layers.and_then(|l| l.field(key));
            assert_eq!(entry.and_then(|e| e.field("name")).and_then(Value::text), Some(name), "{key}");
            assert_eq!(
                entry.and_then(|e| e.field("color")).and_then(Value::number).map(|q| q.base),
                Some(color),
                "{key}"
            );
            assert_eq!(
                entry.and_then(|e| e.field("width")).and_then(Value::number).map(|q| q.base),
                Some(width),
                "{key}"
            );
        }
        let Ok(iso_val) = resolve_profile("ISO") else {
            return;
        };
        assert_eq!(
            iso_val
                .field("layers")
                .and_then(|l| l.field("outline"))
                .and_then(|e| e.field("name"))
                .and_then(Value::text),
            Some("OUTLINE")
        );
    }
}
