use arc_kernel::solid::{FeatureKind, Outline, Pose, Shape, Trim, V3};

use super::bevel::Bevel;
use super::build::{Sizes, corners, flat};
use super::tilt::Face;
use super::trim::{self, Wall, trims};
use crate::value::Wrong;

const OVER: f64 = 1.0;

struct Lean {
    slope: f64,
    low: f64,
    high: f64,
    widens: bool,
}

impl Lean {
    fn wedge(&self, face: f64, frame: Pose, length: f64) -> Trim {
        let (low, high) = (self.low - OVER, self.high + OVER);
        let deep = |z: f64| {
            let run = if self.widens {
                self.high - z
            } else {
                z - self.low
            };
            face - run * self.slope
        };
        let far = face + OVER + self.slope * (high - low);
        Trim {
            shape: Shape::Extrude {
                outline: Outline {
                    vertices: vec![
                        flat(deep(low), low),
                        flat(far, low),
                        flat(far, high),
                        flat(deep(high), high),
                    ],
                },
                length,
            },
            pose: frame,
            kind: FeatureKind::Draft,
        }
    }
}

fn thin(most: f64) -> Wrong {
    let most = (most.to_degrees() * 10.0 - 1e-6).floor() / 10.0;
    Wrong::new(
        "the draft closes the shape before its far end",
        format!("the largest that fits is {most} deg; or make the shape wider or shorter"),
    )
}

fn narrow_span(sizes: &Sizes<'_>, outline: &Outline, length: f64, slope: f64) -> Result<(), Wrong> {
    let (low, high) = outline.bounds();
    let (wide, tall) = (high.0 - low.0, high.1 - low.1);
    let least = wide.min(tall);
    let draft_deep = slope * length;
    let remaining = least - 2.0 * draft_deep;
    if remaining <= 1e-6 {
        return Err(thin((least / (2.0 * length)).atan()));
    }
    let widens = sizes.cut();
    let narrow_end = if widens { "start" } else { "end" };
    let narrow_round = sizes.length(&format!("{narrow_end}_round")).unwrap_or(0.0);
    let narrow_chamfer = sizes.bevel(&format!("{narrow_end}_chamfer"))?.deep;
    let trim_deep = narrow_round.max(narrow_chamfer);
    if trim_deep > 0.0 && 2.0 * trim_deep >= remaining {
        return Err(Wrong::new(
            format!("the `{narrow_end}` round or chamfer exceeds the drafted end width"),
            format!(
                "use a value smaller than {:.1} mm or reduce `draft`",
                remaining * 0.5
            ),
        ));
    }
    Ok(())
}

fn pulled(sizes: &Sizes<'_>) -> Result<bool, Wrong> {
    let pull = sizes.fields.iter().find(|(name, _)| name == "pull");
    match pull.and_then(|(_, value)| value.text()) {
        None | Some("end") => Ok(false),
        Some("up") => Ok(true),
        Some(other) => Err(Wrong::new(
            format!("there is no pull `{other}`"),
            "use \"end\", along the axis, or \"up\", up the height or outline",
        )),
    }
}

fn span(sizes: &Sizes<'_>) -> (f64, f64) {
    sizes.length("height").map_or_else(
        || {
            corners(sizes.list("outline")).map_or((0.0, 0.0), |outline| {
                let (low, high) = outline.bounds();
                (low.1, high.1)
            })
        },
        |tall| (-0.5 * tall, 0.5 * tall),
    )
}

pub(super) fn run(sizes: &Sizes<'_>) -> Option<(bool, f64)> {
    let angle = sizes.length("draft").filter(|angle| *angle > 1e-12)?;
    let up = pulled(sizes).unwrap_or(false);
    let (low, high) = span(sizes);
    let run = if up {
        high - low
    } else {
        sizes.length("length")?
    };
    Some((up, run * angle.tan()))
}

pub(super) fn walled(sizes: &Sizes<'_>, length: f64, last: bool) -> Wall {
    let lean = sizes.length("draft").unwrap_or(0.0);
    if pulled(sizes).unwrap_or(false) {
        Wall::default()
    } else if last == sizes.cut() {
        Wall {
            inward: 0.0,
            lean: -lean,
        }
    } else {
        Wall {
            inward: lean.tan() * length,
            lean,
        }
    }
}

