use std::f64::consts::TAU;

use crate::geom::{Point2, Point3};
use crate::toolpath::Turn;

use crate::cnc::error::CncError;

use super::{ArcMove, Motion, Segment};

fn strip_comments_into<'a>(line: &'a str, scratch: &'a mut String) -> &'a str {
    if !line.as_bytes().iter().any(|&b| b == b'(' || b == b';') {
        return line;
    }
    scratch.clear();
    let mut depth: u32 = 0;
    for ch in line.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ';' if depth == 0 => break,
            _ if depth == 0 => scratch.push(ch),
            _ => {}
        }
    }
    scratch.as_str()
}

fn parse_words_into(
    line: &str,
    number: usize,
    words: &mut Vec<(char, f64)>,
) -> Result<(), CncError> {
    words.clear();
    for token in line.split_whitespace() {
        let Some(letter) = token.chars().next() else {
            continue;
        };
        let Some(rest) = token.get(letter.len_utf8()..) else {
            continue;
        };
        if !letter.is_ascii_alphabetic() {
            return Err(CncError::Program {
                line: number,
                message: format!("`{token}` does not start with a word letter"),
            });
        }
        let value = rest.parse::<f64>().map_err(|_error| CncError::Program {
            line: number,
            message: format!("`{token}` has no numeric value"),
        })?;
        if !value.is_finite() {
            return Err(CncError::Program {
                line: number,
                message: format!("`{token}` must be finite"),
            });
        }
        words.push((letter.to_ascii_uppercase(), value));
    }
    Ok(())
}

fn sweep(center: Point2, start: Point2, end: Point2, turn: Turn) -> f64 {
    let clockwise = turn.is_clockwise();
    let from = start.minus(center);
    let to = end.minus(center);
    if from.distance(to) <= 1e-9 {
        return TAU;
    }
    let from_angle = from.y.atan2(from.x);
    let to_angle = to.y.atan2(to.x);
    let delta = if clockwise {
        (from_angle - to_angle).rem_euclid(TAU)
    } else {
        (to_angle - from_angle).rem_euclid(TAU)
    };
    if delta <= 0.0 { TAU } else { delta }
}

fn center_from_radius(
    start: Point2,
    end: Point2,
    radius: f64,
    turn: Turn,
    number: usize,
) -> Result<Point2, CncError> {
    let clockwise = turn.is_clockwise();
    let chord = end.minus(start);
    let distance = chord.norm();
    if distance <= 0.0 {
        return Err(CncError::Program {
            line: number,
            message: "an R arc needs distinct endpoints".into(),
        });
    }
    let magnitude = radius.abs();
    let half = distance / 2.0;
    if magnitude < half - 1e-9 {
        return Err(CncError::Program {
            line: number,
            message: "an R arc radius is shorter than half its chord".into(),
        });
    }
    let height_squared = magnitude * magnitude - half * half;
    let height = if height_squared > 0.0 {
        height_squared.sqrt()
    } else {
        0.0
    };
    let midpoint = Point2::new((start.x + end.x) / 2.0, (start.y + end.y) / 2.0);
    let perpendicular = Point2::new(-chord.y, chord.x).scale(1.0 / distance);
    let counter_clockwise = !clockwise;
    let minor = radius > 0.0;
    let sign = if counter_clockwise == minor {
        1.0
    } else {
        -1.0
    };
    Ok(midpoint.plus(perpendicular.scale(height * sign)))
}

