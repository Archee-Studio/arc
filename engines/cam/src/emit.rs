use std::fmt::Write as _;

use crate::steps::{StepKind, StockEnvelope, Target, ToolpathError, Workingstep};

pub const DEFAULT_TARGET_JSON: &str = include_str!("../tables/targets.json");

const DIGITS2: &[u8; 200] = b"00010203040506070809101112131415161718192021222324252627282930313233343536373839404142434445464748495051525354555657585960616263646566676869707172737475767778798081828384858687888990919293949596979899";
const FIXED6_MAX_ABS: f64 = 4_000_000_000_000.0;
const FIXED6_SCALE: f64 = 1_000_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CoolantMode {
    #[default]
    Off,
    Mist,
    Flood,
}

impl CoolantMode {
    #[must_use]
    pub const fn code(self) -> Option<&'static str> {
        match self {
            Self::Off => None,
            Self::Mist => Some("M7"),
            Self::Flood => Some("M8"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorkOffset {
    #[default]
    G54,
    G55,
    G56,
    G57,
    G58,
    G59,
}

impl WorkOffset {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::G54 => "G54",
            Self::G55 => "G55",
            Self::G56 => "G56",
            Self::G57 => "G57",
            Self::G58 => "G58",
            Self::G59 => "G59",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArcTurn {
    Cw,
    Ccw,
}

impl ArcTurn {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cw => "G2",
            Self::Ccw => "G3",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProgramOptions {
    pub program_number: Option<u32>,
    pub title: Option<String>,
    pub work_offset: Option<WorkOffset>,
    pub coolant: CoolantMode,
    pub line_numbers: bool,
    pub optional_stop: bool,
    pub suppress_redundant_tool_change: bool,
}

#[derive(Clone, Copy)]
enum LineNumbering {
    Off,
    On,
}

struct InvariantCoord {
    buf: String,
}

impl InvariantCoord {
    fn new(value: f64) -> Self {
        let mut buf = String::with_capacity(24);
        push_fixed6(&mut buf, value).unwrap_or(());
        Self { buf }
    }

    fn push_into(&self, out: &mut String) {
        out.push_str(self.buf.as_str());
    }
}

#[inline]
fn exact_u64(x: f64) -> Option<u64> {
    let bits = x.to_bits();
    let raw_exp = (bits >> 52) & 0x7ff;
    if raw_exp == 0 {
        return (bits == 0).then_some(0);
    }
    if !(1023..=1075).contains(&raw_exp) {
        return None;
    }
    let exp = raw_exp - 1023;
    let mant = (1u64 << 52) | (bits & ((1u64 << 52) - 1));
    let shift = 52 - exp;
    if shift > 0 && (mant & ((1u64 << shift) - 1)) != 0 {
        return None;
    }
    Some(mant >> shift)
}

fn push_u32(out: &mut String, mut value: u32) {
    if value == 0 {
        out.push('0');
        return;
    }
    let mut buf = [0u8; 10];
    let mut pos = buf.len();
    for slot in buf.iter_mut().rev() {
        if value == 0 {
            break;
        }
        *slot = b'0' + u8::try_from(value % 10).unwrap_or(0);
        value /= 10;
        pos = pos.saturating_sub(1);
    }
    if let Some(slice) = buf.get(pos..)
        && let Ok(s) = std::str::from_utf8(slice)
    {
        out.push_str(s);
    }
}

#[inline]
fn push_fixed6_stack(out: &mut String, value: f64) -> Option<()> {
    let clean = clean_zero(value);
    if !clean.is_finite() || clean.abs() >= 4_000_000_000.0 || clean.abs() >= FIXED6_MAX_ABS {
        return None;
    }
    let neg = clean.is_sign_negative();
    let abs_val = if neg { -clean } else { clean };
    let scaled = abs_val * FIXED6_SCALE;
    let rounded = scaled.round_ties_even();
    if (scaled - rounded).abs() >= 0.499 {
        return None;
    }
    let total = exact_u64(rounded)?;
    let mut whole = total / 1_000_000;
    let frac = usize::try_from(total % 1_000_000).ok()?;
    let mut buf = [0u8; 32];
    let mut pos = buf.len();
    let mut rev = buf.iter_mut().rev();
    let f0 = (frac / 10_000) * 2;
    let f1 = ((frac / 100) % 100) * 2;
    let f2 = (frac % 100) * 2;
    for pair in [f2, f1, f0] {
        let (Some(lo_dst), Some(hi_dst)) = (rev.next(), rev.next()) else {
            return None;
        };
        let (Some(&hi), Some(&lo)) = (DIGITS2.get(pair), DIGITS2.get(pair + 1)) else {
            return None;
        };
        *lo_dst = lo;
        *hi_dst = hi;
        pos -= 2;
    }
    *rev.next()? = b'.';
    pos -= 1;
    if whole == 0 {
        *rev.next()? = b'0';
        pos -= 1;
    } else {
        while whole > 0 {
            *rev.next()? = b'0' + u8::try_from(whole % 10).unwrap_or(0);
            whole /= 10;
            pos -= 1;
        }
    }
    if neg {
        *rev.next()? = b'-';
        pos -= 1;
    }
    out.push_str(std::str::from_utf8(buf.get(pos..)?).ok()?);
    Some(())
}

#[cold]
fn push_fixed6_slow(out: &mut String, value: f64) -> std::fmt::Result {
    write!(out, "{:.6}", clean_zero(value))
}

#[inline]
fn push_fixed6(out: &mut String, value: f64) -> std::fmt::Result {
    if push_fixed6_stack(out, value).is_some() {
        return Ok(());
    }
    push_fixed6_slow(out, value)
}

pub fn default_target() -> Result<Target, ToolpathError> {
    parse_target(DEFAULT_TARGET_JSON)
}

pub fn parse_target(text: &str) -> Result<Target, ToolpathError> {
    let target: Target =
        serde_json::from_str(text).map_err(|error| ToolpathError::Json(error.to_string()))?;
    target.validate()?;
    Ok(target)
}

#[must_use]
pub fn sanitize_comment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_space = true;
    for ch in raw.chars() {
        let mapped = match ch {
            '(' | ')' | ';' | '%' => continue,
            c if c.is_control() || c.is_whitespace() => ' ',
            c => c,
        };
        if mapped == ' ' {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(mapped);
            last_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn clean_zero(value: f64) -> f64 {
    value + 0.0
}

fn cycle_code(kind: StepKind, target: &Target) -> &'static str {
    match kind {
        StepKind::Drill => target.drill_cycle.as_str(),
        StepKind::Chamfer => target.chamfer_cycle.as_str(),
        StepKind::Tap => target.tap_cycle.as_str(),
    }
}

fn write_gcode(
    out: &mut String,
    steps: &[Workingstep],
    stock: &StockEnvelope,
    target: &Target,
) -> std::fmt::Result {
    let mut safe_str = String::with_capacity(24);
    push_fixed6(&mut safe_str, stock.top + target.clearance)?;
    let mut z_safe_m5 = String::with_capacity(40);
    z_safe_m5.push_str("\nG80\nG0 Z");
    z_safe_m5.push_str(&safe_str);
    z_safe_m5.push_str("\nM5\n");
    let mut z_safe_nl = String::with_capacity(32);
    z_safe_nl.push_str(" Z");
    z_safe_nl.push_str(&safe_str);
    z_safe_nl.push('\n');
    let mut r_retract_f = String::with_capacity(32);
    r_retract_f.push_str(" R");
    push_fixed6(&mut r_retract_f, stock.top + target.retract)?;
    r_retract_f.push_str(" F");
    out.push_str("G21 G17 G90 G94 G40 G49 G80\nG0 Z");
    out.push_str(&safe_str);
    out.push('\n');
    for step in steps {
        let cycle = cycle_code(step.kind, target);
        out.push('T');
        push_u32(out, step.tool.number);
        out.push_str(" M6\nG0 X");
        push_fixed6(out, step.x)?;
        out.push_str(" Y");
        push_fixed6(out, step.y)?;
        out.push_str("\nG43 H");
        push_u32(out, step.tool.number);
        out.push_str(&z_safe_nl);
        out.push('S');
        push_u32(out, step.tool.rpm);
        out.push_str(" M3\n");
        if step.kind == StepKind::Tap
            && let Some(sync) = target.sync_tap
        {
            out.push_str(sync.as_str());
            out.push_str(" S");
            push_u32(out, step.tool.rpm);
            out.push('\n');
        }
        out.push_str("G98 ");
        out.push_str(cycle);
        out.push_str(" Z");
        push_fixed6(out, stock.top - step.depth)?;
        out.push_str(&r_retract_f);
        push_fixed6(out, step.feed)?;
        out.push_str(&z_safe_m5);
    }
    out.push_str("M30\n");
    Ok(())
}

struct BlockWriter<'a> {
    out: &'a mut String,
    numbering: LineNumbering,
    next_line: u32,
}

impl<'a> BlockWriter<'a> {
    fn new(out: &'a mut String, numbering: LineNumbering) -> Self {
        Self {
            out,
            numbering,
            next_line: 10,
        }
    }

    fn begin_line(&mut self) {
        if matches!(self.numbering, LineNumbering::On) {
            self.out.push('N');
            push_u32(self.out, self.next_line);
            self.out.push(' ');
            self.next_line = self.next_line.saturating_add(10);
        }
    }

    fn line(&mut self, body: &str) {
        self.begin_line();
        self.out.push_str(body);
        self.out.push('\n');
    }
}

fn write_program_header(out: &mut String, options: &ProgramOptions) -> std::fmt::Result {
    let title = options
        .title
        .as_deref()
        .map(sanitize_comment)
        .filter(|s| !s.is_empty());
    if let Some(num) = options.program_number {
        out.push_str("%\n");
        match title {
            Some(text) => writeln!(out, "O{num:04} ({text})")?,
            None => writeln!(out, "O{num:04}")?,
        }
    } else if let Some(text) = title {
        out.push('(');
        out.push_str(text.as_str());
        out.push_str(")\n");
    }
    Ok(())
}

struct ModalState {
    tool: Option<u32>,
    rpm: Option<u32>,
    coolant_on: bool,
}

impl ModalState {
    const fn new() -> Self {
        Self {
            tool: None,
            rpm: None,
            coolant_on: false,
        }
    }

    fn shutdown_coolant_and_spindle(&mut self, writer: &mut BlockWriter<'_>) {
        if self.coolant_on {
            writer.line("M9");
            self.coolant_on = false;
        }
        if self.rpm.is_some() {
            writer.line("M5");
            self.rpm = None;
        }
    }
}

struct EmitCtx<'a> {
    stock: &'a StockEnvelope,
    target: &'a Target,
    options: &'a ProgramOptions,
    safe: &'a InvariantCoord,
    retract: &'a InvariantCoord,
}

fn write_program_step(
    writer: &mut BlockWriter<'_>,
    state: &mut ModalState,
    step: &Workingstep,
    ctx: &EmitCtx<'_>,
) -> std::fmt::Result {
    let same_tool =
        ctx.options.suppress_redundant_tool_change && state.tool == Some(step.tool.number);
    if !same_tool {
        if state.tool.is_some() {
            state.shutdown_coolant_and_spindle(writer);
            if ctx.options.optional_stop {
                writer.line("M01");
            }
        }
        writer.begin_line();
        writer.out.push('T');
        push_u32(writer.out, step.tool.number);
        writer.out.push_str(" M6\n");
        state.tool = Some(step.tool.number);
    }
    writer.begin_line();
    writer.out.push_str("G0 X");
    push_fixed6(writer.out, step.x)?;
    writer.out.push_str(" Y");
    push_fixed6(writer.out, step.y)?;
    writer.out.push('\n');
    if !same_tool {
        writer.begin_line();
        writer.out.push_str("G43 H");
        push_u32(writer.out, step.tool.number);
        writer.out.push_str(" Z");
        ctx.safe.push_into(writer.out);
        writer.out.push('\n');
    }
    if !same_tool || state.rpm != Some(step.tool.rpm) {
        writer.begin_line();
        writer.out.push('S');
        push_u32(writer.out, step.tool.rpm);
        writer.out.push_str(" M3\n");
        state.rpm = Some(step.tool.rpm);
    }
    if !state.coolant_on
        && let Some(coolant_code) = ctx.options.coolant.code()
    {
        writer.line(coolant_code);
        state.coolant_on = true;
    }
    if step.kind == StepKind::Tap
        && let Some(sync) = ctx.target.sync_tap
    {
        writer.begin_line();
        writer.out.push_str(sync.as_str());
        writer.out.push_str(" S");
        push_u32(writer.out, step.tool.rpm);
        writer.out.push('\n');
    }
    let cycle = cycle_code(step.kind, ctx.target);
    writer.begin_line();
    writer.out.push_str("G98 ");
    writer.out.push_str(cycle);
    writer.out.push_str(" Z");
    push_fixed6(writer.out, ctx.stock.top - step.depth)?;
    writer.out.push_str(" R");
    ctx.retract.push_into(writer.out);
    writer.out.push_str(" F");
    push_fixed6(writer.out, step.feed)?;
    writer.out.push('\n');
    writer.line("G80");
    writer.begin_line();
    writer.out.push_str("G0 Z");
    ctx.safe.push_into(writer.out);
    writer.out.push('\n');
    Ok(())
}

fn write_program(
    out: &mut String,
    steps: &[Workingstep],
    stock: &StockEnvelope,
    target: &Target,
    options: &ProgramOptions,
) -> std::fmt::Result {
    let safe = InvariantCoord::new(stock.top + target.clearance);
    let retract = InvariantCoord::new(stock.top + target.retract);
    write_program_header(out, options)?;
    let numbering = if options.line_numbers {
        LineNumbering::On
    } else {
        LineNumbering::Off
    };
    let mut writer = BlockWriter::new(out, numbering);
    match options.work_offset {
        Some(offset) => {
            writer.begin_line();
            writer.out.push_str("G21 G17 G90 G94 G40 G49 G80 ");
            writer.out.push_str(offset.as_str());
            writer.out.push('\n');
        }
        None => writer.line("G21 G17 G90 G94 G40 G49 G80"),
    }
    writer.begin_line();
    writer.out.push_str("G0 Z");
    safe.push_into(writer.out);
    writer.out.push('\n');
    let ctx = EmitCtx {
        stock,
        target,
        options,
        safe: &safe,
        retract: &retract,
    };
    let mut state = ModalState::new();
    for step in steps {
        write_program_step(&mut writer, &mut state, step, &ctx)?;
    }
    state.shutdown_coolant_and_spindle(&mut writer);
    writer.line("G40 G49 G80");
    writer.line("M30");
    if options.program_number.is_some() {
        out.push_str("%\n");
    }
    Ok(())
}

#[must_use]
pub fn gcode(steps: &[Workingstep], stock: &StockEnvelope, target: &Target) -> String {
    let mut out = String::with_capacity(64 + steps.len() * 192);
    if write_gcode(&mut out, steps, stock, target).is_err() {
        return out;
    }
    out
}

#[must_use]
pub fn gcode_program(
    steps: &[Workingstep],
    stock: &StockEnvelope,
    target: &Target,
    options: &ProgramOptions,
) -> String {
    let mut out = String::with_capacity(128 + steps.len() * 224);
    if write_program(&mut out, steps, stock, target, options).is_err() {
        return out;
    }
    out
}

pub fn format_arc_ij(
    turn: ArcTurn,
    start: [f64; 3],
    end: [f64; 3],
    offset_ij: [f64; 2],
    feed: f64,
    radius_tol: f64,
) -> Result<String, ToolpathError> {
    let [sx, sy, sz] = start;
    let [ex, ey, ez] = end;
    let [oi, oj] = offset_ij;
    let vals = [sx, sy, sz, ex, ey, ez, oi, oj, feed, radius_tol];
    if !vals.into_iter().all(f64::is_finite) {
        return Err(ToolpathError::Invalid(
            "arc parameters must be finite".to_owned(),
        ));
    }
    if feed <= 0.0 || radius_tol < 0.0 {
        return Err(ToolpathError::Invalid(
            "arc feed must be positive and tolerance non-negative".to_owned(),
        ));
    }
    let start_r = oi.hypot(oj);
    if start_r <= 0.0 {
        return Err(ToolpathError::Invalid(
            "arc I/J offset radius must be positive".to_owned(),
        ));
    }
    let end_r = (ex - (sx + oi)).hypot(ey - (sy + oj));
    if (start_r - end_r).abs() > radius_tol {
        return Err(ToolpathError::Invalid(format!(
            "arc radius mismatch: start {start_r:.6} vs end {end_r:.6}"
        )));
    }
    let mut out = String::with_capacity(96);
    out.push_str(turn.as_str());
    out.push_str(" X");
    push_fixed6(&mut out, ex).unwrap_or(());
    out.push_str(" Y");
    push_fixed6(&mut out, ey).unwrap_or(());
    if (ez - sz).abs() > radius_tol {
        out.push_str(" Z");
        push_fixed6(&mut out, ez).unwrap_or(());
    }
    out.push_str(" I");
    push_fixed6(&mut out, oi).unwrap_or(());
    out.push_str(" J");
    push_fixed6(&mut out, oj).unwrap_or(());
    out.push_str(" F");
    push_fixed6(&mut out, feed).unwrap_or(());
    Ok(out)
}

#[cfg(test)]
#[path = "emit.test.rs"]
mod tests;