pub(super) fn tilted(
    sizes: &Sizes<'_>,
    outline: &Outline,
    length: f64,
    last: bool,
) -> Result<Option<(Vec<Face>, Face)>, Wrong> {
    let angle = sizes.length("draft").unwrap_or(0.0);
    if angle.abs() < 1e-12 || !pulled(sizes)? {
        return Ok(None);
    }
    let (low, high) = span(sizes);
    let (full, rise) = if sizes.cut() {
        (high, -angle.sin())
    } else {
        (low, angle.sin())
    };
    let boxed = sizes.length("width").is_some();
    let end = if last {
        Face {
            at: V3::new(length, 0.0, full),
            out: V3::new(angle.cos(), 0.0, rise),
        }
    } else {
        Face {
            at: V3::new(0.0, 0.0, full),
            out: V3::new(-angle.cos(), 0.0, rise),
        }
    };
    let area: f64 = outline
        .chords(1e-2)
        .iter()
        .map(|(a, b)| a.0.mul_add(b.1, -(b.0 * a.1)))
        .sum();
    let sign = if area < 0.0 { -1.0 } else { 1.0 };
    let wall = |edge: arc_kernel::solid::Edge| {
        let (y, z) = edge.normal(0.5);
        let round = edge.round().is_some();
        let out = if round {
            V3::default()
        } else if boxed && z.abs() < 0.5 {
            V3::new(0.0, y * sign * angle.cos(), rise)
        } else {
            V3::new(0.0, y * sign, z * sign)
        };
        Face {
            at: V3::new(0.0, edge.a.0, if boxed && z.abs() < 0.5 { full } else { edge.a.1 }),
            out,
        }
    };
    Ok(Some((outline.edges().map(wall).collect(), end)))
}

pub(super) fn leant(sizes: &Sizes<'_>, name: &str, face: Pose) -> Pose {
    let angle = sizes.length("draft").unwrap_or(0.0);
    let ends = matches!(name, "start" | "end");
    let up = pulled(sizes).unwrap_or(false);
    let still = matches!(name, "top" | "bottom") || (!ends && sizes.length("width").is_none());
    if angle.abs() < 1e-12 || (up && still) || (!up && ends) {
        return face;
    }
    let widens = sizes.cut();
    let (way, low, high) = if up {
        let (low, high) = span(sizes);
        (V3::Z, low, high)
    } else {
        (V3::X, 0.0, sizes.length("length").unwrap_or(0.0))
    };
    let full = if widens { high } else { low };
    let lean = if widens { -angle } else { angle };
    let (sin, cos) = lean.sin_cos();
    let out = face.x * cos + way * sin;
    let deep = (full - way.dot(face.at)).abs() * angle.tan();
    let across = if face.y.dot(way).abs() > 0.5 {
        way * cos - face.x * sin
    } else {
        face.y
    };
    Pose::new(face.at - face.x * deep, out, across)
}

pub(super) fn drafted(
    sizes: &Sizes<'_>,
    outline: &Outline,
    length: f64,
) -> Result<Vec<Trim>, Wrong> {
    let angle = sizes.length("draft").unwrap_or(0.0);
    if angle.abs() < 1e-12 {
        return Ok(Vec::new());
    }
    if !(0.0..std::f64::consts::FRAC_PI_4).contains(&angle) {
        return Err(Wrong::new(
            "`draft` must be above 0 deg and below 45 deg",
            "a casting takes 1 deg to 3 deg",
        ));
    }
    let slope = angle.tan();
    let (low, high) = outline.bounds();
    let (wide, tall) = (high.0 - low.0, high.1 - low.1);
    let widens = sizes.cut();
    if !pulled(sizes)? {
        narrow_span(sizes, outline, length, slope)?;
        let size = Bevel {
            along: length,
            deep: slope * length,
            angle: None,
        };
        let raws = match trims(
            outline,
            length,
            trim::Trim {
                size,
                round: false,
                last: !widens,
                wall: Wall::default(),
            },
        ) {
            Ok(raws) => raws,
            Err(_) => {
                return Err(Wrong::new(
                    "a sharp inner corner, or a corner radius smaller than the draft takes, cannot lean",
                    "give the inner corner a radius, make the radius larger, or join two simpler shapes",
                ));
            }
        };
        let trim = |raw: super::Raw| Trim {
            shape: raw.shape,
            pose: raw.pose,
            kind: FeatureKind::Draft,
        };
        return Ok(raws.into_iter().map(trim).collect());
    }
    let boxed = sizes.length("width").is_some();
    let least = if boxed { length.min(wide) } else { length };
    if 2.0 * slope * tall >= least {
        return Err(thin((least / (2.0 * tall)).atan()));
    }
    let lean = Lean {
        slope,
        low: low.1,
        high: high.1,
        widens,
    };
    let (run, back) = (wide + 2.0 * OVER, length + 2.0 * OVER);
    let across = |x: f64, y: f64, way: V3, out: V3| Pose::new(V3::new(x, y, 0.0), way, out);
    let mut out = vec![
        lean.wedge(length, across(0.0, high.0 + OVER, -V3::Y, V3::X), run),
        lean.wedge(0.0, across(0.0, low.0 - OVER, V3::Y, -V3::X), run),
    ];
    if boxed {
        out.push(lean.wedge(high.0, across(-OVER, 0.0, V3::X, V3::Y), back));
        out.push(lean.wedge(-low.0, across(length + OVER, 0.0, -V3::X, -V3::Y), back));
    }
    Ok(out)
}
