#![cfg(test)]

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;

use arc_design::{Library, design};
use arc_drawing::{Judged, Page, ViewScore, judge};
use flate2::Compression;
use flate2::write::ZlibEncoder;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Raw,
    Flate,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RectKind {
    Plain,
    DropTop,
    WithCircle,
}

fn build_pdf(content: &[u8], encoding: Encoding) -> Vec<u8> {
    let (stream_bytes, filter) = if encoding == Encoding::Flate {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(content).unwrap();
        (encoder.finish().unwrap(), " /Filter /FlateDecode")
    } else {
        (content.to_vec(), "")
    };
    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = vec![0_usize];
    let mut push_obj = |num: u32, body: &[u8]| {
        offsets.push(out.len());
        out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    push_obj(1, b"<< /Type /Catalog /Pages 2 0 R >>");
    push_obj(2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    push_obj(
        3,
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents 4 0 R >>",
    );
    let mut stream_obj =
        format!("<< /Length {}{filter} >>\nstream\n", stream_bytes.len()).into_bytes();
    stream_obj.extend_from_slice(&stream_bytes);
    stream_obj.extend_from_slice(b"\nendstream");
    push_obj(4, &stream_obj);
    let xref_pos = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes());
    for off in offsets.iter().skip(1) {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            offsets.len()
        )
        .as_bytes(),
    );
    out
}

fn temp_pdf(name: &str, content: &[u8], encoding: Encoding) -> PathBuf {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(format!("arc_drawing_{name}.pdf"));
    std::fs::write(&path, build_pdf(content, encoding)).unwrap();
    path
}

fn rect_pdf_stream(width_mm: f64, height_mm: f64, kind: RectKind) -> Vec<u8> {
    let pt_per_mm = 72.0 / 25.4;
    let x0 = 10.0 * pt_per_mm;
    let y0 = 10.0 * pt_per_mm;
    let w = width_mm * pt_per_mm;
    let h = height_mm * pt_per_mm;
    let x1 = x0 + w;
    let y1 = y0 + h;
    let mut text = if kind == RectKind::DropTop {
        format!(
            "q\n1 w\n[] 0 d\n\
             {x0:.4} {y0:.4} m {x1:.4} {y0:.4} l {x1:.4} {y1:.4} l S\n\
             {x0:.4} {y1:.4} m {x0:.4} {y0:.4} l S\n\
             Q\n"
        )
    } else {
        format!("q\n1 w\n[] 0 d\n{x0:.4} {y0:.4} {w:.4} {h:.4} re S\nQ\n")
    };
    if kind == RectKind::WithCircle {
        let cx = x0 + 0.5 * w;
        let cy = y0 + 0.5 * h;
        let r = 5.0 * pt_per_mm;
        let k = 0.552_284_749_8 * r;
        write!(
            &mut text,
            "q\n1 w\n[] 0 d\n\
             {:.4} {cy:.4} m\n\
             {:.4} {:.4} {:.4} {:.4} {cx:.4} {:.4} c\n\
             {:.4} {:.4} {:.4} {:.4} {:.4} {cy:.4} c\n\
             {:.4} {:.4} {:.4} {:.4} {cx:.4} {:.4} c\n\
             {:.4} {:.4} {:.4} {:.4} {:.4} {cy:.4} c\n\
             h S\n\
             0.5 w\n[6 2 1 2] 0 d\n{x0:.4} {cy:.4} m {x1:.4} {cy:.4} l S\n\
             Q\n",
            cx + r,
            cx + r,
            cy + k,
            cx + k,
            cy + r,
            cy + r,
            cx - k,
            cy + r,
            cx - r,
            cy + k,
            cx - r,
            cx - r,
            cy - k,
            cx - k,
            cy - r,
            cy - r,
            cx + k,
            cy - r,
            cx + r,
            cy - k,
            cx + r,
        )
        .unwrap();
    }
    text.push_str("BT /F1 10 Tf 1 0 0 1 10 10 Tm (SCALE 1:1) Tj ET\n");
    text.push_str("BT /F1 10 Tf 1 0 0 1 60 60 Tm (\u{00d8}10) Tj ET\n");
    text.into_bytes()
}

fn check_invariants(view: &ViewScore) {
    assert!((0.0..=1.0).contains(&view.score), "score {}", view.score);
    assert!((0.0..=1.0).contains(&view.recall), "recall {}", view.recall);
    assert!(
        (0.0..=1.0).contains(&view.precision),
        "precision {}",
        view.precision
    );
}

