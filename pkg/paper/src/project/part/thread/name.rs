use crate::lower::{Node, Value};

use crate::project::part::thread::table::{
    COARSE, INCH_MM, UNC_TPI, UNEF_TPI, UNF_TPI, lookup_npt, lookup_pipe, lookup_tpi,
};
use crate::project::part::thread::{MINOR, SAME, crest, number, shown};

const WHITWORTH_MINOR: f64 = 1.280_654;
const NPT_MINOR: f64 = 1.6;
const ACME_FINE_LIMIT: f64 = 2.54;
const ACME_FINE_CLEAR: f64 = 0.254;
const ACME_COARSE_CLEAR: f64 = 0.508;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ThreadSide {
    External,
    Internal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum UnifiedSeries {
    #[default]
    Unc,
    Unf,
    Unef,
}

impl UnifiedSeries {
    const fn code(self) -> &'static str {
        match self {
            Self::Unc => "UNC",
            Self::Unf => "UNF",
            Self::Unef => "UNEF",
        }
    }

    const fn table(self) -> &'static [(&'static str, f64)] {
        match self {
            Self::Unc => &UNC_TPI,
            Self::Unf => &UNF_TPI,
            Self::Unef => &UNEF_TPI,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NptSeries {
    #[default]
    Npt,
    Nptf,
}

impl NptSeries {
    const fn code(self) -> &'static str {
        match self {
            Self::Npt => "NPT",
            Self::Nptf => "NPTF",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ThreadKind {
    #[default]
    Metric,
    Trapezoid,
    PipeG,
    PipeR,
    PipeRp,
    PipeRc,
    Unified(UnifiedSeries),
    Npt(NptSeries),
    Acme,
}

impl ThreadKind {
    const fn is_iso_metric_class(self) -> bool {
        matches!(self, Self::Metric | Self::Trapezoid)
    }

    const fn is_pipe_or_inch(self) -> bool {
        !self.is_iso_metric_class()
    }

    const fn prefix(self) -> Option<&'static str> {
        match self {
            Self::PipeG => Some("G"),
            Self::PipeRp => Some("Rp"),
            Self::PipeRc => Some("Rc"),
            Self::PipeR => Some("R"),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Name {
    pub(crate) kind: ThreadKind,
    pub(crate) steep: bool,
    pub(crate) wide: f64,
    pub(crate) pitch: Option<f64>,
    pub(crate) starts: u8,
    pub(crate) left: bool,
    pub(crate) full: bool,
    pub(crate) class: Option<String>,
    raw: Option<String>,
}

fn positive(text: &str) -> Option<f64> {
    text.parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value > 0.0)
}

fn starts(lead: f64, pitch: f64) -> Option<u8> {
    (1..=12_u8).find(|count| f64::from(*count).mul_add(-pitch, lead).abs() < SAME)
}

pub(crate) fn left(text: &str) -> Option<bool> {
    match text.trim().to_ascii_uppercase().as_str() {
        "LH" | "LEFT" => Some(true),
        "RH" | "RIGHT" => Some(false),
        _ => None,
    }
}

fn grade(text: &str) -> Option<(char, &str)> {
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = text.get(digits..)?;
    let letters = rest.len()
        - rest
            .trim_start_matches(|c: char| c.is_ascii_alphabetic())
            .len();
    let sound = (1..3).contains(&digits) && (1..3).contains(&letters);
    let first = rest.chars().next().filter(|_| sound)?;
    Some((first, rest.get(letters..)?))
}

fn unified_class(text: &str) -> bool {
    matches!(
        text.to_ascii_uppercase().as_str(),
        "1A" | "2A" | "3A" | "1B" | "2B" | "3B"
    )
}

fn acme_class(text: &str) -> bool {
    matches!(
        text.to_ascii_uppercase().as_str(),
        "2G" | "3G" | "4G" | "2C" | "3C" | "4C"
    )
}

fn pipe_class(text: &str) -> bool {
    matches!(text.to_ascii_uppercase().as_str(), "A" | "B")
}

pub(crate) fn inside(text: &str) -> Option<bool> {
    match text.to_ascii_uppercase().as_str() {
        "1A" | "2A" | "3A" => return Some(false),
        "1B" | "2B" | "3B" => return Some(true),
        _ => {}
    }
    let (first, rest) = grade(text)?;
    let big = first.is_ascii_uppercase();
    let second = if rest.is_empty() {
        first
    } else {
        grade(rest).filter(|(_, end)| end.is_empty())?.0
    };
    (second.is_ascii_uppercase() == big).then_some(big)
}

fn parse_fraction(text: &str) -> Option<f64> {
    let (num, den) = text.split_once('/')?;
    let (num, den) = (positive(num)?, positive(den)?);
    Some(num / den)
}

fn parse_inch_size(text: &str) -> Option<(f64, String)> {
    let compact = text.trim().replace(' ', "-");
    if let Some(num) = compact.strip_prefix('#') {
        let gauge = num.parse::<u32>().ok()?;
        if gauge > 12 {
            return None;
        }
        let inches = 0.013f64.mul_add(f64::from(gauge), 0.060);
        return Some((inches * INCH_MM, format!("#{gauge}")));
    }
    if let Some((whole, frac)) = compact.split_once('-') {
        let whole_val = positive(whole)?;
        let frac_val = parse_fraction(frac)?;
        let canonical = format!("{whole}-{frac}");
        return Some(((whole_val + frac_val) * INCH_MM, canonical));
    }
    if compact.contains('/') {
        return Some((parse_fraction(&compact)? * INCH_MM, compact));
    }
    Some((positive(&compact)? * INCH_MM, compact))
}

fn split_size_tpi(text: &str) -> (String, Option<f64>) {
    let trimmed = text.trim().replace(' ', "-");
    if let Some((head, tail)) = trimmed.rsplit_once('-')
        && !tail.contains('/')
        && let Some(tpi) = positive(tail)
    {
        return (head.to_owned(), Some(tpi));
    }
    (trimmed, None)
}

fn parse_modifiers(
    rest: &str,
    accept_class: impl Fn(&str) -> bool,
) -> Option<(Option<String>, bool)> {
    let mut class = None;
    let mut is_left = false;
    for raw in rest.split(['-', ' ']).filter(|s| !s.is_empty()) {
        if let Some(way) = left(raw) {
            is_left |= way;
        } else if accept_class(raw) && class.is_none() {
            class = Some(raw.to_owned());
        } else {
            return None;
        }
    }
    Some((class, is_left))
}

fn read_pipe(text: &str) -> Option<Name> {
    let (kind, rest) = if let Some(rest) = text.strip_prefix("Rp") {
        (ThreadKind::PipeRp, rest)
    } else if let Some(rest) = text.strip_prefix("Rc") {
        (ThreadKind::PipeRc, rest)
    } else if let Some(rest) = text.strip_prefix('R') {
        (ThreadKind::PipeR, rest)
    } else {
        let rest = text.strip_prefix('G')?;
        (ThreadKind::PipeG, rest)
    };
    let rest = rest.trim_start();
    let mut tokens = rest.split('-').filter(|s| !s.is_empty());
    let first = tokens.next()?.trim();
    let (size_part, tail_start) = match first.split_once(' ') {
        Some((whole, next)) if next.contains('/') => (
            format!("{whole}-{next}"),
            tokens.collect::<Vec<_>>().join("-"),
        ),
        Some((head, mod_first)) => {
            let mut mods = vec![mod_first];
            mods.extend(tokens);
            (head.to_owned(), mods.join("-"))
        }
        None => {
            let remaining: Vec<&str> = tokens.collect();
            if let Some(second) = remaining.first()
                && second.contains('/')
            {
                let mods = remaining.get(1..).unwrap_or_default().join("-");
                (format!("{first}-{second}"), mods)
            } else {
                (first.to_owned(), remaining.join("-"))
            }
        }
    };
    let (wide, tpi) = lookup_pipe(&size_part)?;
    let (class, is_left) = parse_modifiers(&tail_start, pipe_class)?;
    let pitch = INCH_MM / tpi;
    let prefix = kind.prefix()?;
    Some(Name {
        kind,
        steep: false,
        wide,
        pitch: Some(pitch),
        starts: 1,
        left: is_left,
        full: true,
        class,
        raw: Some(format!("{prefix}{size_part}")),
    })
}

fn find_keyword<'a>(
    text: &'a str,
    keywords: &[&'static str],
) -> Option<(&'a str, &'static str, &'a str)> {
    let upper = text.to_ascii_uppercase();
    for &kw in keywords {
        let mut offset = 0;
        while let Some(pos) = upper.get(offset..).and_then(|s| s.find(kw)) {
            let start = offset + pos;
            let end = start + kw.len();
            let after_ok = upper
                .as_bytes()
                .get(end)
                .is_none_or(|b| matches!(b, b' ' | b'-'));
            let before_ok = start == 0
                || upper
                    .as_bytes()
                    .get(start - 1)
                    .is_some_and(|b| matches!(b, b' ' | b'-' | b'0'..=b'9'));
            if before_ok && after_ok {
                let before = text.get(..start)?.trim_end_matches([' ', '-']);
                let after = text.get(end..)?.trim_start_matches([' ', '-']);
                return Some((before, kw, after));
            }
            offset = end;
        }
    }
    None
}

fn read_unified(text: &str) -> Option<Name> {
    let (before, kw, after) = find_keyword(text, &["UNEF", "UNF", "UNC"])?;
    let series = match kw {
        "UNEF" => UnifiedSeries::Unef,
        "UNF" => UnifiedSeries::Unf,
        _ => UnifiedSeries::Unc,
    };
    let (size_key, explicit_tpi) = split_size_tpi(before);
    let (wide, canonical_size) = parse_inch_size(&size_key)?;
    let tpi = explicit_tpi.or_else(|| lookup_tpi(series.table(), &canonical_size))?;
    let pitch = INCH_MM / tpi;
    if wide <= pitch {
        return None;
    }
    let (class, is_left) = parse_modifiers(after, unified_class)?;
    let raw = if explicit_tpi.is_some() {
        format!("{canonical_size}-{} {}", shown(tpi), series.code())
    } else {
        format!("{canonical_size} {}", series.code())
    };
    Some(Name {
        kind: ThreadKind::Unified(series),
        steep: false,
        wide,
        pitch: Some(pitch),
        starts: 1,
        left: is_left,
        full: true,
        class,
        raw: Some(raw),
    })
}

fn read_npt(text: &str) -> Option<Name> {
    let (before, kw, after) = find_keyword(text, &["NPTF", "NPT"])?;
    let series = if kw == "NPTF" {
        NptSeries::Nptf
    } else {
        NptSeries::Npt
    };
    let (size_key, explicit_tpi) = split_size_tpi(before);
    let (wide, std_tpi) = lookup_npt(&size_key)?;
    let tpi = explicit_tpi.unwrap_or(std_tpi);
    let pitch = INCH_MM / tpi;
    if wide <= 2.0 * pitch {
        return None;
    }
    let (class, is_left) = parse_modifiers(after, |_| false)?;
    let raw = if explicit_tpi.is_some() {
        format!("{size_key}-{} {}", shown(tpi), series.code())
    } else {
        format!("{size_key} {}", series.code())
    };
    Some(Name {
        kind: ThreadKind::Npt(series),
        steep: false,
        wide,
        pitch: Some(pitch),
        starts: 1,
        left: is_left,
        full: true,
        class,
        raw: Some(raw),
    })
}

fn read_acme(text: &str) -> Option<Name> {
    let (before, _, after) = find_keyword(text, &["ACME"])?;
    let (spec, mod_text) = if !before.is_empty() {
        (before, after)
    } else {
        let mut cut = after.len();
        let mut segs = after.split([' ', '-']).peekable();
        let mut seen_tpi = false;
        let mut offset = 0;
        while let Some(seg) = segs.next() {
            let end = offset + seg.len();
            if seen_tpi && (left(seg).is_some() || acme_class(seg)) {
                cut = offset.saturating_sub(1);
                break;
            }
            if !seg.contains('/')
                && positive(seg).is_some()
                && !segs.peek().is_some_and(|p| p.contains('/'))
            {
                seen_tpi = true;
            }
            offset = end + 1;
            cut = end;
        }
        (
            after.get(..cut)?.trim_end_matches([' ', '-']),
            after.get(cut..)?.trim_start_matches([' ', '-']),
        )
    };
    let (size_key, explicit_tpi) = split_size_tpi(spec);
    let tpi = explicit_tpi?;
    let (wide, canonical_size) = parse_inch_size(&size_key)?;
    let pitch = INCH_MM / tpi;
    if wide <= 2.0 * pitch {
        return None;
    }
    let (class, is_left) = parse_modifiers(mod_text, acme_class)?;
    let raw = format!("{canonical_size}-{} ACME", shown(tpi));
    Some(Name {
        kind: ThreadKind::Acme,
        steep: true,
        wide,
        pitch: Some(pitch),
        starts: 1,
        left: is_left,
        full: true,
        class,
        raw: Some(raw),
    })
}

impl Name {
    pub(crate) fn read(size: &str) -> Option<Self> {
        let trimmed = size.trim();
        if let Some(pipe) = read_pipe(trimmed) {
            return Some(pipe);
        }
        if let Some(acme) = read_acme(trimmed) {
            return Some(acme);
        }
        if let Some(npt) = read_npt(trimmed) {
            return Some(npt);
        }
        if let Some(unified) = read_unified(trimmed) {
            return Some(unified);
        }
        let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
        let (steep, rest) = match compact.strip_prefix("Tr") {
            Some(rest) => (true, rest),
            None => (false, compact.strip_prefix('M')?),
        };
        let mut words = rest.split('-');
        let body = words.next()?;
        let mut out = Self {
            kind: if steep {
                ThreadKind::Trapezoid
            } else {
                ThreadKind::Metric
            },
            steep,
            starts: 1,
            ..Self::default()
        };
        let body = body.strip_suffix("LH").map_or(body, |body| {
            out.left = true;
            body
        });
        for word in words {
            match left(word) {
                Some(way) => out.left |= way,
                None if grade(word).is_some() && out.class.is_none() => {
                    out.class = Some(word.to_owned());
                }
                None => return None,
            }
        }
        let Some((wide, rest)) = body.split_once(['x', 'X', '\u{d7}']) else {
            out.wide = positive(body)?;
            return (!steep).then_some(out);
        };
        out.wide = positive(wide)?;
        let rest = rest.replace(['(', ')'], "");
        let rest = rest.strip_prefix("Ph").unwrap_or(&rest);
        let pitch = if let Some((lead, pitch)) = rest.split_once('P') {
            let pitch = positive(pitch)?;
            out.starts = starts(positive(lead)?, pitch)?;
            pitch
        } else {
            positive(rest)?
        };
        out.pitch = Some(pitch);
        out.full = true;
        let least = if steep { 2.0 * pitch } else { pitch };
        (out.wide > least).then_some(out)
    }

    pub(crate) fn hinted(mut self, hint: &Value) -> Result<Self, String> {
        let field = |name: &str| hint.field(name);
        let measure = |name: &str| field(name).and_then(Value::number).map(|q| q.base);
        let text = |name: &str| {
            let own = field(name).and_then(Value::text).map(str::trim);
            own.filter(|text| !text.is_empty())
        };
        self.pitch = measure("pitch").or(self.pitch);
        self.full = self.pitch.is_some();
        if let Some(count) = measure("starts") {
            let known = (1..=12_u8).find(|own| (f64::from(*own) - count).abs() < SAME);
            self.starts = known.ok_or("`starts` is a whole number from 1 to 12")?;
        }
        if let Some(hand) = text("hand") {
            self.left = left(hand).ok_or("`hand` is \"left\" or \"right\"")?;
        }
        if let Some(class) = text("class") {
            self.class = Some(class.to_owned());
        }
        Ok(self)
    }

    pub(crate) fn declared(mut self, node: &Node) -> Self {
        let hand = node.fact("hand").and_then(Value::text);
        self.left |= hand.and_then(left).unwrap_or(false);
        self.pitch = number(node, "pitch").or(self.pitch);
        self
    }

    pub(crate) fn coarse(&self) -> Option<&'static (f64, f64, f64)> {
        let known = COARSE.iter();
        let mut known = known.filter(|row| (row.0 - self.wide).abs() < SAME);
        known
            .next()
            .filter(|_| matches!(self.kind, ThreadKind::Metric))
    }

    pub(crate) fn minor(&self, pitch: f64, side: ThreadSide) -> f64 {
        match self.kind {
            ThreadKind::Metric | ThreadKind::Unified(_) => MINOR.mul_add(-pitch, self.wide),
            ThreadKind::Trapezoid if side == ThreadSide::Internal => self.wide - pitch,
            ThreadKind::Trapezoid => 2.0f64.mul_add(-crest(pitch), self.wide - pitch),
            ThreadKind::PipeG | ThreadKind::PipeR | ThreadKind::PipeRp | ThreadKind::PipeRc => {
                WHITWORTH_MINOR.mul_add(-pitch, self.wide)
            }
            ThreadKind::Npt(_) => NPT_MINOR.mul_add(-pitch, self.wide),
            ThreadKind::Acme if side == ThreadSide::Internal => self.wide - pitch,
            ThreadKind::Acme => {
                let clear = if pitch <= ACME_FINE_LIMIT + SAME {
                    ACME_FINE_CLEAR
                } else {
                    ACME_COARSE_CLEAR
                };
                2.0f64.mul_add(-clear, self.wide - pitch)
            }
        }
    }

    pub(crate) fn checks_iso_class(&self) -> bool {
        self.kind.is_iso_metric_class() || matches!(self.kind, ThreadKind::Unified(_))
    }

    pub(crate) fn drill(&self, pitch: f64) -> f64 {
        if self.kind.is_pipe_or_inch() {
            return self.minor(pitch, ThreadSide::Internal);
        }
        let known = self.coarse().filter(|row| (row.1 - pitch).abs() < SAME);
        known.map_or(self.wide - pitch, |row| row.2)
    }

    pub(crate) fn write(&self, pitch: f64) -> String {
        if let Some(raw) = &self.raw {
            let mut out = raw.clone();
            if let Some(class) = &self.class {
                out = format!("{out}-{class}");
            }
            if self.left {
                out = format!("{out}-LH");
            }
            return out;
        }
        let (wide, step) = (shown(self.wide), shown(pitch));
        let lead = shown(pitch * f64::from(self.starts));
        let fine = self.coarse().is_none_or(|row| (row.1 - pitch).abs() > SAME);
        let class = self.class.as_deref();
        let class = class.map_or_else(String::new, |class| format!("-{class}"));
        if self.steep {
            let step = if self.starts > 1 {
                format!("{lead}P{step}")
            } else {
                step
            };
            let hand = if self.left { "LH" } else { "" };
            return format!("Tr{wide}x{step}{hand}{class}");
        }
        let step = if self.starts > 1 {
            format!("xPh{lead}P{step}")
        } else if fine || self.full {
            format!("x{step}")
        } else {
            String::new()
        };
        let hand = if self.left { "-LH" } else { "" };
        format!("M{wide}{step}{class}{hand}")
    }
}
