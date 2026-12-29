#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub const EMPTY: Self = Self { start: 0, end: 0 };

    pub const fn new(start: u32, end: u32) -> Self {
        Self { start, end }
    }

    pub fn from_usize(start: usize, end: usize) -> Self {
        let s = u32::try_from(start).unwrap_or(u32::MAX);
        let e = u32::try_from(end).unwrap_or(u32::MAX);
        Self { start: s, end: e }
    }

    pub const fn len(self) -> u32 {
        self.end.saturating_sub(self.start)
    }

    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }

    pub const fn join(self, other: Self) -> Self {
        let start = if self.start <= other.start {
            self.start
        } else {
            other.start
        };
        let end = if self.end >= other.end {
            self.end
        } else {
            other.end
        };
        Self { start, end }
    }

    pub fn slice(self, source: &str) -> &str {
        let start = usize::try_from(self.start).unwrap_or(source.len());
        let end = usize::try_from(self.end).unwrap_or(source.len());
        source.get(start..end).unwrap_or("")
    }

    pub fn line_col(self, source: &str) -> (u32, u32) {
        let target = usize::try_from(self.start)
            .unwrap_or(source.len())
            .min(source.len());
        let prefix = source.get(..target).unwrap_or("");
        let mut line: u32 = 1;
        let mut col: u32 = 1;
        for ch in prefix.chars() {
            if ch == '\n' {
                line = line.saturating_add(1);
                col = 1;
            } else {
                col = col.saturating_add(1);
            }
        }
        (line, col)
    }
}
