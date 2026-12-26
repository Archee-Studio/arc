use super::bold_runs;

#[test]
fn header_bold_runs_never_duplicate_rpr() {
    let xml = "<w:r><w:t>Plain</w:t></w:r><w:r><w:rPr><w:color w:val=\"B3261E\"/></w:rPr><w:t>Red</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>Bold</w:t></w:r>";
    let out = bold_runs(xml);
    assert_eq!(out.matches("<w:rPr>").count(), 3, "{out}");
    assert!(!out.contains("</w:rPr><w:rPr>"), "{out}");
    assert_eq!(out.matches("<w:b/>").count(), 3, "{out}");
}
