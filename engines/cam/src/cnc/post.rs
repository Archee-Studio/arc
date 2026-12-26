use crate::geom::Point3;
use crate::toolpath::{Move, MoveKind, Toolpath};

use crate::cnc::error::CncError;

pub(crate) mod fanuc;
pub(crate) mod iso;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Dialect {
    pub title: &'static str,
    pub program_number: u32,
    pub numbered: bool,
    pub work_offset: Option<u32>,
    pub trim_zeros: bool,
    pub decimals: usize,
}

impl Dialect {
    fn word(&self, letter: char, value: f64) -> String {
        let value = value + 0.0;
        let decimals = self.decimals;
        let mut text = format!("{value:.decimals$}");
        if self.trim_zeros && text.contains('.') {
            while text.ends_with('0') {
                text.truncate(text.len() - 1);
            }
        }
        format!("{letter}{text}")
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Settings {
    pub spindle_rpm: Option<u32>,
    pub feed: Option<f64>,
    pub plunge_feed: Option<f64>,
}

fn feed_for(kind: MoveKind, feed: Option<f64>, settings: &Settings) -> Option<f64> {
    match kind {
        MoveKind::Rapid | MoveKind::Retract => None,
        MoveKind::Feed => feed.or(settings.feed),
        MoveKind::Plunge => feed.or(settings.plunge_feed).or(settings.feed),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MotionWord {
    Rapid,
    Linear,
    Clockwise,
    CounterClockwise,
}

impl MotionWord {
    fn code(self) -> &'static str {
        match self {
            Self::Rapid => "G0",
            Self::Linear => "G1",
            Self::Clockwise => "G2",
            Self::CounterClockwise => "G3",
        }
    }
}

struct Emitter<'a> {
    dialect: &'a Dialect,
    lines: Vec<String>,
    motion: Option<MotionWord>,
    feed: Option<f64>,
    position: Point3,
    next_number: u32,
}

impl<'a> Emitter<'a> {
    fn new(dialect: &'a Dialect) -> Self {
        Self {
            dialect,
            lines: Vec::new(),
            motion: None,
            feed: None,
            position: Point3::new(0.0, 0.0, 0.0),
            next_number: 10,
        }
    }

    fn push(&mut self, line: String) {
        if self.dialect.numbered {
            self.lines.push(format!("N{} {line}", self.next_number));
            self.next_number += 10;
        } else {
            self.lines.push(line);
        }
    }

    fn motion_word(&mut self, motion: MotionWord) -> Option<String> {
        if self.motion == Some(motion) {
            return None;
        }
        self.motion = Some(motion);
        Some(motion.code().to_string())
    }

    fn axis_words(&mut self, to: Point3) -> Vec<String> {
        let mut words = Vec::new();
        for (letter, new, old) in [
            ('X', to.x, self.position.x),
            ('Y', to.y, self.position.y),
            ('Z', to.z, self.position.z),
        ] {
            let word = self.dialect.word(letter, new);
            if word != self.dialect.word(letter, old) {
                words.push(word);
            }
        }
        self.position = to;
        words
    }

    fn feed_word(&mut self, feed: f64) -> Option<String> {
        let word = self.dialect.word('F', feed);
        let changed = match self.feed {
            Some(previous) => word != self.dialect.word('F', previous),
            None => true,
        };
        if changed {
            self.feed = Some(feed);
            Some(word)
        } else {
            None
        }
    }

    fn emit(&mut self, mov: &Move, settings: &Settings) -> Result<(), CncError> {
        let mut words = Vec::new();
        if mov.kind.is_rapid() {
            if mov.arc.is_some() {
                return Err(CncError::Unsupported("rapid arc".into()));
            }
            if let Some(word) = self.motion_word(MotionWord::Rapid) {
                words.push(word);
            }
            words.extend(self.axis_words(mov.to));
        } else {
            let feed = feed_for(mov.kind, mov.feed, settings).ok_or(CncError::MissingFeed)?;
            let motion = match mov.arc {
                Some(arc) if arc.turn.is_clockwise() => MotionWord::Clockwise,
                Some(_) => MotionWord::CounterClockwise,
                None => MotionWord::Linear,
            };
            if let Some(word) = self.motion_word(motion) {
                words.push(word);
            }
            words.extend(self.axis_words(mov.to));
            if let Some(arc) = mov.arc {
                words.push(self.dialect.word('I', arc.i));
                words.push(self.dialect.word('J', arc.j));
            }
            if let Some(word) = self.feed_word(feed) {
                words.push(word);
            }
        }
        if words.is_empty() {
            words.push(self.dialect.word('X', mov.to.x));
        }
        self.push(words.join(" "));
        Ok(())
    }
}

pub(crate) fn post_program(
    toolpath: &Toolpath,
    settings: &Settings,
    dialect: &Dialect,
) -> Result<String, CncError> {
    let mut emitter = Emitter::new(dialect);
    emitter.lines.push("%".to_string());
    emitter
        .lines
        .push(format!("O{} ({})", dialect.program_number, dialect.title));
    emitter.push(["G21", "G90", "G17", "G94"].join(" "));
    if let Some(offset) = dialect.work_offset {
        emitter.push(format!("G{offset}"));
    }
    if let Some(rpm) = settings.spindle_rpm {
        emitter.push(format!("M3 S{rpm}"));
    }
    for mov in &toolpath.moves {
        emitter.emit(mov, settings)?;
    }
    emitter.push("M5".to_string());
    emitter.push("M30".to_string());
    emitter.lines.push("%".to_string());
    let mut text = emitter.lines.join("\n");
    text.push('\n');
    Ok(text)
}
