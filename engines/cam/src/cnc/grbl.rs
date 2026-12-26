use crate::toolpath::{MoveKind, Toolpath};

use crate::cnc::error::CncError;

const DECIMALS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrblPost {
    pub spindle_rpm: Option<u32>,
    pub feed: Option<f64>,
    pub plunge_feed: Option<f64>,
}

fn feed_for(kind: MoveKind, feed: Option<f64>, post: &GrblPost) -> Option<f64> {
    match kind {
        MoveKind::Rapid | MoveKind::Retract => None,
        MoveKind::Feed => feed.or(post.feed),
        MoveKind::Plunge => feed.or(post.plunge_feed).or(post.feed),
    }
}

pub fn post_grbl(toolpath: &Toolpath, post: &GrblPost) -> Result<String, CncError> {
    let decimals = DECIMALS;
    let mut lines: Vec<String> = vec![
        "(ARC GRBL)".to_string(),
        "G21".to_string(),
        "G90".to_string(),
        "G17".to_string(),
        "G94".to_string(),
    ];
    if let Some(rpm) = post.spindle_rpm {
        lines.push(format!("M3 S{rpm}"));
    }
    for mov in &toolpath.moves {
        let (x, y, z) = (mov.to.x, mov.to.y, mov.to.z);
        match mov.kind {
            MoveKind::Rapid | MoveKind::Retract => {
                if mov.arc.is_some() {
                    return Err(CncError::Unsupported("rapid arc".into()));
                }
                lines.push(format!(
                    "G0 X{x:.decimals$} Y{y:.decimals$} Z{z:.decimals$}"
                ));
            }
            MoveKind::Feed | MoveKind::Plunge => {
                let feed = feed_for(mov.kind, mov.feed, post).ok_or(CncError::MissingFeed)?;
                if let Some(arc) = mov.arc {
                    let code = if arc.turn.is_clockwise() { "G2" } else { "G3" };
                    lines.push(format!(
                        "{code} X{x:.decimals$} Y{y:.decimals$} Z{z:.decimals$} I{:.decimals$} J{:.decimals$} F{feed:.decimals$}",
                        arc.i, arc.j
                    ));
                } else {
                    lines.push(format!(
                        "G1 X{x:.decimals$} Y{y:.decimals$} Z{z:.decimals$} F{feed:.decimals$}"
                    ));
                }
            }
        }
    }
    lines.push("M5".to_string());
    lines.push("M30".to_string());
    let mut text = lines.join("\n");
    text.push('\n');
    Ok(text)
}
