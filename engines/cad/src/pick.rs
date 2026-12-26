use std::cmp::Ordering;
use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::check::prove_views;
use crate::flat::{Box2, Ink, P2, Path2, bows, sampled};
use crate::paper::{Anchor, Dim, Drawing, Hatch, Item, Sheet, Sign, TABLE, TITLE, Words, wide};

pub const DEFAULT_PICK_RADIUS_MM: f64 = 8.0;
pub const DEFAULT_PICK_LIMIT: usize = 5;
pub const MAX_PICK_LIMIT: usize = 16;

const BALLOON_SIGN: &str = "ARC_PART";
const MAX_LABEL_CHARS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PickKind {
    Balloon,
    Dimension,
    Note,
    Symbol,
    PartEdge,
    PartAxis,
    PartFace,
    Hatch,
    Wipeout,
    TitleBlock,
    Table,
    Lead,
    Stroke,
}

impl PickKind {
    #[must_use]
    pub const fn priority(self) -> u8 {
        match self {
            Self::Balloon => 0,
            Self::Dimension => 1,
            Self::Note => 2,
            Self::Symbol => 3,
            Self::PartEdge => 4,
            Self::PartAxis => 5,
            Self::PartFace => 6,
            Self::Hatch => 7,
            Self::Wipeout => 8,
            Self::TitleBlock => 9,
            Self::Table => 10,
            Self::Lead => 11,
            Self::Stroke => 12,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Balloon => "balloon",
            Self::Dimension => "dimension",
            Self::Note => "note",
            Self::Symbol => "symbol",
            Self::PartEdge => "part_edge",
            Self::PartAxis => "part_axis",
            Self::PartFace => "part_face",
            Self::Hatch => "hatch",
            Self::Wipeout => "wipeout",
            Self::TitleBlock => "title_block",
            Self::Table => "table",
            Self::Lead => "lead",
            Self::Stroke => "stroke",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickOptions {
    pub radius_mm: f64,
    pub limit: usize,
    pub norm: bool,
    pub nearest: bool,
}

impl Default for PickOptions {
    fn default() -> Self {
        Self {
            radius_mm: DEFAULT_PICK_RADIUS_MM,
            limit: DEFAULT_PICK_LIMIT,
            norm: false,
            nearest: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PickHit {
    pub part: String,
    pub view: String,
    pub layer: String,
    pub kind: PickKind,
    pub distance_mm: f64,
    pub bbox_mm: [f64; 4],
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PickReport {
    pub at_mm: [f64; 2],
    pub radius_mm: f64,
    pub sheet_mm: [f64; 2],
    pub norm: bool,
    pub total_in_radius: usize,
    pub hits: Vec<PickHit>,
}

fn round2(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

fn rect_from_box(b: Box2) -> [f64; 4] {
    [
        round2(b.low.x),
        round2(b.low.y),
        round2((b.high.x - b.low.x).max(0.0)),
        round2((b.high.y - b.low.y).max(0.0)),
    ]
}

fn clip_label(raw: &str) -> String {
    let flat = raw.replace(['\r', '\n'], " ");
    let trimmed = flat.trim();
    if trimmed.chars().count() <= MAX_LABEL_CHARS {
        return trimmed.to_owned();
    }
    let mut out: String = trimmed.chars().take(MAX_LABEL_CHARS - 1).collect();
    out.push('\u{2026}');
    out
}

fn join_box(acc: &mut Option<Box2>, b: Box2) {
    *acc = Some(acc.map_or(b, |prev| prev.joined(b)));
}

fn box_distance(p: P2, b: Box2) -> f64 {
    let dx = (b.low.x - p.x).max(p.x - b.high.x).max(0.0);
    let dy = (b.low.y - p.y).max(p.y - b.high.y).max(0.0);
    dx.hypot(dy)
}

fn segment_distance(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len_sq = dx.mul_add(dx, dy * dy);
    if !len_sq.is_finite() || len_sq <= 1e-18 {
        return p.to(a);
    }
    let t = ((p.x - a.x).mul_add(dx, (p.y - a.y) * dy) / len_sq).clamp(0.0, 1.0);
    p.to(P2::new(t.mul_add(dx, a.x), t.mul_add(dy, a.y)))
}

fn angle_in_sweep(angle: f64, from: f64, sweep: f64) -> bool {
    if !sweep.is_finite() || sweep.abs() >= TAU - 1e-6 {
        return true;
    }
    if sweep >= 0.0 {
        (angle - from).rem_euclid(TAU) <= sweep + 1e-6
    } else {
        (from - angle).rem_euclid(TAU) <= (-sweep) + 1e-6
    }
}

fn path_distance(p: P2, path: &Path2) -> f64 {
    match path {
        Path2::Line(a, b) => segment_distance(p, *a, *b),
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            let r = radius.abs();
            let angle = (p.y - center.y).atan2(p.x - center.x);
            if angle_in_sweep(angle, *from, *sweep) {
                (p.to(*center) - r).abs()
            } else {
                p.to(center.polar(r, *from))
                    .min(p.to(center.polar(r, from + sweep)))
            }
        }
        Path2::Poly(points) => {
            if points.len() == 1 {
                return points.first().map_or(f64::INFINITY, |a| p.to(*a));
            }
            points
                .windows(2)
                .filter_map(|pair| match *pair {
                    [a, b] => Some(segment_distance(p, a, b)),
                    _ => None,
                })
                .fold(f64::INFINITY, f64::min)
        }
        Path2::Bend(points) => bows(points)
            .map(|piece| path_distance(p, &piece))
            .fold(f64::INFINITY, f64::min),
        Path2::Ellipse { .. } => {
            let mut prev = path.at(0.0);
            let mut best = f64::INFINITY;
            for step in 1..=32_u32 {
                let next = path.at(f64::from(step) / 32.0);
                best = best.min(segment_distance(p, prev, next));
                prev = next;
            }
            best
        }
    }
}

fn path_bounds(path: &Path2) -> Option<Box2> {
    match path {
        Path2::Line(a, b) => Some(Box2::spanned(*a, *b)),
        Path2::Arc { center, radius, .. } => {
            let r = radius.abs();
            Some(Box2 {
                low: P2::new(center.x - r, center.y - r),
                high: P2::new(center.x + r, center.y + r),
            })
        }
        _ => Box2::around((0..=16_u32).map(|s| path.at(f64::from(s) / 16.0))),
    }
}

fn point_in_poly(p: P2, poly: &[P2]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for (i, &vi) in poly.iter().enumerate() {
        if let Some(&vj) = poly.get(j)
            && (vi.y > p.y) != (vj.y > p.y)
            && p.x < (vj.x - vi.x) * (p.y - vi.y) / (vj.y - vi.y) + vi.x
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn poly_edge_distance(p: P2, poly: &[P2]) -> f64 {
    let Some(&first) = poly.first() else {
        return f64::INFINITY;
    };
    let mut best = f64::INFINITY;
    let mut prev = first;
    for &next in poly.iter().skip(1) {
        best = best.min(segment_distance(p, prev, next));
        prev = next;
    }
    if poly.len() >= 3 {
        best = best.min(segment_distance(p, prev, first));
    }
    best
}

fn hatch_distance(p: P2, hatch: &Hatch) -> Option<(f64, Box2)> {
    let mut inside = false;
    let mut edge_dist = f64::INFINITY;
    let mut bounds = None;
    for ring in &hatch.loops {
        let pts = sampled(ring, 8);
        if pts.is_empty() {
            continue;
        }
        if let Some(b) = Box2::around(pts.iter().copied()) {
            join_box(&mut bounds, b);
        }
        if point_in_poly(p, &pts) {
            inside = !inside;
        }
        edge_dist = edge_dist.min(poly_edge_distance(p, &pts));
    }
    Some((if inside { 0.0 } else { edge_dist }, bounds?))
}

fn words_bounds(words: &Words) -> Box2 {
    let w = wide(&words.text, words.height).max(words.height * 0.5);
    let h = words.height.max(1.0);
    let way = P2::new(words.turn.cos(), words.turn.sin());
    let up = P2::new(-words.turn.sin(), words.turn.cos());
    let start = match words.anchor {
        Anchor::Left => words.at,
        Anchor::Middle => words.at.along(way, -w * 0.5),
        Anchor::Right => words.at.along(way, -w),
    };
    let end = start.along(way, w);
    Box2::around([start, end, start.along(up, h), end.along(up, h)])
        .unwrap_or_else(|| Box2::spanned(words.at, words.at))
}

fn segs_metric(p: P2, segs: impl Iterator<Item = (P2, P2)>, words: &Words) -> (f64, Box2) {
    let mut best = f64::INFINITY;
    let mut bounds = None;
    for (a, b) in segs {
        best = best.min(segment_distance(p, a, b));
        join_box(&mut bounds, Box2::spanned(a, b));
    }
    let wb = words_bounds(words);
    best = best.min(box_distance(p, wb));
    join_box(&mut bounds, wb);
    (best, bounds.unwrap_or(wb))
}

fn dim_metric(p: P2, dim: &Dim) -> (f64, Box2) {
    segs_metric(p, dim.lines().into_iter(), &dim.words())
}

fn item_metric(p: P2, item: &Item) -> Option<(f64, Box2)> {
    match item {
        Item::Stroke(s) => Some((path_distance(p, &s.path), path_bounds(&s.path)?)),
        Item::Words(w) => {
            let b = words_bounds(w);
            Some((box_distance(p, b), b))
        }
        Item::Dim(d) => Some(dim_metric(p, d)),
        Item::Hatch(h) => hatch_distance(p, h),
        Item::Angle(angle) => {
            let mut best = f64::INFINITY;
            let mut bounds = None;
            for part in angle.parts() {
                if let Some((d, b)) = item_metric(p, &part) {
                    best = best.min(d);
                    join_box(&mut bounds, b);
                }
            }
            Some((best, bounds?))
        }
        Item::Radius(r) => {
            let segs = r.path.windows(2).filter_map(|pair| match *pair {
                [a, b] => Some((a, b)),
                _ => None,
            });
            Some(segs_metric(p, segs, &r.words()))
        }
        Item::Arrow { tip, from } => {
            Some((segment_distance(p, *tip, *from), Box2::spanned(*tip, *from)))
        }
        Item::Lead(lead) => {
            let bounds = Box2::around(lead.points.iter().copied())?;
            let dist = lead
                .points
                .windows(2)
                .filter_map(|pair| match *pair {
                    [a, b] => Some(segment_distance(p, a, b)),
                    _ => None,
                })
                .fold(f64::INFINITY, f64::min);
            Some((dist, bounds))
        }
        Item::Fill(pts) | Item::Shade { points: pts, .. } => {
            let bounds = Box2::around(pts.iter().copied())?;
            let dist = if point_in_poly(p, pts) {
                0.0
            } else {
                poly_edge_distance(p, pts)
            };
            Some((dist, bounds))
        }
        Item::Sign(sign) => Some(sign_metric(p, sign)),
    }
}

fn sign_metric(p: P2, sign: &Sign) -> (f64, Box2) {
    let mut best = f64::INFINITY;
    let mut bounds = None;
    for item in sign.placed() {
        if let Some((d, b)) = item_metric(p, &item) {
            best = best.min(d);
            join_box(&mut bounds, b);
        }
        if sign.name == BALLOON_SIGN
            && let Item::Stroke(s) = &item
            && let Path2::Arc {
                center,
                radius,
                sweep,
                ..
            } = s.path
            && sweep.abs() >= TAU - 1e-6
            && p.to(center) <= radius.abs()
        {
            best = 0.0;
        }
    }
    let bounds = bounds.unwrap_or_else(|| Box2::spanned(sign.at, sign.at));
    if matches!(sign.name, TITLE | TABLE) {
        best = best.min(box_distance(p, bounds));
    } else if !best.is_finite() {
        best = p.to(sign.at);
    }
    (best, bounds)
}

fn sign_kind(sign: &Sign) -> PickKind {
    match sign.name {
        BALLOON_SIGN => PickKind::Balloon,
        TITLE => PickKind::TitleBlock,
        TABLE => PickKind::Table,
        _ => PickKind::Symbol,
    }
}

fn sign_label(sign: &Sign) -> String {
    let joined: Vec<&str> = sign
        .tags
        .iter()
        .map(|t| t.words.text.trim())
        .filter(|s| !s.is_empty())
        .take(3)
        .collect();
    if joined.is_empty() {
        clip_label(sign.name)
    } else {
        clip_label(&joined.join(" "))
    }
}

fn sheet_views(sheet: &Sheet) -> Vec<(String, Box2)> {
    let proved = prove_views(sheet).views;
    if proved.is_empty() {
        let name = if sheet.name.trim().is_empty() {
            "sheet".to_owned()
        } else {
            sheet.name.clone()
        };
        return vec![(
            name,
            Box2 {
                low: P2::new(0.0, 0.0),
                high: P2::new(sheet.width.max(1.0), sheet.height.max(1.0)),
            },
        )];
    }
    proved
        .into_iter()
        .map(|v| {
            let [x0, y0, x1, y1] = v.bounds;
            (
                v.name,
                Box2 {
                    low: P2::new(x0.min(x1), y0.min(y1)),
                    high: P2::new(x0.max(x1), y0.max(y1)),
                },
            )
        })
        .collect()
}

fn nearest_view(point: P2, views: &[(String, Box2)]) -> String {
    views
        .iter()
        .min_by(|a, b| box_distance(point, a.1).total_cmp(&box_distance(point, b.1)))
        .map_or_else(|| "sheet".to_owned(), |(name, _)| name.clone())
}

fn box_center(b: Box2) -> P2 {
    P2::new(
        f64::midpoint(b.low.x, b.high.x),
        f64::midpoint(b.low.y, b.high.y),
    )
}

struct Candidate {
    hit: PickHit,
    raw_dist: f64,
}

fn push_paths(
    drawing: &Drawing,
    paths: &[Path2],
    kind: PickKind,
    default_layer: &str,
    p: P2,
    views: &[(String, Box2)],
    out: &mut Vec<Candidate>,
) {
    let layer = drawing.layer.as_deref().unwrap_or(default_layer);
    let label = clip_label(&drawing.part);
    for path in paths {
        let Some(bounds) = path_bounds(path) else {
            continue;
        };
        let dist = path_distance(p, path);
        out.push(Candidate {
            raw_dist: dist,
            hit: PickHit {
                part: drawing.part.clone(),
                view: nearest_view(box_center(bounds), views),
                layer: layer.to_owned(),
                kind,
                distance_mm: round2(dist),
                bbox_mm: rect_from_box(bounds),
                label: label.clone(),
            },
        });
    }
}

fn push_drawing(drawing: &Drawing, p: P2, views: &[(String, Box2)], out: &mut Vec<Candidate>) {
    push_paths(
        drawing,
        &drawing.paths,
        PickKind::PartEdge,
        Ink::Outline.layer(),
        p,
        views,
        out,
    );
    push_paths(
        drawing,
        &drawing.axes,
        PickKind::PartAxis,
        Ink::Center.layer(),
        p,
        views,
        out,
    );
    let face_layer = drawing.layer.as_deref().unwrap_or("FACE");
    let label = clip_label(&drawing.part);
    for &face in &drawing.faces {
        let dist = p.to(face);
        out.push(Candidate {
            raw_dist: dist,
            hit: PickHit {
                part: drawing.part.clone(),
                view: nearest_view(face, views),
                layer: face_layer.to_owned(),
                kind: PickKind::PartFace,
                distance_mm: round2(dist),
                bbox_mm: rect_from_box(Box2::spanned(face, face)),
                label: label.clone(),
            },
        });
    }
}

fn dim_layer(layer: &Option<String>) -> String {
    layer.clone().unwrap_or_else(|| Ink::Dim.layer().to_owned())
}

fn push_item(
    item: &Item,
    p: P2,
    views: &[(String, Box2)],
    fixed_view: Option<&str>,
    out: &mut Vec<Candidate>,
) {
    let Some((dist, bounds)) = item_metric(p, item) else {
        return;
    };
    let view = fixed_view.map_or_else(|| nearest_view(box_center(bounds), views), str::to_owned);
    let (part, layer, kind, label) = match item {
        Item::Stroke(s) => (
            String::new(),
            s.ink.layer().to_owned(),
            PickKind::Stroke,
            clip_label(s.ink.layer()),
        ),
        Item::Words(w) => (
            String::new(),
            w.ink.layer().to_owned(),
            PickKind::Note,
            clip_label(&w.text),
        ),
        Item::Dim(d) => (
            String::new(),
            dim_layer(&d.layer),
            PickKind::Dimension,
            clip_label(&d.label),
        ),
        Item::Angle(a) => (
            String::new(),
            dim_layer(&a.layer),
            PickKind::Dimension,
            clip_label(&a.label),
        ),
        Item::Radius(r) => (
            String::new(),
            dim_layer(&r.layer),
            PickKind::Dimension,
            clip_label(&r.label),
        ),
        Item::Hatch(_) => (
            String::new(),
            Ink::Hatch.layer().to_owned(),
            PickKind::Hatch,
            "hatch".to_owned(),
        ),
        Item::Fill(_) | Item::Shade { .. } => (
            String::new(),
            "WIPEOUT".to_owned(),
            PickKind::Wipeout,
            "wipeout".to_owned(),
        ),
        Item::Lead(_) | Item::Arrow { .. } => (
            String::new(),
            Ink::Dim.layer().to_owned(),
            PickKind::Lead,
            "leader".to_owned(),
        ),
        Item::Sign(sign) => (
            sign.code.clone().unwrap_or_default(),
            sign.layer.clone().unwrap_or_else(|| sign.name.to_owned()),
            sign_kind(sign),
            sign_label(sign),
        ),
    };
    out.push(Candidate {
        raw_dist: dist,
        hit: PickHit {
            part,
            view,
            layer,
            kind,
            distance_mm: round2(dist),
            bbox_mm: rect_from_box(bounds),
            label,
        },
    });
}

fn compare_candidates(a: &Candidate, b: &Candidate) -> Ordering {
    a.raw_dist
        .total_cmp(&b.raw_dist)
        .then_with(|| a.hit.kind.priority().cmp(&b.hit.kind.priority()))
        .then_with(|| a.hit.part.cmp(&b.hit.part))
        .then_with(|| a.hit.view.cmp(&b.hit.view))
        .then_with(|| a.hit.layer.cmp(&b.hit.layer))
        .then_with(|| a.hit.label.cmp(&b.hit.label))
        .then_with(|| {
            a.hit.bbox_mm[0]
                .total_cmp(&b.hit.bbox_mm[0])
                .then_with(|| a.hit.bbox_mm[1].total_cmp(&b.hit.bbox_mm[1]))
        })
}

#[must_use]
pub fn pick_sheet(sheet: &Sheet, x: f64, y: f64, opts: PickOptions) -> PickReport {
    let (sheet_w, sheet_h) = (sheet.width.max(0.0), sheet.height.max(0.0));
    let target = if opts.norm {
        P2::new(x * sheet_w, (1.0 - y) * sheet_h)
    } else {
        P2::new(x, y)
    };
    let radius = if opts.radius_mm.is_finite() && opts.radius_mm >= 0.0 {
        opts.radius_mm
    } else {
        DEFAULT_PICK_RADIUS_MM
    };
    let limit = opts.limit.clamp(1, MAX_PICK_LIMIT);
    let views = sheet_views(sheet);
    let mut candidates = Vec::new();
    for drawing in &sheet.parts {
        push_drawing(drawing, target, &views, &mut candidates);
    }
    for item in &sheet.items {
        push_item(item, target, &views, None, &mut candidates);
    }
    for item in &sheet.frame {
        push_item(item, target, &views, Some("frame"), &mut candidates);
    }
    candidates.sort_by(compare_candidates);
    let total_in_radius = candidates
        .iter()
        .filter(|c| c.raw_dist.is_finite() && c.raw_dist <= radius + 1e-9)
        .count();
    let hits = if total_in_radius > 0 {
        candidates
            .into_iter()
            .filter(|c| c.raw_dist.is_finite() && c.raw_dist <= radius + 1e-9)
            .take(limit)
            .map(|c| c.hit)
            .collect()
    } else if opts.nearest {
        candidates
            .into_iter()
            .filter(|c| c.raw_dist.is_finite())
            .take(limit)
            .map(|c| c.hit)
            .collect()
    } else {
        Vec::new()
    };
    PickReport {
        at_mm: [round2(target.x), round2(target.y)],
        radius_mm: round2(radius),
        sheet_mm: [round2(sheet_w), round2(sheet_h)],
        norm: opts.norm,
        total_in_radius,
        hits,
    }
}

#[cfg(test)]
#[path = "pick.test.rs"]
mod tests;