#[test]
fn pdf_vector_lift_handles_uncompressed_and_flate_streams() {
    let stream = rect_pdf_stream(40.0, 20.0, RectKind::WithCircle);
    for (name, encoding) in [("raw_lift", Encoding::Raw), ("flate_lift", Encoding::Flate)] {
        let path = temp_pdf(name, &stream, encoding);
        let page = Page::open(&path).unwrap();
        let rows = page.all();
        let view = rows
            .iter()
            .find(|row| row.kind == "view")
            .expect("expected view1 row");
        let [wide, high] = view.size.expect("expected mm size");
        assert!((wide - 40.0).abs() < 0.2, "{name}: width {wide}");
        assert!((high - 20.0).abs() < 0.2, "{name}: height {high}");
        let has_circle = rows.iter().any(|row| {
            row.kind == "circle"
                && row.line == Some("visible")
                && row.radius.is_some_and(|r| (r - 5.0).abs() < 0.2)
        });
        assert!(has_circle, "{name}: expected visible circle r=5mm");
        let has_center = rows.iter().any(|row| row.line == Some("centre"));
        assert!(has_center, "{name}: expected centre line");
        let texts: Vec<&str> = rows.iter().filter_map(|row| row.text.as_deref()).collect();
        assert!(
            texts.iter().any(|text| text.contains("SCALE 1:1")),
            "{name}: missing SCALE 1:1 in {texts:?}"
        );
        assert!(
            texts.iter().any(|text| text.contains("\u{00d8}10")),
            "{name}: missing diameter text in {texts:?}"
        );
    }
}

#[test]
fn judge_score_invariants_and_dropped_edge() {
    let arcl = "arc 0.1.0\n\npart block_sample {\n  body = block { length = 40 mm, width = 30 mm, height = 20 mm }\n}\n";
    let reader = |name: &str| (name == "part.arcl").then(|| arcl.to_owned());
    let library = Library::load("part.arcl", &reader).unwrap();
    let (model, bodies) = design(&library, None).unwrap();

    let full_path = temp_pdf(
        "score_full",
        &rect_pdf_stream(40.0, 20.0, RectKind::Plain),
        Encoding::Flate,
    );
    let full_page = Page::open(&full_path).unwrap();
    let full: Judged = judge(&full_page, &model, &bodies);
    assert!(full.pass, "expected exact match: {:?}", full.lines);
    assert!((full.score - 1.0).abs() < 1e-6, "score {}", full.score);
    assert_eq!(full.views.len(), 1);
    let fv = full.views.first().expect("expected one scored view");
    check_invariants(fv);
    assert!((fv.recall - 1.0).abs() < 1e-6);
    assert!((fv.precision - 1.0).abs() < 1e-6);
    assert!(fv.missing_mm < 1e-6);
    assert!(fv.extra_mm < 1e-6);
    assert!(fv.wrong_ink_mm < 1e-6);
    assert_eq!(fv.missing, 0);
    assert_eq!(fv.extra, 0);

    let extra_path = temp_pdf(
        "score_extra_edge",
        &rect_pdf_stream(40.0, 20.0, RectKind::WithCircle),
        Encoding::Flate,
    );
    let extra_page = Page::open(&extra_path).unwrap();
    let with_extra: Judged = judge(&extra_page, &model, &bodies);
    assert!(
        !with_extra.pass,
        "expected diff when sheet has extra circle"
    );
    assert!(with_extra.score < full.score, "score should drop");
    let ev = with_extra.views.first().expect("expected one scored view");
    check_invariants(ev);
    assert!(ev.recall < fv.recall, "recall should strictly drop");
    assert!(ev.missing_mm > 0.0, "missing_mm should be positive");

    let drop_path = temp_pdf(
        "score_drop_edge",
        &rect_pdf_stream(40.0, 20.0, RectKind::DropTop),
        Encoding::Raw,
    );
    let drop_page = Page::open(&drop_path).unwrap();
    let dropped: Judged = judge(&drop_page, &model, &bodies);
    assert!(!dropped.pass, "expected diff when top edge is dropped");
    assert!(dropped.score < full.score, "score should drop");
    let dv = dropped.views.first().expect("expected one scored view");
    check_invariants(dv);
    assert!(
        dv.precision < fv.precision,
        "precision should strictly drop"
    );
    assert!(dv.extra_mm > 0.0, "extra_mm should be positive");
}
