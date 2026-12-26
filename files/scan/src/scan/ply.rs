use super::formats::{MAX_TRIANGLES, ScanCloud, parse_f64_tok};
use super::parse::compute_normal;
use super::{ScanError, Triangle};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlyEncoding {
    Ascii,
    BinaryLe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlyScalar {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

fn bad_ply(msg: impl Into<String>) -> ScanError {
    ScanError::InvalidFormat(msg.into())
}

fn read_arr<const N: usize>(slice: &[u8]) -> Result<[u8; N], ScanError> {
    slice
        .try_into()
        .map_err(|err| bad_ply(format!("truncated {N}-byte PLY scalar: {err}")))
}

impl PlyScalar {
    fn parse(name: &str) -> Option<Self> {
        match name {
            "char" | "int8" => Some(Self::I8),
            "uchar" | "uint8" => Some(Self::U8),
            "short" | "int16" => Some(Self::I16),
            "ushort" | "uint16" => Some(Self::U16),
            "int" | "int32" => Some(Self::I32),
            "uint" | "uint32" => Some(Self::U32),
            "float" | "float32" => Some(Self::F32),
            "double" | "float64" => Some(Self::F64),
            _ => None,
        }
    }

    const fn byte_len(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
            Self::F64 => 8,
        }
    }

    fn take_slice<'a>(self, bytes: &'a [u8], offset: &mut usize) -> Result<&'a [u8], ScanError> {
        let end = offset
            .checked_add(self.byte_len())
            .ok_or_else(|| bad_ply("PLY binary offset overflow"))?;
        let slice = bytes
            .get(*offset..end)
            .ok_or_else(|| bad_ply("unexpected EOF in binary PLY"))?;
        *offset = end;
        Ok(slice)
    }

    fn read_f64_le(self, bytes: &[u8], offset: &mut usize) -> Result<f64, ScanError> {
        let slice = self.take_slice(bytes, offset)?;
        let val = match self {
            Self::I8 => f64::from(i8::from_le_bytes(read_arr::<1>(slice)?)),
            Self::U8 => f64::from(u8::from_le_bytes(read_arr::<1>(slice)?)),
            Self::I16 => f64::from(i16::from_le_bytes(read_arr::<2>(slice)?)),
            Self::U16 => f64::from(u16::from_le_bytes(read_arr::<2>(slice)?)),
            Self::I32 => f64::from(i32::from_le_bytes(read_arr::<4>(slice)?)),
            Self::U32 => f64::from(u32::from_le_bytes(read_arr::<4>(slice)?)),
            Self::F32 => f64::from(f32::from_le_bytes(read_arr::<4>(slice)?)),
            Self::F64 => f64::from_le_bytes(read_arr::<8>(slice)?),
        };
        if !val.is_finite() {
            return Err(ScanError::NonFiniteCoordinate);
        }
        Ok(val)
    }

    fn read_usize_le(self, bytes: &[u8], offset: &mut usize) -> Result<usize, ScanError> {
        let slice = self.take_slice(bytes, offset)?;
        match self {
            Self::I8 => usize::try_from(i8::from_le_bytes(read_arr::<1>(slice)?))
                .map_err(|err| bad_ply(format!("negative PLY index: {err}"))),
            Self::U8 => Ok(usize::from(u8::from_le_bytes(read_arr::<1>(slice)?))),
            Self::I16 => usize::try_from(i16::from_le_bytes(read_arr::<2>(slice)?))
                .map_err(|err| bad_ply(format!("negative PLY index: {err}"))),
            Self::U16 => Ok(usize::from(u16::from_le_bytes(read_arr::<2>(slice)?))),
            Self::I32 => usize::try_from(i32::from_le_bytes(read_arr::<4>(slice)?))
                .map_err(|err| bad_ply(format!("negative PLY index: {err}"))),
            Self::U32 => usize::try_from(u32::from_le_bytes(read_arr::<4>(slice)?))
                .map_err(|err| bad_ply(format!("PLY index overflow: {err}"))),
            Self::F32 | Self::F64 => Err(bad_ply("PLY face index cannot be float")),
        }
    }
}

