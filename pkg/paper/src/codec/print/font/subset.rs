use std::collections::BTreeSet;

use crate::codec::print::font::DATA;

const RECORD: usize = 16;

fn half(data: &[u8], at: usize) -> Option<usize> {
    let bytes = data.get(at..at.checked_add(2)?)?;
    Some(usize::from(u16::from_be_bytes(bytes.try_into().ok()?)))
}

fn whole(data: &[u8], at: usize) -> Option<usize> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    usize::try_from(u32::from_be_bytes(bytes.try_into().ok()?)).ok()
}

fn sum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0, |sum, part| {
        let word = part.iter().chain([0, 0, 0].iter()).take(4);
        sum.wrapping_add(word.fold(0, |word, byte| (word << 8) | u32::from(*byte)))
    })
}

fn tables() -> Option<Vec<(&'static [u8], &'static [u8])>> {
    (0..half(DATA, 4)?)
        .map(|index| {
            let at = 12 + index * RECORD;
            let (start, long) = (whole(DATA, at + 8)?, whole(DATA, at + 12)?);
            Some((DATA.get(at..at + 4)?, DATA.get(start..start.checked_add(long)?)?))
        })
        .collect()
}

fn kept(used: &BTreeSet<u16>) -> Option<Vec<u8>> {
    let tables = tables()?;
    let find = |name: &[u8]| tables.iter().find(|(tag, _)| *tag == name).map(|(_, data)| *data);
    let (loca, glyf) = (find(b"loca")?, find(b"glyf")?);
    let long = half(find(b"head")?, 50)? == 1;
    let count = half(find(b"maxp")?, 4)?;
    let spot = |index: usize| {
        if long {
            whole(loca, 4 * index)
        } else {
            half(loca, 2 * index).map(|at| 2 * at)
        }
    };
    let (mut shapes, mut places) = (Vec::new(), Vec::new());
    for index in 0..=count {
        if long {
            places.extend(u32::try_from(shapes.len()).ok()?.to_be_bytes());
        } else {
            places.extend(u16::try_from(shapes.len() / 2).ok()?.to_be_bytes());
        }
        let wanted = index == 0 || u16::try_from(index).is_ok_and(|id| used.contains(&id));
        if index < count && wanted {
            shapes.extend(glyf.get(spot(index)?..spot(index + 1)?)?);
        }
    }
    let mut out = DATA.get(..12)?.to_vec();
    let mut start = 12 + tables.len() * RECORD;
    let mut body = Vec::new();
    for (tag, data) in &tables {
        let data = match *tag {
            b"loca" => places.as_slice(),
            b"glyf" => shapes.as_slice(),
            _ => data,
        };
        out.extend(*tag);
        out.extend(sum(data).to_be_bytes());
        out.extend(u32::try_from(start).ok()?.to_be_bytes());
        out.extend(u32::try_from(data.len()).ok()?.to_be_bytes());
        body.extend(data);
        body.resize(body.len().next_multiple_of(4), 0);
        start = 12 + tables.len() * RECORD + body.len();
    }
    out.extend(body);
    Some(out)
}

pub(crate) fn subset(used: &BTreeSet<u16>) -> Vec<u8> {
    kept(used).unwrap_or_else(|| DATA.to_vec())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{DATA, subset};
    use ttf_parser::Face;

    #[test]
    fn a_subset_keeps_the_used_letters_and_every_width() {
        let whole = Face::parse(DATA, 0).ok();
        let id = whole.as_ref().and_then(|face| face.glyph_index('\u{1ea5}'));
        let other = whole.as_ref().and_then(|face| face.glyph_index('Q'));
        let less = subset(&id.iter().map(|id| id.0).collect::<BTreeSet<_>>());
        assert!(less.len() < DATA.len() / 4);
        let face = Face::parse(&less, 0).ok();
        let face = face.as_ref();
        assert!(id.is_some() && face.zip(id).and_then(|(face, id)| face.glyph_bounding_box(id)).is_some());
        assert!(face.zip(other).and_then(|(face, id)| face.glyph_bounding_box(id)).is_none());
        assert_eq!(
            face.zip(other).and_then(|(face, id)| face.glyph_hor_advance(id)),
            whole.as_ref().zip(other).and_then(|(face, id)| face.glyph_hor_advance(id))
        );
    }
}
