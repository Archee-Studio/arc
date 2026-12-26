use std::io::Write as _;

use arc_cad::{Ink, P2, Path2};
use flate2::Compression;
use flate2::write::ZlibEncoder;

use super::{RawStroke, classify_strokes, cmyk_to_rgb, coalesce_words, is_high_chroma};
use crate::ink::Word;
use crate::pdf::curve::DashKind;
use crate::pdf::{page_count, read, read_page};

fn line_stroke(x0: f64, y0: f64, x1: f64, y1: f64, width_mm: f64) -> RawStroke {
    RawStroke {
        path: Path2::Line(P2::new(x0, y0), P2::new(x1, y1)),
        width_mm,
        dash: DashKind::Solid,
    }
}

#[test]
fn coalesces_adjacent_glyphs_into_words() {
    let h = 3.5;
    let letters = ["P", "A", "R", "T", "S"];
    let mut words: Vec<Word> = letters
        .iter()
        .enumerate()
        .map(|(i, text)| Word {
            text: (*text).to_owned(),
            at: P2::new(10.0 + f64::from(u32::try_from(i).unwrap()) * 2.0, 20.0),
            height: h,
            paper: true,
        })
        .collect();
    words.push(Word {
        text: "LIST".to_owned(),
        at: P2::new(21.5, 20.0),
        height: h,
        paper: true,
    });
    words.push(Word {
        text: "OTHER".to_owned(),
        at: P2::new(10.0, 30.0),
        height: h,
        paper: true,
    });
    let merged = coalesce_words(words);
    assert_eq!(merged.len(), 2, "{merged:?}");
    assert_eq!(merged.first().map(|w| w.text.as_str()), Some("PARTS LIST"));
    assert_eq!(merged.get(1).map(|w| w.text.as_str()), Some("OTHER"));
}

#[test]
fn outer_frame_border_does_not_downgrade_part_outlines() {
    let mut raw = vec![
        line_stroke(0.0, 0.0, 200.0, 0.0, 1.0),
        line_stroke(200.0, 0.0, 200.0, 140.0, 1.0),
        line_stroke(200.0, 140.0, 0.0, 140.0, 1.0),
        line_stroke(0.0, 140.0, 0.0, 0.0, 1.0),
        line_stroke(50.0, 40.0, 90.0, 40.0, 0.5),
        line_stroke(90.0, 40.0, 90.0, 80.0, 0.5),
        line_stroke(90.0, 80.0, 50.0, 80.0, 0.5),
        line_stroke(50.0, 80.0, 50.0, 40.0, 0.5),
        line_stroke(50.0, 30.0, 90.0, 30.0, 0.25),
    ];
    raw.push(line_stroke(50.0, 30.0, 50.0, 40.0, 0.25));
    let strokes = classify_strokes(raw, 1.0);
    let part_outlines = strokes
        .iter()
        .skip(4)
        .take(4)
        .filter(|s| s.ink == Ink::Outline)
        .count();
    let thin_lines = strokes
        .iter()
        .skip(8)
        .filter(|s| s.ink == Ink::Thin)
        .count();
    assert_eq!(part_outlines, 4);
    assert_eq!(thin_lines, 2);
}

#[test]
fn color_chroma_filters_colored_strokes_only() {
    assert!(!is_high_chroma([0.0, 0.0, 0.0]));
    assert!(!is_high_chroma([0.5, 0.5, 0.5]));
    assert!(!is_high_chroma(cmyk_to_rgb(0.0, 0.0, 0.0, 1.0)));
    assert!(is_high_chroma([0.9, 0.1, 0.1]));
    assert!(is_high_chroma(cmyk_to_rgb(0.8, 0.2, 0.0, 0.0)));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Raw,
    Flate,
}