#[derive(Clone, Debug)]
enum PlyProp {
    Scalar {
        kind: PlyScalar,
        name: String,
    },
    List {
        count: PlyScalar,
        item: PlyScalar,
        name: String,
    },
}

#[derive(Clone, Debug)]
struct PlyElement {
    name: String,
    count: usize,
    props: Vec<PlyProp>,
}

struct PlyHeader {
    encoding: PlyEncoding,
    elements: Vec<PlyElement>,
    body_offset: usize,
}

fn find_header_end(bytes: &[u8]) -> Option<usize> {
    let mut pos = 0_usize;
    while pos < bytes.len() {
        let rest = bytes.get(pos..)?;
        let line_len = rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len());
        let line = std::str::from_utf8(rest.get(..line_len)?).ok()?.trim();
        let next = pos
            .checked_add(line_len)?
            .saturating_add(1)
            .min(bytes.len());
        if line == "end_header" {
            return Some(next);
        }
        pos = next;
    }
    None
}

fn parse_ply_header(bytes: &[u8]) -> Result<PlyHeader, ScanError> {
    let body_offset = find_header_end(bytes).ok_or_else(|| bad_ply("PLY missing `end_header`"))?;
    let head_bytes = bytes
        .get(..body_offset)
        .ok_or_else(|| bad_ply("invalid PLY header slice"))?;
    let head_text = std::str::from_utf8(head_bytes)
        .map_err(|err| bad_ply(format!("PLY header UTF-8: {err}")))?;
    let mut lines = head_text.lines().map(str::trim);
    if lines.next() != Some("ply") {
        return Err(bad_ply("PLY must begin with `ply`"));
    }
    let mut encoding = None;
    let mut elements: Vec<PlyElement> = Vec::new();
    for line in lines {
        if line.is_empty() || line.starts_with("comment") || line.starts_with("obj_info") {
            continue;
        }
        if line == "end_header" {
            break;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        match tokens.first().copied() {
            Some("format") => match tokens.get(1).copied() {
                Some("ascii") => encoding = Some(PlyEncoding::Ascii),
                Some("binary_little_endian") => encoding = Some(PlyEncoding::BinaryLe),
                Some(other) => return Err(bad_ply(format!("unsupported PLY format `{other}`"))),
                None => return Err(bad_ply("missing PLY format token")),
            },
            Some("element") => {
                let (Some(&name), Some(&cnt_str)) = (tokens.get(1), tokens.get(2)) else {
                    return Err(bad_ply("malformed PLY element"));
                };
                let count: usize = cnt_str
                    .parse()
                    .map_err(|err| bad_ply(format!("invalid PLY count `{cnt_str}`: {err}")))?;
                if count > MAX_TRIANGLES {
                    return Err(ScanError::TooManyTriangles {
                        count,
                        limit: MAX_TRIANGLES,
                    });
                }
                elements.push(PlyElement {
                    name: name.to_owned(),
                    count,
                    props: Vec::new(),
                });
            }
            Some("property") => {
                let current = elements
                    .last_mut()
                    .ok_or_else(|| bad_ply("PLY property before element"))?;
                if tokens.get(1).copied() == Some("list") {
                    let (Some(&ct), Some(&it), Some(&name)) =
                        (tokens.get(2), tokens.get(3), tokens.get(4))
                    else {
                        return Err(bad_ply("malformed PLY list property"));
                    };
                    let count = PlyScalar::parse(ct)
                        .ok_or_else(|| bad_ply(format!("unknown PLY scalar `{ct}`")))?;
                    let item = PlyScalar::parse(it)
                        .ok_or_else(|| bad_ply(format!("unknown PLY scalar `{it}`")))?;
                    current.props.push(PlyProp::List {
                        count,
                        item,
                        name: name.to_owned(),
                    });
                } else {
                    let (Some(&ty), Some(&name)) = (tokens.get(1), tokens.get(2)) else {
                        return Err(bad_ply("malformed PLY scalar property"));
                    };
                    let kind = PlyScalar::parse(ty)
                        .ok_or_else(|| bad_ply(format!("unknown PLY scalar `{ty}`")))?;
                    current.props.push(PlyProp::Scalar {
                        kind,
                        name: name.to_owned(),
                    });
                }
            }
            _ => {}
        }
    }
    let encoding = encoding.ok_or_else(|| bad_ply("PLY missing format line"))?;
    Ok(PlyHeader {
        encoding,
        elements,
        body_offset,
    })
}

fn push_face_fan(
    verts: &[[f64; 3]],
    indices: &[usize],
    tris: &mut Vec<Triangle>,
) -> Result<(), ScanError> {
    let Some(&i0) = indices.first().filter(|_| indices.len() >= 3) else {
        return Ok(());
    };
    let &v0 = verts
        .get(i0)
        .ok_or_else(|| bad_ply(format!("PLY vertex index {i0} out of range")))?;
    for k in 2..indices.len() {
        let (Some(&ia), Some(&ib)) = (indices.get(k - 1), indices.get(k)) else {
            continue;
        };
        let (Some(&va), Some(&vb)) = (verts.get(ia), verts.get(ib)) else {
            return Err(bad_ply(format!("PLY face index ({ia}, {ib}) out of range")));
        };
        if tris.len() >= MAX_TRIANGLES {
            return Err(ScanError::TooManyTriangles {
                count: tris.len() + 1,
                limit: MAX_TRIANGLES,
            });
        }
        let v = [v0, va, vb];
        tris.push(Triangle {
            normal: compute_normal(v),
            v,
        });
    }
    Ok(())
}

fn read_ascii_vertices<'a>(
    elem: &PlyElement,
    lines: &mut impl Iterator<Item = &'a str>,
    verts: &mut Vec<[f64; 3]>,
) -> Result<(), ScanError> {
    let find = |target: &str| {
        elem.props
            .iter()
            .position(|p| matches!(p, PlyProp::Scalar { name, .. } if name == target))
    };
    let (Some(ix), Some(iy), Some(iz)) = (find("x"), find("y"), find("z")) else {
        return Err(bad_ply("PLY vertex element missing x/y/z"));
    };
    verts.reserve(elem.count);
    for _ in 0..elem.count {
        let line = lines
            .next()
            .ok_or_else(|| bad_ply("unexpected EOF reading ASCII PLY vertices"))?;
        let toks: Vec<&str> = line.split_whitespace().collect();
        let get = |i: usize| {
            toks.get(i)
                .copied()
                .ok_or_else(|| bad_ply("missing coordinate in ASCII PLY"))
                .and_then(|t| parse_f64_tok(t, "PLY"))
        };
        verts.push([get(ix)?, get(iy)?, get(iz)?]);
    }
    Ok(())
}

