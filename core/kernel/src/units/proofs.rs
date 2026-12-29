use crate::units::Dims;

#[kani::proof]
fn verify_dims_le_bytes_roundtrip() {
    let raw: [i16; 8] = kani::any();
    let d = Dims(raw);
    assert_eq!(Dims::from_le_bytes(d.to_le_bytes()), d);
}

#[kani::proof]
fn verify_dims_mul_div_inverse() {
    let a = Dims(kani::any());
    let b = Dims(kani::any());
    let ab = a.checked_mul(b);
    let ba = b.checked_mul(a);
    assert_eq!(ab, ba);
    if let Some(p) = ab {
        assert_eq!(p.checked_div(b), Some(a));
    }
}

#[kani::proof]
fn verify_dims_pow_root_exact() {
    let d = Dims(kani::any());
    let k: i16 = kani::any();
    kani::assume((1..=6).contains(&k));
    if let Some(p) = d.checked_pow_int(k) {
        assert_eq!(p.checked_nth_root(k), Some(d));
    }
}
