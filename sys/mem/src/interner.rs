use crate::error::MemError;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;
const INITIAL_TABLE_LEN: usize = 16;

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct Sym(u32);

impl Sym {
    #[must_use]
    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
struct Span {
    start: u32,
    len: u32,
}

#[derive(Debug, Clone)]
pub struct Interner {
    buf: String,
    spans: Vec<Span>,
    table: Vec<u32>,
}

fn hash_str(text: &str) -> u64 {
    let mut h = FNV_OFFSET;
    for byte in text.bytes() {
        h ^= u64::from(byte);
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

fn span_slice(buf: &str, span: Span) -> Option<&str> {
    let start = usize::try_from(span.start).ok()?;
    let len = usize::try_from(span.len).ok()?;
    let end = start.checked_add(len)?;
    buf.get(start..end)
}

fn table_index(hash: u64, table_len: usize) -> Option<usize> {
    if table_len == 0 {
        return None;
    }
    let len_u64 = u64::try_from(table_len).ok()?;
    usize::try_from(hash % len_u64).ok()
}

impl Interner {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            buf: String::new(),
            spans: Vec::new(),
            table: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_capacity(strings: usize, bytes: usize) -> Self {
        let table_len = strings
            .saturating_mul(2)
            .max(INITIAL_TABLE_LEN)
            .checked_next_power_of_two()
            .unwrap_or(INITIAL_TABLE_LEN);
        Self {
            buf: String::with_capacity(bytes),
            spans: Vec::with_capacity(strings),
            table: vec![0; table_len],
        }
    }

    pub fn intern(&mut self, text: &str) -> Result<Sym, MemError> {
        if let Some(existing) = self.lookup(text) {
            return Ok(existing);
        }

        let next_raw = u32::try_from(self.spans.len()).map_err(|_err| MemError::InternerFull {
            limit: u32::MAX - 1,
        })?;
        if next_raw >= u32::MAX - 1 {
            return Err(MemError::InternerFull {
                limit: u32::MAX - 1,
            });
        }

        let start = u32::try_from(self.buf.len()).map_err(|_err| MemError::InternerBytesFull {
            limit: u32::MAX,
        })?;
        let text_len =
            u32::try_from(text.len()).map_err(|_err| MemError::InternerBytesFull {
                limit: u32::MAX,
            })?;
        let _end = start
            .checked_add(text_len)
            .ok_or(MemError::InternerBytesFull { limit: u32::MAX })?;

        if self.needs_grow() {
            self.grow()?;
        }

        self.buf.push_str(text);
        self.spans.push(Span {
            start,
            len: text_len,
        });
        let sym = Sym(next_raw);
        let entry = next_raw.checked_add(1).ok_or(MemError::InternerFull {
            limit: u32::MAX - 1,
        })?;
        self.insert_entry(hash_str(text), entry)?;
        Ok(sym)
    }

    #[must_use]
    pub fn lookup(&self, text: &str) -> Option<Sym> {
        if self.table.is_empty() {
            return None;
        }
        let table_len = self.table.len();
        let start_slot = table_index(hash_str(text), table_len)?;
        for offset in 0..table_len {
            let slot = (start_slot + offset) % table_len;
            let entry = *self.table.get(slot)?;
            if entry == 0 {
                return None;
            }
            let raw = entry.checked_sub(1)?;
            let idx = usize::try_from(raw).ok()?;
            let span = *self.spans.get(idx)?;
            if span_slice(&self.buf, span) == Some(text) {
                return Some(Sym(raw));
            }
        }
        None
    }

    #[must_use]
    pub fn resolve(&self, sym: Sym) -> Option<&str> {
        let idx = usize::try_from(sym.0).ok()?;
        let span = *self.spans.get(idx)?;
        span_slice(&self.buf, span)
    }

    pub fn resolve_checked(&self, sym: Sym) -> Result<&str, MemError> {
        self.resolve(sym).ok_or(MemError::InvalidSym { raw: sym.0 })
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.spans.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    #[must_use]
    pub fn byte_len(&self) -> usize {
        self.buf.len()
    }

    #[must_use]
    pub fn as_flat_str(&self) -> &str {
        &self.buf
    }

    pub fn clear(&mut self) {
        self.buf.clear();
        self.spans.clear();
        self.table.fill(0);
    }

    fn needs_grow(&self) -> bool {
        if self.table.is_empty() {
            return true;
        }
        let next_count = self.spans.len().saturating_add(1);
        next_count.saturating_mul(10) >= self.table.len().saturating_mul(7)
    }

    fn grow(&mut self) -> Result<(), MemError> {
        let new_len = if self.table.is_empty() {
            INITIAL_TABLE_LEN
        } else {
            self.table
                .len()
                .checked_mul(2)
                .ok_or(MemError::IndexOverflow)?
        };
        let mut next_table = vec![0_u32; new_len];
        for (idx, span) in self.spans.iter().enumerate() {
            let text = span_slice(&self.buf, *span).ok_or(MemError::IndexOverflow)?;
            let raw = u32::try_from(idx).map_err(|_err| MemError::IndexOverflow)?;
            let entry = raw.checked_add(1).ok_or(MemError::IndexOverflow)?;
            let start_slot =
                table_index(hash_str(text), new_len).ok_or(MemError::IndexOverflow)?;
            for offset in 0..new_len {
                let slot = (start_slot + offset) % new_len;
                let cell = next_table
                    .get_mut(slot)
                    .ok_or(MemError::IndexOverflow)?;
                if *cell == 0 {
                    *cell = entry;
                    break;
                }
            }
        }
        self.table = next_table;
        Ok(())
    }

    fn insert_entry(&mut self, hash: u64, entry: u32) -> Result<(), MemError> {
        let table_len = self.table.len();
        let start_slot = table_index(hash, table_len).ok_or(MemError::IndexOverflow)?;
        for offset in 0..table_len {
            let slot = (start_slot + offset) % table_len;
            let cell = self.table.get_mut(slot).ok_or(MemError::IndexOverflow)?;
            if *cell == 0 {
                *cell = entry;
                return Ok(());
            }
        }
        Err(MemError::IndexOverflow)
    }
}

impl Default for Interner {
    fn default() -> Self {
        Self::new()
    }
}
