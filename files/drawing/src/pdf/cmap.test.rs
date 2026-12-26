use super::CMap;

#[test]
fn parses_bfchar_and_both_bfrange_forms() {
    let raw = b"\
/CIDInit /ProcSet findresource begin
12 dict begin
begincmap
3 beginbfchar
<0003> <0020>
<0024> <00D8>
<002B> <0031>
endbfchar
2 beginbfrange
<0010> <0012> <0041>
<0030> <0031> [<0058> <0059>]
endbfrange
endcmap
";
    let cmap = CMap::parse(raw).expect("cmap should parse");
    let encoded = [
        0x00, 0x10, 0x00, 0x11, 0x00, 0x12, 0x00, 0x03, 0x00, 0x24, 0x00, 0x2B, 0x00, 0x30, 0x00,
        0x31,
    ];
    assert_eq!(cmap.decode(&encoded), "ABC \u{00D8}1XY");
}

#[test]
fn supports_single_byte_cmap_entries() {
    let raw = b"1 beginbfchar\n<01> <0050>\n<02> <0041>\nendbfchar\n";
    let cmap = CMap::parse(raw).expect("cmap should parse");
    assert_eq!(cmap.decode(&[0x01, 0x02]), "PA");
}

#[test]
fn bfrange_array_keeps_alignment_across_empty_entries_and_byte_rollover() {
    let raw = b"\
2 beginbfrange
<0030> <0032> [<> <0041> <0042>]
<00FF> <0100> <0058>
endbfrange
1 beginbfchar
<0200> <D83DDC0D>
endbfchar
";
    let cmap = CMap::parse(raw).expect("cmap should parse");
    assert_eq!(cmap.decode(&[0x00, 0x31, 0x00, 0x32]), "AB");
    assert_eq!(cmap.decode(&[0x00, 0xFF, 0x01, 0x00]), "XY");
    assert_eq!(cmap.decode(&[0x02, 0x00]), "\u{1F40D}");
}

#[test]
fn overlapping_bfrange_and_bfchar_keep_last_wins_precedence() {
    let raw = b"\
1 beginbfchar
<0012> <005A>
endbfchar
2 beginbfrange
<0010> <0015> <0041>
<0013> <0014> <0061>
endbfrange
1 beginbfchar
<0014> <0039>
endbfchar
1 beginbfrange
<0020> <0021> <D83DDC00>
endbfrange
";
    let cmap = CMap::parse(raw).expect("cmap should parse");
    let encoded = [
        0x00, 0x10, 0x00, 0x11, 0x00, 0x12, 0x00, 0x13, 0x00, 0x14, 0x00, 0x15, 0x00, 0x20, 0x00,
        0x21,
    ];
    assert_eq!(cmap.decode(&encoded), "ABCa9F\u{1F400}\u{1F401}");
}

#[test]
fn single_byte_bfrange_uses_direct_lut_and_preserves_order() {
    let raw = b"\
1 beginbfrange
<10> <13> <0041>
endbfrange
1 beginbfchar
<12> <0058>
endbfchar
";
    let cmap = CMap::parse(raw).expect("cmap should parse");
    assert_eq!(cmap.decode(&[0x10, 0x11, 0x12, 0x13]), "ABXD");
}

#[test]
fn wide_bfrange_binary_search_matches_all_endpoints_and_misses() {
    let mut raw = Vec::new();
    raw.extend_from_slice(b"1 beginbfrange\n");
    for i in 0u16..300 {
        let s = i * 4 + 0x0100;
        let e = s + 2;
        let d = 0x0400 + i * 3;
        raw.extend_from_slice(format!("<{s:04X}> <{e:04X}> <{d:04X}>\n").as_bytes());
    }
    raw.extend_from_slice(b"endbfrange\n");
    let cmap = CMap::parse(&raw).expect("cmap should parse");
    for i in 0u16..300 {
        let s = i * 4 + 0x0100;
        let d = 0x0400 + i * 3;
        for off in 0u16..3 {
            let expected = char::from_u32(u32::from(d + off)).unwrap();
            assert_eq!(cmap.decode(&(s + off).to_be_bytes()), expected.to_string());
        }
        let miss = s + 3;
        let expected_miss = char::from_u32(u32::from(miss)).unwrap();
        assert_eq!(cmap.decode(&miss.to_be_bytes()), expected_miss.to_string());
    }
}
