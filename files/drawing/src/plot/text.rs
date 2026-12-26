use acadrust::entities::{
    AttachmentPoint, AttributeDefinition, AttributeEntity, MText, Text, TextHorizontalAlignment,
    TextVerticalAlignment,
};
use acadrust::types::{Transform, Vector3};
use arc_cad::{Item, Mark, P2, TALL, traced};

use super::Painter;
use super::code::{self, Face, Piece, Side, Style};
use super::way::{Ends, TINY, Way, straight};

const LEAD: f64 = 5.0 / 3.0;
const THIN: f64 = 0.18;

pub(super) struct Line<'t> {
    pub(super) value: &'t str,
    pub(super) style: &'t str,
    pub(super) start: Vector3,
    pub(super) other: Vector3,
    pub(super) height: f64,
    pub(super) turn: f64,
    pub(super) wide: f64,
    pub(super) lean: f64,
    pub(super) flags: i16,
    pub(super) normal: Vector3,
    pub(super) across: i32,
    pub(super) up: i32,
}

impl<'t> Line<'t> {
    pub(super) fn text(own: &'t Text) -> Self {
        Self {
            value: &own.value,
            style: &own.style,
            start: own.insertion_point,
            other: own.alignment_point.unwrap_or(own.insertion_point),
            height: own.height,
            turn: own.rotation,
            wide: own.width_factor,
            lean: own.oblique_angle,
            flags: own.generation_flags,
            normal: own.normal,
            across: match own.horizontal_alignment {
                TextHorizontalAlignment::Left => 0,
                TextHorizontalAlignment::Center => 1,
                TextHorizontalAlignment::Right => 2,
                TextHorizontalAlignment::Aligned => 3,
                TextHorizontalAlignment::Middle => 4,
                TextHorizontalAlignment::Fit => 5,
            },
            up: match own.vertical_alignment {
                TextVerticalAlignment::Baseline => 0,
                TextVerticalAlignment::Bottom => 1,
                TextVerticalAlignment::Middle => 2,
                TextVerticalAlignment::Top => 3,
            },
        }
    }

    pub(super) fn value(own: &'t AttributeEntity) -> Self {
        Self {
            value: &own.value,
            style: &own.text_style,
            start: own.insertion_point,
            other: own.alignment_point,
            height: own.height,
            turn: own.rotation,
            wide: own.width_factor,
            lean: own.oblique_angle,
            flags: own.text_generation_flags,
            normal: own.normal,
            across: i32::from(own.horizontal_alignment.to_value()),
            up: i32::from(own.vertical_alignment.to_value()),
        }
    }

    pub(super) fn tag(own: &'t AttributeDefinition) -> Self {
        let value = if own.flags.constant {
            &own.default_value
        } else {
            &own.tag
        };
        Self {
            value,
            style: &own.text_style,
            start: own.insertion_point,
            other: own.alignment_point,
            height: own.height,
            turn: own.rotation,
            wide: own.width_factor,
            lean: own.oblique_angle,
            flags: own.text_generation_flags,
            normal: own.normal,
            across: i32::from(own.horizontal_alignment.to_value()),
            up: i32::from(own.vertical_alignment.to_value()),
        }
    }
}

pub(super) struct Lines {
    way: Way,
    low: (f64, f64),
    high: (f64, f64),
}

impl Lines {
    pub(super) fn around(&self, gap: f64) -> [P2; 4] {
        let ((left, low), (right, high)) = (self.low, self.high);
        [
            self.way.at(left - gap, low - gap),
            self.way.at(right + gap, low - gap),
            self.way.at(right + gap, high + gap),
            self.way.at(left - gap, high + gap),
        ]
    }
}

struct Row {
    pieces: Vec<Piece>,
    side: Option<Side>,
    high: f64,
}

const fn placed(point: AttachmentPoint) -> (Side, f64) {
    match point {
        AttachmentPoint::TopLeft => (Side::Left, 0.0),
        AttachmentPoint::TopCenter => (Side::Middle, 0.0),
        AttachmentPoint::TopRight => (Side::Right, 0.0),
        AttachmentPoint::MiddleLeft => (Side::Left, 0.5),
        AttachmentPoint::MiddleCenter => (Side::Middle, 0.5),
        AttachmentPoint::MiddleRight => (Side::Right, 0.5),
        AttachmentPoint::BottomLeft => (Side::Left, 1.0),
        AttachmentPoint::BottomCenter => (Side::Middle, 1.0),
        AttachmentPoint::BottomRight => (Side::Right, 1.0),
    }
}

