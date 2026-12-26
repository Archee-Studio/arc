use super::PdfDoc;

fn multi_page_pdf() -> Vec<u8> {
    let objs = [
        "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n",
        "2 0 obj\n<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 200 200] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>\nendobj\n",
        "3 0 obj\n<< /Type /Page /Parent 2 0 R /Resources << /XObject << >> >> /Contents 5 0 R >>\nendobj\n",
        "4 0 obj\n<< /Type /Page /Parent 2 0 R /Contents 6 0 R >>\nendobj\n",
        "5 0 obj\n<< /Length 22 >>\nstream\n10 10 m 100 10 l S\n\nendstream\nendobj\n",
        "6 0 obj\n<< /Length 22 >>\nstream\n20 20 m 120 20 l S\n\nendstream\nendobj\n",
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    for obj in objs {
        out.extend_from_slice(obj.as_bytes());
    }
    out.extend_from_slice(b"trailer\n<< /Root 1 0 R >>\n%%EOF\n");
    out
}

#[test]
fn pdf_doc_parses_once_and_merges_inherited_resources() {
    let bytes = multi_page_pdf();
    let doc = PdfDoc::open(&bytes).expect("valid pdf");
    assert_eq!(doc.page_count(), 2);
    let p0 = doc.read_page(0).expect("page 0");
    let p1 = doc.read_page(1).expect("page 1");
    assert!(!p0.strokes.is_empty());
    assert!(!p1.strokes.is_empty());
    let pages = super::doc_pages(&doc.doc);
    let res0 = pages[0].1.resources.as_ref().expect("merged resources");
    assert!(res0.contains_key("Font"));
    assert!(res0.contains_key("XObject"));
}