fn build_pdf(pages: &[&[u8]], encoding: Encoding, cmap: Option<&[u8]>) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = vec![0_usize];
    let mut push_obj = |num: u32, body: &[u8]| {
        offsets.push(out.len());
        out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    let mut next_id: u32 = 3;
    let mut page_ids = Vec::new();
    let mut page_defs = Vec::new();
    let cmap_id = cmap.map(|_| {
        let id = next_id;
        next_id += 1;
        id
    });
    let font_id = cmap_id.map(|_| {
        let id = next_id;
        next_id += 1;
        id
    });
    for content in pages {
        let p_id = next_id;
        let c_id = next_id + 1;
        next_id += 2;
        page_ids.push(p_id);
        page_defs.push((p_id, c_id, *content));
    }
    let kids = page_ids
        .iter()
        .map(|id| format!("{id} 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    push_obj(1, b"<< /Type /Catalog /Pages 2 0 R >>");
    push_obj(
        2,
        format!(
            "<< /Type /Pages /Kids [{kids}] /Count {} >>",
            page_ids.len()
        )
        .as_bytes(),
    );
    if let (Some(c_id), Some(f_id), Some(raw_cmap)) = (cmap_id, font_id, cmap) {
        let mut body = format!("<< /Length {} >>\nstream\n", raw_cmap.len()).into_bytes();
        body.extend_from_slice(raw_cmap);
        body.extend_from_slice(b"\nendstream");
        push_obj(c_id, &body);
        push_obj(
            f_id,
            format!("<< /Type /Font /Subtype /Type0 /ToUnicode {c_id} 0 R >>").as_bytes(),
        );
    }
    for (p_id, c_id, content) in page_defs {
        let res = font_id.map_or_else(String::new, |f_id| {
            format!(" /Resources << /Font << /F1 {f_id} 0 R >> >>")
        });
        push_obj(
            p_id,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200]{res} /Contents {c_id} 0 R >>"
            )
            .as_bytes(),
        );
        let (stream_bytes, filter) = if encoding == Encoding::Flate {
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(content).unwrap();
            (encoder.finish().unwrap(), " /Filter /FlateDecode")
        } else {
            (content.to_vec(), "")
        };
        let mut body =
            format!("<< /Length {}{filter} >>\nstream\n", stream_bytes.len()).into_bytes();
        body.extend_from_slice(&stream_bytes);
        body.extend_from_slice(b"\nendstream");
        push_obj(c_id, &body);
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes());
    for off in offsets.iter().skip(1) {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len()
        )
        .as_bytes(),
    );
    out
}

fn sample_stream() -> Vec<u8> {
    let pt_per_mm = 72.0 / 25.4;
    let (x0, y0, w, h) = (
        10.0 * pt_per_mm,
        10.0 * pt_per_mm,
        40.0 * pt_per_mm,
        20.0 * pt_per_mm,
    );
    let (cx, cy, r) = (30.0 * pt_per_mm, 20.0 * pt_per_mm, 5.0 * pt_per_mm);
    let k = 0.552_284_749_8 * r;
    let mut s = format!(
        "q\n1 w\n[] 0 d\n{x0:.4} {y0:.4} {w:.4} {h:.4} re S\n\
             {:.4} {cy:.4} m\n\
             {:.4} {:.4} {:.4} {:.4} {cx:.4} {:.4} c\n\
             {:.4} {:.4} {:.4} {:.4} {:.4} {cy:.4} c\n\
             {:.4} {:.4} {:.4} {:.4} {cx:.4} {:.4} c\n\
             {:.4} {:.4} {:.4} {:.4} {:.4} {cy:.4} c\n\
             h S\n0.5 w\n[6 2 1 2] 0 d\n{x0:.4} {cy:.4} m {:.4} {cy:.4} l S\nQ\n\
             BT /F1 10 Tf 1 0 0 1 10 10 Tm (SCALE 1:1) Tj ET\n\
             BT /F1 10 Tf 1 0 0 1 60 60 Tm (",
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
        x0 + w,
    )
    .into_bytes();
    s.extend_from_slice("\u{00d8}10".as_bytes());
    s.extend_from_slice(b") Tj ET\n");
    s
}

#[test]
fn reads_uncompressed_and_flate_pdf_into_drawing() {
    let content = sample_stream();
    for (name, encoding) in [("raw", Encoding::Raw), ("flate", Encoding::Flate)] {
        let bytes = build_pdf(&[content.as_slice()], encoding, None);
        let path = std::env::temp_dir().join(format!("arc_drawing_pdf_unit_{name}.pdf"));
        std::fs::write(&path, bytes).unwrap();
        let drawing = read(&path).unwrap();
        let _removed = std::fs::remove_file(&path);
        let outlines = drawing
            .strokes
            .iter()
            .filter(|s| s.ink == Ink::Outline)
            .count();
        let centers = drawing
            .strokes
            .iter()
            .filter(|s| s.ink == Ink::Center)
            .count();
        let circle = drawing.strokes.iter().find_map(|s| match s.path {
            Path2::Arc { radius, sweep, .. } if sweep.abs() > 6.2 => Some(radius),
            _ => None,
        });
        assert!(outlines >= 5, "{name}: got {outlines}");
        assert_eq!(centers, 1, "{name}");
        assert!((circle.unwrap() - 5.0).abs() < 0.1, "{name}");
        let texts: Vec<&str> = drawing.words.iter().map(|w| w.text.as_str()).collect();
        assert!(texts.iter().any(|t| t.contains("SCALE 1:1")), "{texts:?}");
        assert!(texts.iter().any(|t| t.contains("\u{00d8}10")), "{texts:?}");
    }
}

