use std::collections::BTreeMap;
use std::ops::Range;

use super::{Text, hex, refers};

pub(in crate::change) struct Lines {
    entities: Range<usize>,
    spans: BTreeMap<u64, Range<usize>>,
}

impl Lines {
    pub(in crate::change) fn index(bytes: &[u8]) -> Option<Self> {
        let text = Text::read(bytes).ok()?;
        let start = text
            .records
            .iter()
            .find(|record| text.home_name(record) == "ENTITIES")?
            .span_start;
        let entities = start..text.end_at("ENTITIES")?;
        let mut spans = BTreeMap::new();
        for (idx, record) in text.records.iter().enumerate() {
            let inside = text.home_name(record) == "ENTITIES";
            if entities.contains(&record.span_start) != inside {
                return None;
            }
            let Some(handle) = record.handle else {
                continue;
            };
            if text.handle_map.get(handle) != Some(idx) {
                return None;
            }
            if !inside || text.kind_bytes(record) != b"LINE" {
                continue;
            }
            let codes = text.raw_tags(record).iter().map(|tag| tag.code);
            if codes.eq([0, 5, 330, 100, 8, 100, 10, 20, 30, 11, 21, 31]) {
                spans.insert(handle, record.span_start..record.span_end);
            }
        }
        for tag in &text.tags {
            if refers(tag.code)
                && !matches!(tag.code, 5 | 105)
                && let Some(handle) = hex(text.val_of(*tag))
            {
                spans.remove(&handle);
            }
        }
        Some(Self { entities, spans })
    }

    pub(in crate::change) fn single(
        &self,
        source: &[u8],
        previous: u64,
        handle: u64,
    ) -> Option<Vec<u8>> {
        self.spans.get(&previous)?;
        let span = self.spans.get(&handle)?;
        let omitted = self.entities.len().checked_sub(span.len())?;
        if omitted <= source.len().checked_sub(omitted)? {
            return None;
        }
        Some(
            [
                source.get(..self.entities.start)?,
                source.get(span.clone())?,
                source.get(self.entities.end..)?,
            ]
            .concat(),
        )
    }
}