const fn plain(height: f64) -> Style {
    Style {
        height,
        wide: 1.0,
        lean: 0.0,
        under: false,
        over: false,
        face: Face::Plain,
    }
}

impl Painter<'_> {
    pub(super) fn long(&self, piece: &Piece) -> f64 {
        let long =
            |text: &str, style: &Style| self.font.long(text) * style.height * TALL * style.wide;
        match piece {
            Piece::Run(text, style) if style.face == Face::Sign => text
                .chars()
                .map(|letter| match letter {
                    'n' | 'o' => long("\u{d8}", style),
                    ' ' => long(" ", style),
                    _ if self.drawn(letter) => 1.4 * style.height,
                    letter => long(&letter.to_string(), style),
                })
                .sum(),
            Piece::Run(text, style) => long(text, style),
            Piece::Stack(upper, lower, _, style) => {
                long(upper, style).max(long(lower, style)) + 0.15 * style.height
            }
            Piece::Side(_) | Piece::Break => 0.0,
        }
    }

    fn drawn(&self, letter: char) -> bool {
        "vwx".contains(letter) || !arc_cad::symbol(letter).is_empty()
    }

    fn letters(&mut self, text: &str, way: &Way, (x, y): (f64, f64), style: &Style) {
        if text.trim().is_empty() {
            return;
        }
        for letter in text.chars() {
            if !self.font.knows(letter) {
                self.strange.insert(letter);
            }
        }
        let size = style.height * TALL;
        let lean = size * style.lean.tan();
        let place = way.after([size * style.wide, 0.0, lean, size, x, y]);
        self.push(Mark::Letters {
            text: text.to_owned(),
            place: place.0,
        });
    }

    fn rule(&mut self, way: &Way, from: (f64, f64), to: (f64, f64)) {
        let steps = straight(&[way.at(from.0, from.1), way.at(to.0, to.1)], Ends::Open);
        self.push(Mark::Line {
            steps,
            width: THIN,
            dash: Vec::new(),
        });
    }

    pub(super) fn sign(&mut self, code: char, way: &Way, (x, y): (f64, f64), height: f64) {
        let h = height;
        let cell = way.after([1.0, 0.0, 0.0, 1.0, x, y]);
        let bars: &[[(f64, f64); 2]] = match code {
            'v' => &[
                [(0.1, 0.9), (0.1, 0.1)],
                [(0.1, 0.1), (1.2, 0.1)],
                [(1.2, 0.1), (1.2, 0.9)],
            ],
            'w' => &[[(0.1, 0.9), (0.65, 0.1)], [(0.65, 0.1), (1.2, 0.9)]],
            'x' => &[
                [(0.2, 1.0), (1.1, 1.0)],
                [(0.65, 1.0), (0.65, 0.0)],
                [(0.4, 0.4), (0.65, 0.0)],
                [(0.9, 0.4), (0.65, 0.0)],
            ],
            _ => &[],
        };
        for [a, b] in bars {
            self.rule(&cell, (a.0 * h, a.1 * h), (b.0 * h, b.1 * h));
        }
        let by = h / 5.0;
        let cell = way.after([by, 0.0, 0.0, by, x, 3.5_f64.mul_add(-by, h.mul_add(0.5, y))]);
        for item in arc_cad::symbol(code) {
            match item {
                Item::Stroke(stroke) => {
                    let steps = cell.put(traced(&stroke.path));
                    self.push(Mark::Line {
                        steps,
                        width: THIN,
                        dash: Vec::new(),
                    });
                }
                Item::Fill(points) => {
                    self.push(Mark::Area(cell.put(straight(&points, Ends::Shut))));
                }
                _ => {}
            }
        }
    }

    pub(super) fn piece(&mut self, piece: &Piece, way: &Way, (x, y): (f64, f64)) {
        match piece {
            Piece::Run(text, style) if style.face == Face::Sign => {
                let mut x = x;
                for letter in text.chars() {
                    let own = Piece::Run(letter.to_string(), *style);
                    let long = self.long(&own);
                    match letter {
                        'n' => self.letters("\u{d8}", way, (x, y), style),
                        'o' => self.letters("\u{25a1}", way, (x, y), style),
                        _ if self.drawn(letter) => self.sign(letter, way, (x, y), style.height),
                        _ => {
                            let text = letter.to_uppercase().to_string();
                            self.letters(&text, way, (x, y), style);
                        }
                    }
                    x += long;
                }
            }
            Piece::Run(text, style) => {
                self.letters(text, way, (x, y), style);
                let long = self.long(piece);
                let h = style.height;
                if style.under {
                    self.rule(
                        way,
                        (x, 0.2_f64.mul_add(-h, y)),
                        (x + long, 0.2_f64.mul_add(-h, y)),
                    );
                }
                if style.over {
                    self.rule(
                        way,
                        (x, 1.2_f64.mul_add(h, y)),
                        (x + long, 1.2_f64.mul_add(h, y)),
                    );
                }
            }
            Piece::Stack(upper, lower, kind, style) => {
                let ruled = *kind != '^';
                let h = style.height;
                let middle = if lower.is_empty() || upper.is_empty() || !ruled {
                    0.72 * h
                } else {
                    0.6 * h
                };
                let gap = if ruled { 0.25 } else { 0.15 } * h;
                self.letters(upper, way, (x, y + middle + gap), style);
                self.letters(lower, way, (x, y + middle - gap - h), style);
                if ruled {
                    let long = self.long(piece) - 0.15 * h;
                    self.rule(way, (x, y + middle), (x + long, y + middle));
                }
            }
            Piece::Side(_) | Piece::Break => {}
        }
    }

    fn styled(&self, name: &str) -> (Face, f64, f64) {
        let Some(style) = self.styles.get(&name.to_uppercase()) else {
            return (Face::Plain, 1.0, 0.0);
        };
        let font = if style.true_type_font.is_empty() {
            &style.font_file
        } else {
            &style.true_type_font
        };
        let wide = if style.width_factor > 0.0 {
            style.width_factor
        } else {
            1.0
        };
        (code::face(font), wide, style.oblique_angle)
    }

    pub(super) fn line(&mut self, own: &Line<'_>, go: &Transform) {
        let way = Way::plane(go, own.normal, own.start.z);
        let (face, ..) = self.styled(own.style);
        let mut style = Style {
            wide: if own.wide > 0.0 { own.wide } else { 1.0 },
            lean: own.lean,
            face,
            ..plain(own.height)
        };
        let set = |style: Style| code::line(own.value, style);
        let mut pieces = set(style);
        let mut long: f64 = pieces.iter().map(|piece| self.long(piece)).sum();
        let (start, other) = (
            P2::new(own.start.x, own.start.y),
            P2::new(own.other.x, own.other.y),
        );
        let mut turn = own.turn;
        let mut at = if own.across == 0 && own.up == 0 {
            start
        } else {
            other
        };
        if matches!(own.across, 3 | 5) && start.to(other) > TINY && long > TINY {
            at = start;
            turn = (other.y - start.y).atan2(other.x - start.x);
            let by = start.to(other) / long;
            if own.across == 3 {
                style.height *= by;
            } else {
                style.wide *= by;
            }
            pieces = set(style);
            long = start.to(other);
        }
        let h = style.height;
        let back = match own.across {
            1 | 4 => -long / 2.0,
            2 => -long,
            _ => 0.0,
        };
        let down = match (own.across, own.up) {
            (4, _) | (_, 2) => -h / 2.0,
            (_, 1) => 0.27 * h,
            (_, 3) => -h,
            _ => 0.0,
        };
        let mut cell = way.turned(at.x, at.y, turn);
        let flip = |flag: i16| if own.flags & flag == 0 { 1.0 } else { -1.0 };
        cell = cell.after([flip(2), 0.0, 0.0, flip(4), 0.0, 0.0]);
        let mut x = back;
        for piece in &pieces {
            self.piece(piece, &cell, (x, down));
            x += self.long(piece);
        }
    }

    fn rows(&self, pieces: Vec<Piece>, most: f64, height: f64) -> Vec<Row> {
        let new = |side: Option<Side>| Row {
            pieces: Vec::new(),
            side,
            high: 0.0,
        };
        let mut rows = Vec::new();
        let mut row = new(None);
        let mut x = 0.0;
        for piece in pieces {
            let parts: Vec<Piece> = match piece {
                Piece::Break => {
                    let side = row.side;
                    rows.push(std::mem::replace(&mut row, new(side)));
                    x = 0.0;
                    continue;
                }
                Piece::Side(side) => {
                    row.side = side;
                    continue;
                }
                Piece::Run(text, style) => text
                    .split_inclusive(' ')
                    .map(|word| Piece::Run(word.to_owned(), style))
                    .collect(),
                stack @ Piece::Stack(..) => vec![stack],
            };
            for part in parts {
                let long = self.long(&part);
                let bare = match &part {
                    Piece::Run(text, style) => {
                        self.long(&Piece::Run(text.trim_end().to_owned(), *style))
                    }
                    _ => long,
                };
                if most > TINY && x > 0.0 && x + bare > most * 1.001 {
                    let side = row.side;
                    rows.push(std::mem::replace(&mut row, new(side)));
                    x = 0.0;
                }
                if let Piece::Run(_, style) | Piece::Stack(_, _, _, style) = &part {
                    row.high = row.high.max(style.height);
                }
                x += long;
                row.pieces.push(part);
            }
        }
        rows.push(row);
        for row in &mut rows {
            if row.high <= 0.0 {
                row.high = height;
            }
            if let Some(Piece::Run(text, _)) = row.pieces.last_mut() {
                text.truncate(text.trim_end_matches(' ').len());
            }
        }
        rows
    }

    pub(super) fn block(&mut self, own: &MText, go: &Transform) -> Lines {
        let (sin, cos) = own.rotation.sin_cos();
        let x = Vector3::new(cos, sin, 0.0);
        let way = Way::axes(go, own.insertion_point, x, own.normal.cross(&x));
        let (face, wide, lean) = self.styled(&own.style);
        let style = Style {
            wide,
            lean,
            face,
            ..plain(own.height)
        };
        let pieces = code::block(&own.value, style);
        let rows = self.rows(pieces, own.rectangle_width, own.height);
        let spacing = if own.line_spacing_factor > 0.0 {
            own.line_spacing_factor
        } else {
            1.0
        };
        let longs: Vec<f64> = rows
            .iter()
            .map(|row| row.pieces.iter().map(|piece| self.long(piece)).sum())
            .collect();
        let widest = longs.iter().copied().fold(0.0, f64::max);
        let first = rows.first().map_or(own.height, |row| row.high);
        let lower = rows.iter().skip(1).map(|row| row.high * LEAD * spacing);
        let tall = first + lower.sum::<f64>();
        let (own_side, level) = placed(own.attachment_point);
        let top = tall * level;
        let part = |side: Side| match side {
            Side::Left => 0.0,
            Side::Middle => 0.5,
            Side::Right => 1.0,
        };
        let box_wide = if own.rectangle_width > widest {
            own.rectangle_width
        } else {
            widest
        };
        if own.background_fill_flags & 3 != 0 {
            let edge = (own.background_scale - 1.0).max(0.0) * own.height;
            let left = -part(own_side) * widest;
            let corners = [
                (left - edge, top - tall - edge),
                (left + widest + edge, top - tall - edge),
                (left + widest + edge, top + edge),
                (left - edge, top + edge),
            ];
            let corners: Vec<P2> = corners.iter().map(|(x, y)| way.at(*x, *y)).collect();
            self.push(Mark::Shade {
                steps: straight(&corners, Ends::Shut),
                gray: 1.0,
            });
        }
        let left = -part(own_side) * box_wide;
        let lines = Lines {
            way,
            low: (left, top - tall),
            high: (left + box_wide, top),
        };
        let mut y = top;
        for (index, (row, long)) in rows.iter().zip(longs).enumerate() {
            y -= if index == 0 {
                row.high
            } else {
                row.high * LEAD * spacing
            };
            let mut x = match row.side {
                Some(side) if side != own_side => {
                    let left = -part(own_side) * box_wide;
                    part(side).mul_add(box_wide - long, left)
                }
                _ => -part(own_side) * long,
            };
            for piece in &row.pieces {
                self.piece(piece, &way, (x, y));
                x += self.long(piece);
            }
        }
        lines
    }

    pub(super) fn cells(&mut self, own: &acadrust::entities::Tolerance, go: &Transform) {
        let y = own.normal.cross(&own.direction);
        let way = Way::axes(go, own.insertion_point, own.direction, y);
        let h = self.written(&own.dimension_style_name, own.text_height);
        let mut top = h;
        for row in own.text.split("^J").flat_map(|row| row.split('\n')) {
            let mut x = 0.0;
            let mut walls = vec![0.0];
            for cell in row.split("%%v") {
                let pieces = code::block(cell, plain(h));
                let long: f64 = pieces.iter().map(|piece| self.long(piece)).sum();
                if long < TINY {
                    continue;
                }
                let wide = (long + h * 0.8).max(2.0 * h);
                let mut at = x + (wide - long) / 2.0;
                for piece in &pieces {
                    self.piece(piece, &way, (at, 1.5_f64.mul_add(-h, top)));
                    at += self.long(piece);
                }
                x += wide;
                walls.push(x);
            }
            if x > 0.0 {
                let low = 2.0_f64.mul_add(-h, top);
                self.rule(&way, (0.0, top), (x, top));
                self.rule(&way, (0.0, low), (x, low));
                for wall in walls {
                    self.rule(&way, (wall, low), (wall, top));
                }
                top = low;
            }
        }
    }
}
