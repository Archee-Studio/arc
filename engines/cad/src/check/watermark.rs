use serde::Serialize;

pub const WATERMARK_PREFIX: &str = "ARCHEE_MODEL_SHA256:";

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum WatermarkStatus {
    Fresh,
    Stale { found: String, expected: String },
    Missing,
}

impl WatermarkStatus {
    #[must_use]
    pub const fn is_fresh(&self) -> bool {
        matches!(self, Self::Fresh)
    }
}

fn read_be_u32(block: &[u8], offset: usize) -> u32 {
    let b0 = block.get(offset).copied().unwrap_or(0);
    let b1 = block.get(offset + 1).copied().unwrap_or(0);
    let b2 = block.get(offset + 2).copied().unwrap_or(0);
    let b3 = block.get(offset + 3).copied().unwrap_or(0);
    u32::from_be_bytes([b0, b1, b2, b3])
}

fn compress_block(state: &mut [u32; 8], block: &[u8]) {
    let mut w = [0_u32; 64];
    for (idx, slot) in w.iter_mut().take(16).enumerate() {
        *slot = read_be_u32(block, idx * 4);
    }
    for idx in 16..64 {
        let w15 = w.get(idx - 15).copied().unwrap_or(0);
        let w2 = w.get(idx - 2).copied().unwrap_or(0);
        let w16 = w.get(idx - 16).copied().unwrap_or(0);
        let w7 = w.get(idx - 7).copied().unwrap_or(0);
        let s0 = w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3);
        let s1 = w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10);
        if let Some(slot) = w.get_mut(idx) {
            *slot = w16.wrapping_add(s0).wrapping_add(w7).wrapping_add(s1);
        }
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (&ki, &wi) in SHA256_K.iter().zip(&w) {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(ki)
            .wrapping_add(wi);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    let deltas = [a, b, c, d, e, f, g, h];
    for (slot, delta) in state.iter_mut().zip(deltas) {
        *slot = slot.wrapping_add(delta);
    }
}

#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut state: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    let mut data = bytes.to_vec();
    let bit_len = (u64::try_from(bytes.len()).unwrap_or(u64::MAX)).wrapping_mul(8);
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0x00);
    }
    data.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in data.as_chunks::<64>().0 {
        compress_block(&mut state, chunk);
    }
    let mut out = String::with_capacity(64);
    for word in state {
        for byte in word.to_be_bytes() {
            let hi = byte >> 4;
            let lo = byte & 0x0f;
            let hex_char = |n: u8| match n {
                0..=9 => char::from(b'0' + n),
                _ => char::from(b'a' + (n - 10)),
            };
            out.push(hex_char(hi));
            out.push(hex_char(lo));
        }
    }
    out
}

#[must_use]
pub fn stamp_watermark(model_sha256: &str) -> String {
    let digest = model_sha256.trim().to_ascii_lowercase();
    format!("{WATERMARK_PREFIX}{digest}")
}

#[must_use]
pub fn stamp_dxf_comment(model_sha256: &str) -> String {
    let tag = stamp_watermark(model_sha256);
    format!("999\n{tag}\n")
}

fn is_tag_delimiter(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '"' | '\'' | ',' | ';' | ')' | ']' | '}' | '<' | '>' | '/'
        )
}

#[must_use]
pub fn verify_watermark(dxf_or_text: &str, expected_sha256: &str) -> WatermarkStatus {
    let expected = expected_sha256.trim().to_ascii_lowercase();
    let mut rest = dxf_or_text;
    let mut seen_any = false;
    while let Some(pos) = rest.find(WATERMARK_PREFIX) {
        let after = rest.get(pos + WATERMARK_PREFIX.len()..).unwrap_or("");
        let end = after.find(is_tag_delimiter).unwrap_or(after.len());
        let raw_found = after.get(..end).unwrap_or("").trim();
        if !raw_found.is_empty() {
            seen_any = true;
            let found = raw_found.to_ascii_lowercase();
            if found != expected {
                return WatermarkStatus::Stale { found, expected };
            }
        }
        rest = after.get(end..).unwrap_or("");
    }
    if seen_any {
        WatermarkStatus::Fresh
    } else {
        WatermarkStatus::Missing
    }
}
