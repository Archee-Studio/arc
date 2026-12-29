use arc_kernel::geom::TopoId;

use crate::bim::error::BimError;

pub const IFC_GUID_DOMAIN: &str = "arc.bim.ifc_guid.0.1.0";
pub const IFC_GUID_LEN: usize = 22;

const IFC_B64_ALPHABET: &[u8; 64] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

fn alphabet_char(idx: usize) -> Result<char, BimError> {
    let byte = IFC_B64_ALPHABET
        .get(idx)
        .copied()
        .ok_or(BimError::IntegerOverflow { context: "ifc_guid.alphabet_index" })?;
    Ok(char::from(byte))
}

pub fn encode_ifc_guid(raw: &[u8; 16]) -> Result<String, BimError> {
    let mut out = String::with_capacity(IFC_GUID_LEN);
    let b0 = raw[0];
    out.push(alphabet_char(usize::from((b0 >> 6) & 0x03))?);
    out.push(alphabet_char(usize::from(b0 & 0x3f))?);

    let mut idx = 1_usize;
    while idx < 16 {
        let Some(&x) = raw.get(idx) else {
            return Err(BimError::InvalidGuidLength { actual: idx });
        };
        let Some(&y) = raw.get(idx + 1) else {
            return Err(BimError::InvalidGuidLength { actual: idx + 1 });
        };
        let Some(&z) = raw.get(idx + 2) else {
            return Err(BimError::InvalidGuidLength { actual: idx + 2 });
        };
        let pack = (u32::from(x) << 16) | (u32::from(y) << 8) | u32::from(z);
        let c0 = usize::try_from((pack >> 18) & 0x3f)
            .map_err(|err| BimError::Format { detail: err.to_string() })?;
        let c1 = usize::try_from((pack >> 12) & 0x3f)
            .map_err(|err| BimError::Format { detail: err.to_string() })?;
        let c2 = usize::try_from((pack >> 6) & 0x3f)
            .map_err(|err| BimError::Format { detail: err.to_string() })?;
        let c3 = usize::try_from(pack & 0x3f)
            .map_err(|err| BimError::Format { detail: err.to_string() })?;
        out.push(alphabet_char(c0)?);
        out.push(alphabet_char(c1)?);
        out.push(alphabet_char(c2)?);
        out.push(alphabet_char(c3)?);
        idx += 3;
    }
    Ok(out)
}

pub fn validate_ifc_guid(guid: &str) -> Result<(), BimError> {
    let bytes = guid.as_bytes();
    if bytes.len() != IFC_GUID_LEN {
        return Err(BimError::InvalidGuidLength { actual: bytes.len() });
    }
    let Some(&lead) = bytes.first() else {
        return Err(BimError::InvalidGuidLength { actual: 0 });
    };
    if !(b'0'..=b'3').contains(&lead) {
        return Err(BimError::InvalidGuidChar { byte: lead });
    }
    for &b in bytes {
        if !IFC_B64_ALPHABET.contains(&b) {
            return Err(BimError::InvalidGuidChar { byte: b });
        }
    }
    Ok(())
}

pub fn derive_ifc_guid(kind_tag: &str, scope: &str, name: &str) -> Result<String, BimError> {
    let mut hasher = blake3::Hasher::new();
    for field in [IFC_GUID_DOMAIN, kind_tag, scope, name] {
        let len = u32::try_from(field.len())
            .map_err(|err| BimError::Format { detail: err.to_string() })?;
        hasher.update(&len.to_le_bytes());
        hasher.update(field.as_bytes());
    }
    let digest = hasher.finalize();
    let mut raw = [0_u8; 16];
    let prefix = digest
        .as_bytes()
        .get(..16)
        .ok_or(BimError::IntegerOverflow { context: "ifc_guid.blake3_prefix" })?;
    raw.copy_from_slice(prefix);
    encode_ifc_guid(&raw)
}

pub fn derive_element_topo(scope: &str, kind_tag: &str, name: &str) -> Result<TopoId, BimError> {
    Ok(TopoId::derive("arc.bim.0.1.0", kind_tag, &format!("{scope}:{name}"))?)
}
