use arc_sys::io::hash::{FramedHasher, hex_decode, hex_decode_32, hex_encode};
use arc_sys::io::json::{
    JsonError, JsonVal, encode_canonical, encode_json, encode_pretty, escape_json_str, parse_json,
    quote_json_str,
};
use arc_sys::io::xml::{escape_xml, unescape_xml};

#[test]
fn json_round_trip_and_escaping() {
    let raw = r#"{"ok":true,"count":42,"temp":-12.5,"zero":-0.0,"name":"pump\n\"A\"\t\u0007","arr":[null,1,2.5]}"#;
    let parsed = match parse_json(raw) {
        Ok(v) => v,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    assert_eq!(parsed.get_bool("ok"), Some(true));
    assert_eq!(parsed.get_i64("count"), Some(42));
    assert_eq!(parsed.get_u32("count"), Some(42));
    assert_eq!(parsed.get_f64("temp"), Some(-12.5));
    assert_eq!(parsed.get_f64("zero").map(f64::to_bits), Some(0.0_f64.to_bits()));
    assert_eq!(parsed.get_str("name"), Some("pump\n\"A\"\t\u{0007}"));
    assert_eq!(parsed.get_array("arr").map(<[JsonVal]>::len), Some(3));

    let canonical = encode_canonical(&parsed);
    assert!(canonical.is_ok());
    let lossy = encode_json(&parsed);
    assert_eq!(canonical.as_deref(), Ok(lossy.as_str()));
    let reparsed = parse_json(&lossy);
    assert_eq!(reparsed.as_ref().ok().and_then(|v| v.get_f64("zero")), Some(0.0));
    assert_eq!(reparsed.as_ref().ok().and_then(|v| v.get_f64("temp")), Some(-12.5));
    assert_eq!(
        reparsed.as_ref().ok().and_then(|v| v.get_str("name")),
        Some("pump\n\"A\"\t\u{0007}")
    );

    let pretty = encode_pretty(&parsed);
    assert!(pretty.is_ok());
    assert!(pretty.is_ok_and(|s| s.ends_with('\n') && s.contains("  \"count\": 42")));

    assert_eq!(escape_json_str("a\nb\"\x01"), "a\\nb\\\"\\u0001");
    assert_eq!(quote_json_str("turbopump"), "\"turbopump\"");
    assert_eq!(encode_json(&JsonVal::Num(f64::NAN)), "null");
    assert_eq!(
        encode_canonical(&JsonVal::Num(f64::INFINITY)),
        Err(JsonError::NonFiniteNumber)
    );
}

#[test]
fn json_rejects_invalid_inputs() {
    assert!(matches!(
        parse_json(r#"{"a":1,"a":2}"#),
        Err(JsonError::DuplicateKey { .. })
    ));
    assert!(matches!(
        parse_json("01"),
        Err(JsonError::InvalidNumber { .. })
    ));
    assert!(matches!(
        parse_json("true false"),
        Err(JsonError::TrailingData { .. })
    ));
    assert!(matches!(
        parse_json("\"\n\""),
        Err(JsonError::ControlChar { .. })
    ));
    let nested = "[".repeat(70) + &"]".repeat(70);
    assert!(matches!(
        parse_json(&nested),
        Err(JsonError::DepthExceeded { .. })
    ));
}

#[test]
fn hex_and_framed_hasher_round_trip() {
    let sample = [0x00_u8, 0x0f, 0xa5, 0xff, 0x12, 0x34];
    let encoded = hex_encode(&sample);
    assert_eq!(encoded, "000fa5ff1234");
    assert_eq!(hex_decode(&encoded), Ok(sample.to_vec()));
    assert_eq!(hex_decode("000FA5FF1234"), Ok(sample.to_vec()));
    assert!(hex_decode("abc").is_err());
    assert!(hex_decode("zzzz").is_err());

    let mut h1 = FramedHasher::new();
    h1.update_str("arc.test.0.1.0");
    h1.update_bytes(b"ab");
    h1.update_bytes(b"c");
    h1.update_u64(9);
    h1.update_f64(-0.0);
    let d1 = h1.finalize_bytes();

    let mut h2 = FramedHasher::new();
    h2.update_str("arc.test.0.1.0");
    h2.update_bytes(b"ab");
    h2.update_bytes(b"c");
    h2.update_u64(9);
    h2.update_f64(0.0);
    let hex2 = h2.finalize_hex();

    assert_eq!(hex_encode(&d1), hex2);
    assert_eq!(hex_decode_32(&hex2), Ok(d1));
    assert!(hex_decode_32(&encoded).is_err());

    let mut h3 = FramedHasher::new();
    h3.update_str("arc.test.0.1.0");
    h3.update_bytes(b"a");
    h3.update_bytes(b"bc");
    h3.update_u64(9);
    h3.update_f64(0.0);
    assert_ne!(d1, h3.finalize_bytes());
}

#[test]
fn xml_escape_and_unescape_round_trip() {
    let raw = r#"<tag attr="a'b" & val='c>d'/>"#;
    let escaped = escape_xml(raw);
    assert_eq!(
        escaped,
        "&lt;tag attr=&quot;a&apos;b&quot; &amp; val=&apos;c&gt;d&apos;/&gt;"
    );
    assert_eq!(unescape_xml(&escaped), raw);
    assert_eq!(unescape_xml("&amp;lt;"), "&lt;");
    assert_eq!(unescape_xml("raw & text"), "raw & text");
}
