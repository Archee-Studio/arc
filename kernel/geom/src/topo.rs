pub mod name;

use std::fmt;

use crate::error::GeomError;

pub const TOPO_DOMAIN: &str = "arc.geom.topo.0.1.0";

#[derive(Clone, Copy, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct TopoId([u8; 32]);

impl TopoId {
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    #[must_use]
    pub fn to_hex(&self) -> String {
        const HEX: [char; 16] = [
            '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', 'b', 'c', 'd', 'e', 'f',
        ];
        let mut out = String::with_capacity(64);
        for byte in self.0 {
            let hi = usize::from(byte >> 4);
            let lo = usize::from(byte & 0x0f);
            if let (Some(c_hi), Some(c_lo)) = (HEX.get(hi), HEX.get(lo)) {
                out.push(*c_hi);
                out.push(*c_lo);
            }
        }
        out
    }

    pub fn derive(
        op_ir_id: &str,
        semantic_tag: &str,
        split_discriminator: &str,
    ) -> Result<Self, GeomError> {
        validate_field("op_ir_id", op_ir_id)?;
        validate_field("semantic_tag", semantic_tag)?;
        let mut hasher = blake3::Hasher::new();
        hash_field(&mut hasher, TOPO_DOMAIN.as_bytes())?;
        hash_field(&mut hasher, b"root")?;
        hash_field(&mut hasher, op_ir_id.as_bytes())?;
        hash_field(&mut hasher, semantic_tag.as_bytes())?;
        hash_field(&mut hasher, split_discriminator.as_bytes())?;
        Ok(Self(*hasher.finalize().as_bytes()))
    }

    pub fn derive_child(
        parent: Self,
        op_ir_id: &str,
        semantic_tag: &str,
        split_discriminator: &str,
    ) -> Result<Self, GeomError> {
        validate_field("op_ir_id", op_ir_id)?;
        validate_field("semantic_tag", semantic_tag)?;
        validate_field("split_discriminator", split_discriminator)?;
        let mut hasher = blake3::Hasher::new();
        hash_field(&mut hasher, TOPO_DOMAIN.as_bytes())?;
        hash_field(&mut hasher, b"split")?;
        hash_field(&mut hasher, parent.as_bytes())?;
        hash_field(&mut hasher, op_ir_id.as_bytes())?;
        hash_field(&mut hasher, semantic_tag.as_bytes())?;
        hash_field(&mut hasher, split_discriminator.as_bytes())?;
        Ok(Self(*hasher.finalize().as_bytes()))
    }
}

impl fmt::Debug for TopoId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TopoId({})", self.to_hex())
    }
}

impl fmt::Display for TopoId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopoLineage {
    pub id: TopoId,
    pub parent: Option<TopoId>,
    pub op_ir_id: String,
    pub semantic_tag: String,
    pub split_discriminator: String,
    pub generation: u32,
}

impl TopoLineage {
    pub fn root(
        op_ir_id: &str,
        semantic_tag: &str,
        split_discriminator: &str,
    ) -> Result<Self, GeomError> {
        let id = TopoId::derive(op_ir_id, semantic_tag, split_discriminator)?;
        Ok(Self {
            id,
            parent: None,
            op_ir_id: op_ir_id.to_owned(),
            semantic_tag: semantic_tag.to_owned(),
            split_discriminator: split_discriminator.to_owned(),
            generation: 0,
        })
    }

    pub fn split_child(
        &self,
        op_ir_id: &str,
        semantic_tag: &str,
        split_discriminator: &str,
    ) -> Result<Self, GeomError> {
        let id = TopoId::derive_child(self.id, op_ir_id, semantic_tag, split_discriminator)?;
        let generation = self.generation.checked_add(1).ok_or(GeomError::IndexOverflow)?;
        Ok(Self {
            id,
            parent: Some(self.id),
            op_ir_id: op_ir_id.to_owned(),
            semantic_tag: semantic_tag.to_owned(),
            split_discriminator: split_discriminator.to_owned(),
            generation,
        })
    }
}

fn validate_field(field: &'static str, value: &str) -> Result<(), GeomError> {
    if value.is_empty() {
        return Err(GeomError::EmptyTopoField { field });
    }
    Ok(())
}

fn hash_field(hasher: &mut blake3::Hasher, bytes: &[u8]) -> Result<(), GeomError> {
    let Ok(len) = u32::try_from(bytes.len()) else {
        return Err(GeomError::IndexOverflow);
    };
    hasher.update(&len.to_le_bytes());
    hasher.update(bytes);
    Ok(())
}
