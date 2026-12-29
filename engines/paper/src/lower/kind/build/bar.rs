use std::f64::consts::FRAC_PI_8;

use arc_kernel::solid::{FeatureKind, Outline, Vertex};

use super::super::bevel::Bevel;
use super::{Sizes, ends, flat, tidy_tagged};
use crate::lower::value::Wrong;

fn bevel_kind(bevel: Bevel) -> FeatureKind {
    if bevel.along > 0.0 || bevel.deep > 0.0 {
        FeatureKind::Chamfer
    } else {
        FeatureKind::Plain
    }
}

pub(super) fn bar(sizes: &Sizes<'_>, inner: f64) -> Result<(Outline, Vec<FeatureKind>), Wrong> {
    let mouth = inner <= 0.0 && sizes.cut();
    let radius = sizes.length("d").unwrap_or(0.0) / 2.0;
    let length = sizes.length("length").unwrap_or(0.0);
    let size = |name: &str| sizes.length(name).unwrap_or(0.0);
    let [(chamfer, round), (last_chamfer, last_round)] = ends(sizes)?;
    let (flare, last_flare) = (size("start_fillet"), size("end_fillet"));
    let (hollow, last_hollow) = (sizes.bevel("start_mouth")?, sizes.bevel("end_mouth")?);
    let narrow = |size: Bevel, round: bool| if mouth && !round { 0.0 } else { size.deep };
    if chamfer.along.max(flare) + last_chamfer.along.max(last_flare) > length + 1e-9
        || hollow.along + last_hollow.along > length + 1e-9
        || narrow(chamfer, round) + hollow.deep > radius - inner
        || narrow(last_chamfer, last_round) + last_hollow.deep > radius - inner
    {
        return Err(Wrong::new(
            "the chamfers or fillets are larger than the shape",
            "make them smaller",
        ));
    }
    let bulge = FRAC_PI_8.tan();
    let wide = |fillet: f64, size: Bevel, round: bool| {
        if fillet <= 0.0 && mouth && !round {
            (size, 0.0, FeatureKind::Chamfer)
        } else {
            (Bevel::even(fillet), bulge, FeatureKind::Fillet)
        }
    };
    let (flare, rise, flare_kind) = wide(flare, chamfer, round);
    let (last_flare, last_rise, last_flare_kind) = wide(last_flare, last_chamfer, last_round);
    let curve = |round: bool| if round { -bulge } else { 0.0 };
    let mut vertices = vec![
        (flat(hollow.along, inner), bevel_kind(hollow)),
        (flat(0.0, inner + hollow.deep), FeatureKind::Plain),
    ];
    if flare.along > 0.0 {
        vertices.push((
            Vertex {
                x: 0.0,
                y: radius + flare.deep,
                bulge: rise,
            },
            flare_kind,
        ));
        vertices.push((flat(flare.along, radius), FeatureKind::Plain));
    } else {
        vertices.push((
            Vertex {
                bulge: curve(round),
                ..flat(0.0, radius - chamfer.deep)
            },
            if round {
                FeatureKind::Round
            } else {
                bevel_kind(chamfer)
            },
        ));
        vertices.push((flat(chamfer.along, radius), FeatureKind::Plain));
    }
    if last_flare.along > 0.0 {
        vertices.push((
            Vertex {
                x: length - last_flare.along,
                y: radius,
                bulge: last_rise,
            },
            last_flare_kind,
        ));
        vertices.push((flat(length, radius + last_flare.deep), FeatureKind::Plain));
    } else {
        vertices.push((
            Vertex {
                bulge: curve(last_round),
                ..flat(length - last_chamfer.along, radius)
            },
            if last_round {
                FeatureKind::Round
            } else {
                bevel_kind(last_chamfer)
            },
        ));
        vertices.push((flat(length, radius - last_chamfer.deep), FeatureKind::Plain));
    }
    vertices.push((
        flat(length, inner + last_hollow.deep),
        bevel_kind(last_hollow),
    ));
    vertices.push((flat(length - last_hollow.along, inner), FeatureKind::Plain));
    Ok(tidy_tagged(vertices))
}