fn read_ascii_faces<'a>(
    elem: &PlyElement,
    lines: &mut impl Iterator<Item = &'a str>,
    verts: &[[f64; 3]],
    tris: &mut Vec<Triangle>,
) -> Result<(), ScanError> {
    for _ in 0..elem.count {
        let line = lines
            .next()
            .ok_or_else(|| bad_ply("unexpected EOF reading ASCII PLY faces"))?;
        let toks: Vec<&str> = line.split_whitespace().collect();
        let mut cursor = 0_usize;
        for prop in &elem.props {
            match prop {
                PlyProp::Scalar { .. } => cursor = cursor.saturating_add(1),
                PlyProp::List { name, .. } => {
                    let cnt_tok = toks
                        .get(cursor)
                        .copied()
                        .ok_or_else(|| bad_ply("missing PLY list count"))?;
                    let cnt: usize = cnt_tok
                        .parse()
                        .map_err(|err| bad_ply(format!("invalid PLY list count: {err}")))?;
                    cursor = cursor.saturating_add(1);
                    let mut indices = Vec::with_capacity(cnt);
                    for _ in 0..cnt {
                        let itok = toks
                            .get(cursor)
                            .copied()
                            .ok_or_else(|| bad_ply("truncated PLY face list"))?;
                        let idx: usize = itok
                            .parse()
                            .map_err(|err| bad_ply(format!("invalid PLY face index: {err}")))?;
                        indices.push(idx);
                        cursor = cursor.saturating_add(1);
                    }
                    if name == "vertex_indices" || name == "vertex_index" {
                        push_face_fan(verts, &indices, tris)?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn parse_ply_ascii(header: &PlyHeader, body: &[u8]) -> Result<ScanCloud, ScanError> {
    let text =
        std::str::from_utf8(body).map_err(|err| bad_ply(format!("ASCII PLY UTF-8: {err}")))?;
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let mut verts = Vec::new();
    let mut tris = Vec::new();
    for elem in &header.elements {
        if elem.name == "vertex" {
            read_ascii_vertices(elem, &mut lines, &mut verts)?;
        } else if elem.name == "face" {
            read_ascii_faces(elem, &mut lines, &verts, &mut tris)?;
        } else {
            for _ in 0..elem.count {
                let _skipped = lines.next();
            }
        }
    }
    finish_ply_cloud(verts, tris)
}

fn skip_binary_props(props: &[PlyProp], body: &[u8], offset: &mut usize) -> Result<(), ScanError> {
    for prop in props {
        match prop {
            PlyProp::Scalar { kind, .. } => {
                let _skip = kind.read_f64_le(body, offset)?;
            }
            PlyProp::List { count, item, .. } => {
                let cnt = count.read_usize_le(body, offset)?;
                for _ in 0..cnt {
                    let _skip = item.read_f64_le(body, offset)?;
                }
            }
        }
    }
    Ok(())
}

fn parse_ply_binary_le(header: &PlyHeader, body: &[u8]) -> Result<ScanCloud, ScanError> {
    let mut offset = 0_usize;
    let mut verts = Vec::new();
    let mut tris = Vec::new();
    for elem in &header.elements {
        if elem.name == "vertex" {
            verts.reserve(elem.count);
            for _ in 0..elem.count {
                let (mut x, mut y, mut z) = (None, None, None);
                for prop in &elem.props {
                    match prop {
                        PlyProp::Scalar { kind, name } => {
                            let val = kind.read_f64_le(body, &mut offset)?;
                            match name.as_str() {
                                "x" => x = Some(val),
                                "y" => y = Some(val),
                                "z" => z = Some(val),
                                _ => {}
                            }
                        }
                        PlyProp::List { count, item, .. } => {
                            let cnt = count.read_usize_le(body, &mut offset)?;
                            for _ in 0..cnt {
                                let _skip = item.read_f64_le(body, &mut offset)?;
                            }
                        }
                    }
                }
                let (Some(x), Some(y), Some(z)) = (x, y, z) else {
                    return Err(bad_ply("binary PLY vertex missing x/y/z"));
                };
                verts.push([x, y, z]);
            }
        } else if elem.name == "face" {
            for _ in 0..elem.count {
                for prop in &elem.props {
                    match prop {
                        PlyProp::Scalar { kind, .. } => {
                            let _skip = kind.read_f64_le(body, &mut offset)?;
                        }
                        PlyProp::List { count, item, name } => {
                            let cnt = count.read_usize_le(body, &mut offset)?;
                            let mut indices = Vec::with_capacity(cnt);
                            for _ in 0..cnt {
                                indices.push(item.read_usize_le(body, &mut offset)?);
                            }
                            if name == "vertex_indices" || name == "vertex_index" {
                                push_face_fan(&verts, &indices, &mut tris)?;
                            }
                        }
                    }
                }
            }
        } else {
            for _ in 0..elem.count {
                skip_binary_props(&elem.props, body, &mut offset)?;
            }
        }
    }
    finish_ply_cloud(verts, tris)
}

fn finish_ply_cloud(verts: Vec<[f64; 3]>, tris: Vec<Triangle>) -> Result<ScanCloud, ScanError> {
    if !tris.is_empty() {
        Ok(ScanCloud::Mesh(tris))
    } else if !verts.is_empty() {
        Ok(ScanCloud::Points(verts))
    } else {
        Err(ScanError::EmptyMesh)
    }
}

pub(super) fn parse_ply(bytes: &[u8]) -> Result<ScanCloud, ScanError> {
    if bytes.is_empty() {
        return Err(ScanError::Empty);
    }
    let header = parse_ply_header(bytes)?;
    let body = bytes.get(header.body_offset..).unwrap_or_default();
    match header.encoding {
        PlyEncoding::Ascii => parse_ply_ascii(&header, body),
        PlyEncoding::BinaryLe => parse_ply_binary_le(&header, body),
    }
}