#[test]
fn multipage_tounicode_and_color_filter_work() {
    let cmap = b"2 beginbfchar\n<0001> <0050>\n<0002> <0052>\nendbfchar\n";
    let page0 = b"q\n1 w\n1 0 0 RG\n0 0 100 100 re S\n0 0 0 RG\n10 10 40 20 re S\nQ\n";
    let page1 =
        b"q\n1 w\n0 0 0 RG\n10 10 60 30 re S\nQ\nBT /F1 10 Tf 1 0 0 1 10 50 Tm <00010002> Tj ET\n";
    let bytes = build_pdf(&[page0, page1], Encoding::Raw, Some(cmap));
    assert_eq!(page_count(&bytes), 2);
    let d0 = read_page(&bytes, 0).unwrap();
    assert_eq!(d0.strokes.len(), 4);
    let d1 = read_page(&bytes, 1).unwrap();
    assert_eq!(d1.strokes.len(), 4);
    assert!(d1.words.iter().any(|w| w.text == "PR"), "{:?}", d1.words);
    assert!(read_page(&bytes, 2).is_err());
}

#[test]
fn zero_gap_dash_is_solid_and_utf8_bom_decodes_cleanly() {
    use crate::pdf::curve::classify_dash;
    use crate::pdf::syntax::decode_text;
    assert_eq!(classify_dash(&[]), DashKind::Solid);
    assert_eq!(classify_dash(&[3.0, 0.0]), DashKind::Solid);
    assert_eq!(classify_dash(&[3.0, 1.0]), DashKind::Hidden);
    assert_eq!(classify_dash(&[6.0, 2.0, 1.0, 2.0]), DashKind::Center);
    assert_eq!(classify_dash(&[3.0]), DashKind::Hidden);
    assert_eq!(
        decode_text(&[0xEF, 0xBB, 0xBF, 0xE2, 0x8C, 0x80, b'1', b'2']),
        "\u{2300}12"
    );
    let page = b"q\n1 w\n99 [6 2 1 2] 0 d\n10 10 m 50 10 l S\n[3 0] 0 d\n10 20 m 50 20 l S\nQ\n";
    let bytes = build_pdf(&[page], Encoding::Raw, None);
    let drawing = read_page(&bytes, 0).unwrap();
    assert_eq!(
        drawing
            .strokes
            .iter()
            .filter(|s| s.ink == Ink::Center)
            .count(),
        1
    );
    assert_eq!(
        drawing
            .strokes
            .iter()
            .filter(|s| s.ink == Ink::Outline)
            .count(),
        1
    );
}

#[test]
fn coalesce_words_handles_staggered_baselines_without_panicking() {
    let words = vec![
        Word {
            text: "A".to_owned(),
            at: P2::new(10.0, 0.0),
            height: 10.0,
            paper: true,
        },
        Word {
            text: "B".to_owned(),
            at: P2::new(0.0, 2.5),
            height: 10.0,
            paper: true,
        },
        Word {
            text: "C".to_owned(),
            at: P2::new(-10.0, 5.0),
            height: 10.0,
            paper: true,
        },
    ];
    let out = coalesce_words(words);
    let texts: Vec<&str> = out.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(texts, vec!["B A", "C"]);
}

#[test]
fn width_bucket_and_scale_parsing_match_reference() {
    for w in [0.0, -1.0, 0.025, 0.075, 0.125, 0.25, 0.5, 1.0, f64::NAN] {
        let expected = format!("{:.0}", w.max(0.0) * 20.0)
            .parse::<u64>()
            .unwrap_or(0);
        assert_eq!(super::width_bucket(w), expected, "{w}");
    }
    assert_eq!(super::parse_ratio(": 1:2"), Some(2.0));
    assert_eq!(super::parse_ratio("= 2:1"), Some(0.5));
    assert_eq!(super::parse_ratio("bad"), None);
    let words = vec![Word {
        text: "scale 1:5".to_owned(),
        at: P2::default(),
        height: 3.0,
        paper: true,
    }];
    assert_eq!(super::detect_scale(&words), Some(5.0));
}