pub(super) fn parse(program: &str, tolerance: f64) -> Result<Vec<Segment>, CncError> {
    let mut position = Point3::new(0.0, 0.0, 0.0);
    let mut motion: Option<Motion> = None;
    let mut feed: Option<f64> = None;
    let mut absolute = true;
    let mut metric = true;
    let mut segments = Vec::new();
    let mut comment_buf = String::new();
    let mut words_buf: Vec<(char, f64)> = Vec::new();
    for (index, raw) in program.lines().enumerate() {
        let number = index + 1;
        let line = strip_comments_into(raw, &mut comment_buf);
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed == "%" {
            continue;
        }
        let mut target = position;
        let mut i_word: Option<f64> = None;
        let mut j_word: Option<f64> = None;
        let mut r_word: Option<f64> = None;
        let mut has_coordinate = false;
        parse_words_into(trimmed, number, &mut words_buf)?;
        for &(letter, value) in &words_buf {
            match letter {
                'G' => {
                    if (0.0..0.5).contains(&value) {
                        motion = Some(Motion::Rapid);
                    } else if (0.5..1.5).contains(&value) {
                        motion = Some(Motion::Linear);
                    } else if value < 2.5 {
                        motion = Some(Motion::Clockwise);
                    } else if value < 3.5 {
                        motion = Some(Motion::CounterClockwise);
                    } else if (value - 21.0).abs() < 0.5 {
                        metric = true;
                    } else if (value - 90.0).abs() < 0.5 {
                        absolute = true;
                    } else if (value - 17.0).abs() < 0.5
                        || (value - 94.0).abs() < 0.5
                        || (value - 54.0).abs() < 0.5
                    {
                    } else {
                        return Err(CncError::Unsupported(format!("G{value}")));
                    }
                }
                'M' | 'S' | 'N' | 'O' => {}
                'F' => {
                    if value > 0.0 {
                        feed = Some(value);
                    } else {
                        return Err(CncError::Program {
                            line: number,
                            message: "feed must be positive".into(),
                        });
                    }
                }
                'I' => i_word = Some(value),
                'J' => j_word = Some(value),
                'R' => r_word = Some(value),
                'X' => {
                    target.x = value;
                    has_coordinate = true;
                }
                'Y' => {
                    target.y = value;
                    has_coordinate = true;
                }
                'Z' => {
                    target.z = value;
                    has_coordinate = true;
                }
                other => {
                    return Err(CncError::Unsupported(format!("{other}")));
                }
            }
        }
        if !metric {
            return Err(CncError::Unsupported("G20 (inch)".into()));
        }
        if !absolute {
            return Err(CncError::Unsupported("G91 (incremental)".into()));
        }
        let Some(motion) = motion else {
            continue;
        };
        let has_arc_word = i_word.is_some() || j_word.is_some() || r_word.is_some();
        if !has_coordinate && !(motion.is_arc() && has_arc_word) {
            continue;
        }
        if motion.is_arc() {
            if (target.z - position.z).abs() > tolerance {
                return Err(CncError::Program {
                    line: number,
                    message: "a helical arc is not provable".into(),
                });
            }
            let start = position.xy();
            let end = target.xy();
            let (center, radius) = if let Some(radius) = r_word {
                if has_coordinate && start.distance(end) <= 1e-9 {
                    return Err(CncError::Program {
                        line: number,
                        message: "an R arc needs distinct endpoints".into(),
                    });
                }
                let center = center_from_radius(start, end, radius, motion.turn(), number)?;
                (center, radius.abs())
            } else {
                let offset = Point2::new(i_word.unwrap_or(0.0), j_word.unwrap_or(0.0));
                if offset.norm() <= 0.0 {
                    return Err(CncError::Program {
                        line: number,
                        message: "an arc needs I/J or R".into(),
                    });
                }
                (start.plus(offset), offset.norm())
            };
            let end_radius = center.distance(end);
            let radius_error = (radius - end_radius).abs();
            if radius_error > tolerance {
                return Err(CncError::Program {
                    line: number,
                    message: format!("arc radius {radius} at the start is {end_radius} at the end"),
                });
            }
            let sweep = sweep(center, start, end, motion.turn());
            segments.push(Segment {
                line: number,
                from: position,
                to: target,
                rapid: false,
                feed,
                arc: Some(ArcMove {
                    center,
                    clockwise: motion.clockwise(),
                    radius,
                    sweep,
                    radius_error,
                }),
            });
        } else {
            if has_arc_word {
                return Err(CncError::Program {
                    line: number,
                    message: "an I/J/R word with no arc motion".into(),
                });
            }
            segments.push(Segment {
                line: number,
                from: position,
                to: target,
                rapid: motion == Motion::Rapid,
                feed,
                arc: None,
            });
        }
        position = target;
    }
    Ok(segments)
}
