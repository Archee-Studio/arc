use acadrust::Vector3;
use acadrust::entities::{Leader, LeaderPathType, Tolerance};
use acadrust::types::Transform;
use arc_cad::{Mark as Drawn, Step, TALL};
use arc_geom::sheet::{Gauge, LEADER, TOLERANCE};
use arc_geom::sheet::{Item, Lettering, Look, Mark};

use super::super::Painter;
use super::super::code::{self, Face, Piece};
use super::super::way::flat;
use super::Reader;

const FINE: f64 = 1.0;

fn upright(normal: Vector3) -> bool {
    normal.x.abs() < 1e-9 && normal.y.abs() < 1e-9 && normal.z > 0.0
}

fn paths(steps: &[Step]) -> Vec<Mark> {
    let mut parts: Vec<Vec<Step>> = Vec::new();
    for step in steps {
        match (step, parts.last_mut()) {
            (Step::Move(_), _) | (_, None) => parts.push(vec![*step]),
            (_, Some(part)) => part.push(*step),
        }
    }
    parts
        .iter()
        .map(|part| {
            let points = flat(part, FINE);
            match points.as_slice() {
                [a, b] => Mark::Line([a.x, a.y, b.x, b.y]),
                _ => Mark::Poly {
                    points: points.iter().flat_map(|p| [p.x, p.y]).collect(),
                    bulges: Vec::new(),
                    closed: false,
                },
            }
        })
        .collect()
}

fn letters(text: &str, [a, b, c, d, x, y]: [f64; 6]) -> Option<Mark> {
    let along = a.hypot(b);
    let size = a.mul_add(d, -(b * c)) / along;
    (size.is_finite() && size > 0.0).then(|| {
        Mark::Text(Lettering {
            multi: false,
            at: [x, y],
            height: size / TALL,
            rotation: b.atan2(a).to_degrees(),
            text: text.to_owned(),
            anchor: None,
            width: None,
            factor: along / size,
            oblique: (a.mul_add(c, b * d) / along).atan2(size).to_degrees(),
            runs: None,
        })
    })
}

const fn sign(code: char) -> char {
    match code {
        'a' => '∠',
        'b' => '⊥',
        'c' => '⏥',
        'd' => '⌓',
        'e' => '○',
        'f' => '∥',
        'g' => '⌭',
        'h' => '↗',
        'i' => '⌯',
        'j' => '⌖',
        'k' => '⌒',
        'l' => 'Ⓛ',
        'm' => 'Ⓜ',
        'n' => 'Ø',
        'p' => 'Ⓟ',
        'r' => '◎',
        's' => 'Ⓢ',
        't' => '⌰',
        'u' => '⏤',
        other => other,
    }
}

fn cell(text: &str) -> String {
    let mut pieces = code::block(text, super::lettered(1.0, Face::Plain));
    for piece in &mut pieces {
        if let Piece::Run(text, style) = piece
            && style.face == Face::Sign
        {
            *text = text.chars().map(sign).collect();
        }
    }
    super::spoken(&pieces)
}

fn told(text: &str) -> String {
    text.split("^J")
        .flat_map(|row| row.split('\n'))
        .map(|row| {
            row.split("%%v")
                .map(cell)
                .filter(|cell| !cell.is_empty())
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .filter(|row| !row.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn plain(look: &Look, marks: Vec<Mark>) -> Vec<(Look, Mark)> {
    marks.into_iter().map(|mark| (look.clone(), mark)).collect()
}

impl<'d> Reader<'d> {
    pub(super) fn painted(&mut self, paint: impl FnOnce(&mut Painter<'d>)) -> Vec<Mark> {
        if self.painter.is_none() {
            self.painter = Painter::new(self.doc).ok();
        }
        let Some(painter) = self.painter.as_mut() else {
            return Vec::new();
        };
        painter.pattern = 0.0;
        paint(painter);
        let mut marks: Vec<Mark> = Vec::new();
        for drawn in std::mem::take(&mut painter.marks) {
            match drawn {
                Drawn::Line { steps, .. } => marks.extend(paths(&steps)),
                Drawn::Area(steps) | Drawn::EvenOdd(steps) => {
                    marks.push(Mark::Solid(
                        flat(&steps, FINE).iter().flat_map(|p| [p.x, p.y]).collect(),
                    ));
                }
                Drawn::Letters { text, place } => marks.extend(letters(&text, place)),
                _ => {}
            }
        }
        marks
    }

    pub(super) fn boxed(
        &mut self,
        look: &Look,
        marks: Vec<(Look, Mark)>,
        kind: u8,
        (text, gauge): (Option<String>, Option<Gauge>),
    ) -> Option<Mark> {
        if marks.is_empty() {
            return None;
        }
        let items = marks
            .into_iter()
            .map(|(look, mark)| {
                let id = self.next;
                self.next = self.next.saturating_add(1);
                Item { id, look, mark }
            })
            .collect();
        let block = format!("*ARCHEE_{}", look.handle);
        self.frames.insert(block.clone(), items);
        self.use_block(&block);
        Some(Mark::Dimension {
            block,
            measurement: None,
            kind,
            text,
            gauge: gauge.map(Box::new),
        })
    }

    pub(super) fn frame(&mut self, own: &Tolerance, look: &Look) -> Option<Mark> {
        let marks = self.painted(|painter| painter.cells(own, &Transform::identity()));
        let height = self
            .painter
            .as_ref()
            .map(|painter| painter.written(&own.dimension_style_name, own.text_height));
        let gauge = height.filter(|_| upright(own.normal)).map(|height| Gauge {
            points: vec![
                own.insertion_point.x,
                own.insertion_point.y,
                own.direction.x,
                own.direction.y,
                height,
            ],
            text: own.text.clone(),
            ..Gauge::default()
        });
        let text = Some(told(&own.text)).filter(|text| !text.is_empty());
        self.boxed(look, plain(look, marks), TOLERANCE, (text, gauge))
    }

    pub(super) fn led(&mut self, own: &Leader, look: &Look) -> Option<Mark> {
        let marks = self.painted(|painter| {
            let look = painter.look();
            painter.leader(own, &look, &Transform::identity());
        });
        let straight = own.path_type == LeaderPathType::StraightLine && upright(own.normal);
        let tied = Some(own.annotation_handle).filter(|own| !own.is_null());
        let gauge = straight.then(|| Gauge {
            points: own.vertices.iter().flat_map(|v| [v.x, v.y]).collect(),
            tied: tied.map(|own| format!("{:X}", own.value())),
            ..Gauge::default()
        });
        self.boxed(look, plain(look, marks), LEADER, (None, gauge))
    }
}
