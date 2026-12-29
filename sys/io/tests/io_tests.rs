use arc_sys_io::{
    ALIGNMENT, AlignedView, DiagSink, Diagnostic, Fix, IoCodecError, Severity, Span, VecSink,
    WireReader, WireWriter, align_up,
};

#[repr(align(8))]
struct AlignedBuf<const N: usize>([u8; N]);

#[test]
fn aligned_view_checks_alignment_and_bounds() {
    let mut backing = AlignedBuf([0_u8; 32]);
    let mut w = WireWriter::with_capacity(32);
    w.write_u32(0xDEAD_BEEF);
    w.write_u32(42);
    w.write_u64(0x0102_0304_0506_0708);
    w.write_f64(98.5);
    let src = w.as_bytes();
    if let Some(dst) = backing.0.get_mut(..src.len()) {
        dst.copy_from_slice(src);
    }

    let view = match AlignedView::new(&backing.0) {
        Ok(v) => v,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    assert_eq!(view.len(), 32);
    assert!(!view.is_empty());
    assert_eq!(view.read_u32_le(0), Ok(0xDEAD_BEEF));
    assert_eq!(view.read_u32_le(4), Ok(42));
    assert_eq!(view.read_u64_le(8), Ok(0x0102_0304_0506_0708));
    assert_eq!(view.read_f64_le(16), Ok(98.5));

    let sub = match view.subview(8, 16) {
        Ok(v) => v,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    assert_eq!(sub.read_u64_le(0), Ok(0x0102_0304_0506_0708));

    assert!(matches!(
        view.subview(1, 8),
        Err(IoCodecError::Unaligned { align: ALIGNMENT, .. })
    ));
    assert!(matches!(
        view.slice(28, 8),
        Err(IoCodecError::OutOfBounds { .. })
    ));
    assert!(matches!(
        view.slice(usize::MAX, 1),
        Err(IoCodecError::Overflow { .. })
    ));
    assert_eq!(align_up(0, 8), Ok(0));
    assert_eq!(align_up(5, 8), Ok(8));
    assert_eq!(align_up(8, 8), Ok(8));
    assert!(matches!(
        align_up(5, 3),
        Err(IoCodecError::InvalidAlignment { align: 3 })
    ));
}

#[test]
fn wire_round_trip_is_deterministic_and_zero_copy() {
    let mut w1 = WireWriter::new();
    w1.write_u8(7);
    w1.write_bool(true);
    w1.write_u16(0x1234);
    w1.write_u32(0x89AB_CDEF);
    w1.write_u64(0x0123_4567_89AB_CDEF);
    w1.write_i32(-273);
    w1.write_i64(-1_000_000_000_000);
    w1.write_f32(-0.0);
    w1.write_f64(-0.0);
    assert_eq!(w1.write_str("turbopump.lox_outlet"), Ok(()));
    assert_eq!(w1.write_bytes(b"cryo_injector"), Ok(()));
    assert!(w1.pad_to_align(8).is_ok());
    w1.write_u64(0xCAFE_BABE_DEAD_BEEF);

    let mut w2 = WireWriter::new();
    w2.write_u8(7);
    w2.write_bool(true);
    w2.write_u16(0x1234);
    w2.write_u32(0x89AB_CDEF);
    w2.write_u64(0x0123_4567_89AB_CDEF);
    w2.write_i32(-273);
    w2.write_i64(-1_000_000_000_000);
    w2.write_f32(0.0);
    w2.write_f64(0.0);
    assert_eq!(w2.write_str("turbopump.lox_outlet"), Ok(()));
    assert_eq!(w2.write_bytes(b"cryo_injector"), Ok(()));
    assert!(w2.pad_to_align(8).is_ok());
    w2.write_u64(0xCAFE_BABE_DEAD_BEEF);

    assert_eq!(w1.as_bytes(), w2.as_bytes());

    let mut r = WireReader::new(w1.as_bytes());
    assert_eq!(r.read_u8(), Ok(7));
    assert_eq!(r.read_bool(), Ok(true));
    assert_eq!(r.read_u16(), Ok(0x1234));
    assert_eq!(r.read_u32(), Ok(0x89AB_CDEF));
    assert_eq!(r.read_u64(), Ok(0x0123_4567_89AB_CDEF));
    assert_eq!(r.read_i32(), Ok(-273));
    assert_eq!(r.read_i64(), Ok(-1_000_000_000_000));
    assert_eq!(r.read_f32().map(f32::to_bits), Ok(0.0_f32.to_bits()));
    assert_eq!(r.read_f64().map(f64::to_bits), Ok(0.0_f64.to_bits()));
    assert_eq!(r.read_str(), Ok("turbopump.lox_outlet"));
    assert_eq!(r.read_bytes(), Ok(b"cryo_injector".as_slice()));
    assert!(r.skip_padding(8).is_ok());
    assert_eq!(r.read_u64(), Ok(0xCAFE_BABE_DEAD_BEEF));
    assert!(r.is_empty());
    assert!(matches!(r.read_u8(), Err(IoCodecError::Truncated { .. })));
}

#[test]
fn wire_rejects_bad_bool_and_utf8() {
    let mut r_bool = WireReader::new(&[2]);
    assert!(matches!(
        r_bool.read_bool(),
        Err(IoCodecError::InvalidBool { value: 2 })
    ));

    let bad_utf8 = [2, 0, 0, 0, 0xFF, 0xFE];
    let mut r_str = WireReader::new(&bad_utf8);
    assert!(matches!(
        r_str.read_str(),
        Err(IoCodecError::InvalidUtf8 { .. })
    ));
}

#[test]
fn wire_reader_rejects_huge_length_and_preserves_pos_on_error() {
    let mut r_bool = WireReader::new(&[2, 9]);
    assert!(matches!(
        r_bool.read_bool(),
        Err(IoCodecError::InvalidBool { value: 2 })
    ));
    assert_eq!(r_bool.pos(), 0);

    let huge_len = [0xFF, 0xFF, 0xFF, 0xFF, 1, 2, 3, 4];
    let mut r_bytes = WireReader::new(&huge_len);
    assert!(matches!(
        r_bytes.read_bytes(),
        Err(IoCodecError::Truncated { .. })
    ));
    assert_eq!(r_bytes.pos(), 0);

    let bad_utf8 = [2, 0, 0, 0, 0xFF, 0xFE];
    let mut r_str = WireReader::new(&bad_utf8);
    assert!(matches!(
        r_str.read_str(),
        Err(IoCodecError::InvalidUtf8 { .. })
    ));
    assert_eq!(r_str.pos(), 0);

    let bad_pad = [1, 0xAA, 0, 0];
    let mut r_pad = WireReader::new(&bad_pad);
    assert_eq!(r_pad.read_u8(), Ok(1));
    assert!(matches!(
        r_pad.skip_padding(4),
        Err(IoCodecError::InvalidTag {
            context: "alignment padding",
            tag: 0xAA
        })
    ));
    assert_eq!(r_pad.pos(), 1);
}

#[test]
fn diag_sink_collects_and_formats_diagnostics() {
    let mut sink = VecSink::new();
    let span = Span::new("flight_pcb/power.arc", 10, 24, 3, 5);
    let fix = Fix::new(span.clone(), "28.0 V", "match cryo_injector solenoid rail");
    sink.emit(
        Diagnostic::new(Severity::Error, "E0201", "voltage mismatch on valve driver")
            .with_span(span)
            .with_fix(fix),
    );
    sink.emit(Diagnostic::new(
        Severity::Warning,
        "W0104",
        "unused thermal sensor port on turbopump casing",
    ));

    assert!(sink.has_errors());
    assert_eq!(sink.len(), 2);
    assert_eq!(sink.error_count(), 1);
    assert_eq!(sink.warning_count(), 1);

    let formatted = sink.format_all();
    assert!(formatted.contains("error[E0201]: voltage mismatch on valve driver"));
    assert!(formatted.contains("--> flight_pcb/power.arc:3:5"));
    assert!(formatted.contains("= fix: match cryo_injector solenoid rail (`28.0 V`)"));
    assert!(formatted.contains("warning[W0104]: unused thermal sensor port on turbopump casing"));
}
