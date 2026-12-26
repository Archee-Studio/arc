use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::error::CamError;
use crate::geom::{Point2, Point3};
use crate::id::PartId;

const RADIUS_TOLERANCE: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveKind {
    Rapid,
    Feed,
    Plunge,
    Retract,
}

impl MoveKind {
    pub fn is_rapid(self) -> bool {
        matches!(self, Self::Rapid | Self::Retract)
    }

    pub fn is_cut(self) -> bool {
        matches!(self, Self::Feed | Self::Plunge)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Turn {
    Clockwise,
    CounterClockwise,
}

impl Turn {
    pub fn is_clockwise(self) -> bool {
        matches!(self, Self::Clockwise)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arc {
    pub i: f64,
    pub j: f64,
    pub turn: Turn,
}

impl Arc {
    pub fn new(i: f64, j: f64, turn: Turn) -> Self {
        Self { i, j, turn }
    }

    pub fn center_from(&self, start: Point3) -> Point2 {
        start.xy().plus(Point2::new(self.i, self.j))
    }

    pub fn radius(&self) -> f64 {
        Point2::new(self.i, self.j).norm()
    }

    pub fn sweep(&self, center: Point2, start: Point2, end: Point2) -> f64 {
        let from = start.minus(center);
        let to = end.minus(center);
        let from_angle = from.y.atan2(from.x);
        let to_angle = to.y.atan2(to.x);
        if from.distance(to) <= RADIUS_TOLERANCE {
            return TAU;
        }
        let delta = if self.turn.is_clockwise() {
            (from_angle - to_angle).rem_euclid(TAU)
        } else {
            (to_angle - from_angle).rem_euclid(TAU)
        };
        if delta <= 0.0 { TAU } else { delta }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Move {
    pub kind: MoveKind,
    pub to: Point3,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arc: Option<Arc>,
}

impl Move {
    pub fn new(kind: MoveKind, to: Point3, feed: Option<f64>) -> Self {
        Self {
            kind,
            to,
            feed,
            arc: None,
        }
    }

    pub fn circular(kind: MoveKind, to: Point3, feed: Option<f64>, arc: Arc) -> Self {
        Self {
            kind,
            to,
            feed,
            arc: Some(arc),
        }
    }

    pub fn cut_feed(&self) -> Result<Option<f64>, CamError> {
        if !self.kind.is_cut() {
            return Ok(None);
        }
        match self.feed {
            Some(feed) if feed.is_finite() && feed > 0.0 => Ok(Some(feed)),
            _ => Err(CamError::MissingFeed),
        }
    }

    pub fn length_from(&self, from: Point3) -> Result<f64, CamError> {
        let Some(arc) = self.arc else {
            return Ok(from.distance(self.to));
        };
        if !from.is_finite() || !self.to.is_finite() {
            return Err(CamError::NonFiniteMove);
        }
        if (self.to.z - from.z).abs() > RADIUS_TOLERANCE {
            return Err(CamError::ArcNotPlanar);
        }
        let center = arc.center_from(from);
        let start = arc.radius();
        if !(start.is_finite() && start > 0.0) {
            return Err(CamError::NotPositive {
                what: "arc radius",
                value: start,
            });
        }
        let end = self.to.xy().distance(center);
        if (start - end).abs() > RADIUS_TOLERANCE * start.max(1.0) {
            return Err(CamError::ArcRadius { start, end });
        }
        Ok(start * arc.sweep(center, from.xy(), self.to.xy()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolpathStats {
    pub min_z: f64,
    pub max_z: f64,
    pub rapid_length: f64,
    pub cut_length: f64,
    pub moves: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Toolpath {
    pub id: PartId,
    pub operation: PartId,
    pub moves: Vec<Move>,
}

impl Toolpath {
    pub fn stats(&self) -> Result<ToolpathStats, CamError> {
        let mut stats = ToolpathStats {
            min_z: f64::INFINITY,
            max_z: f64::NEG_INFINITY,
            rapid_length: 0.0,
            cut_length: 0.0,
            moves: self.moves.len(),
        };
        let mut previous: Option<Point3> = None;
        for mov in &self.moves {
            if !mov.to.is_finite() {
                return Err(CamError::NonFiniteMove);
            }
            mov.cut_feed()?;
            stats.min_z = stats.min_z.min(mov.to.z);
            stats.max_z = stats.max_z.max(mov.to.z);
            let length = match previous {
                Some(from) => mov.length_from(from)?,
                None if mov.arc.is_some() => return Err(CamError::ArcWithoutStart),
                None => 0.0,
            };
            if mov.kind.is_rapid() {
                stats.rapid_length += length;
            } else {
                stats.cut_length += length;
            }
            previous = Some(mov.to);
        }
        if self.moves.is_empty() {
            stats.min_z = 0.0;
            stats.max_z = 0.0;
        }
        Ok(stats)
    }

    pub fn validate(&self) -> Result<(), CamError> {
        self.stats().map(|_| ())
    }
}
