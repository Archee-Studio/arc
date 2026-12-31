use arc_kernel::solid::{Body, Box3, V3};

use crate::ink::flat::Stroke;
use crate::project::view::camera::Camera;
use crate::project::view::look::explode;
use crate::project::view::look::shade;
use crate::project::view::open::{Mode, Spot};
use crate::project::view::sections::CutSpec;
use crate::project::view::sight::Plane;

pub(super) struct IsoPlan {
    pub(super) bodies: Option<Vec<Body>>,
    pub(super) trails: Vec<Stroke>,
    pub(super) octant: Option<shade::cutaway::Octant>,
    pub(super) cut_mask: Option<Vec<bool>>,
    pub(super) kept_indices: Option<Vec<usize>>,
    pub(super) is_explode: bool,
}

pub(super) fn plan(
    bodies: &[Body],
    keep: &[bool],
    spots: &[Spot],
    reach: &Box3,
    camera: &Camera,
) -> IsoPlan {
    if let Some(spot) = spots
        .iter()
        .find(|s| s.shows("iso") && s.mode() == Mode::Explode)
    {
        let exploded = explode::compute_for(bodies, spot);
        let trails = explode::trail_strokes(&exploded.trails, camera);
        return IsoPlan {
            bodies: Some(exploded.bodies),
            trails,
            octant: None,
            cut_mask: None,
            kept_indices: Some(exploded.kept_indices),
            is_explode: true,
        };
    }
    if let Some(spot) = spots
        .iter()
        .find(|s| s.shows("iso") && s.mode() == Mode::Section)
    {
        let origin = if spot.around.size().size() > 1e-3 {
            spot.around.middle()
        } else {
            reach.middle()
        };
        let oct = shade::cutaway::Octant::facing(origin, camera);
        let mut cut_bodies = Vec::with_capacity(bodies.len());
        let mut cut_mask = Vec::with_capacity(bodies.len());
        for (i, body) in bodies.iter().enumerate() {
            let skip = keep.get(i).copied().unwrap_or(false) || spot.excludes(&body.path);
            if !skip && let Some(cut) = shade::cutaway::octant_cut(body, &oct) {
                cut_bodies.push(cut);
                cut_mask.push(true);
            } else {
                cut_bodies.push(body.clone());
                cut_mask.push(false);
            }
        }
        return IsoPlan {
            bodies: Some(cut_bodies),
            trails: Vec::new(),
            octant: Some(oct),
            cut_mask: Some(cut_mask),
            kept_indices: None,
            is_explode: false,
        };
    }
    IsoPlan {
        bodies: None,
        trails: Vec::new(),
        octant: None,
        cut_mask: None,
        kept_indices: None,
        is_explode: false,
    }
}

pub(super) fn shades(
    base_bodies: &[Body],
    plan: &IsoPlan,
    materials: &[Option<String>],
    camera: Camera,
    shaded: Option<bool>,
) -> Vec<(Vec<crate::ink::flat::P2>, f64, [f32; 3])> {
    let on = if plan.is_explode {
        shaded == Some(true)
    } else {
        shaded.unwrap_or(true)
    };
    if !on {
        return Vec::new();
    }
    if plan.octant.is_some() {
        return shade::iso(
            base_bodies,
            materials,
            camera,
            plan.octant.as_ref(),
            plan.cut_mask.as_deref(),
        );
    }
    let target = plan.bodies.as_deref().unwrap_or(base_bodies);
    let mapped: Option<Vec<Option<String>>> = plan.kept_indices.as_ref().map(|idxs| {
        idxs.iter()
            .map(|&i| materials.get(i).cloned().unwrap_or(None))
            .collect()
    });
    let mats = mapped.as_deref().unwrap_or(materials);
    shade::iso(target, mats, camera, None, None)
}

pub(super) fn half_cut(name: &str, camera: &Camera, sections: &[CutSpec]) -> Option<(usize, Plane)> {
    if !is_half(name) || camera.toward.x.abs() <= 0.99 {
        return None;
    }
    sections.iter().enumerate().find_map(|(idx, spec)| {
        let CutSpec::At(x) = spec else { return None };
        Some((
            idx,
            Plane {
                at: V3::X * *x,
                toward: camera.toward,
            },
        ))
    })
}

pub(super) fn leftover_sections(
    names: &[String],
    sections: &[CutSpec],
) -> Vec<CutSpec> {
    let used: Vec<usize> = names
        .iter()
        .filter_map(|name| {
            let cam = Camera::named(name)?;
            half_cut(name, &cam, sections).map(|(idx, _)| idx)
        })
        .collect();
    sections
        .iter()
        .enumerate()
        .filter(|(idx, _)| !used.contains(idx))
        .map(|(_, spec)| spec.clone())
        .collect()
}

pub(super) fn is_half(name: &str) -> bool {
    name == "half" || name.starts_with("half_")
}

pub(super) fn half_side(
    name: &str,
    asked: crate::project::view::open::Side,
    explicit: bool,
) -> crate::project::view::open::Side {
    if !explicit && name.starts_with("half_") {
        crate::project::view::open::Side::Right
    } else {
        asked
    }
}

pub(super) fn views_of(node: &arc_machine::Node) -> Vec<String> {
    match node.hint("cad", "views") {
        Some(arc_machine::Value::List(items)) => items
            .iter()
            .filter_map(|item| item.text().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

pub(super) fn stands_for(asked: &str, name: &str, drawn: &[String]) -> bool {
    let same = || Camera::named(asked).is_some_and(|own| Camera::named(name) == Some(own));
    asked == name || (!drawn.iter().any(|own| own == asked) && same())
}

pub(super) fn no_hatch(root: &arc_machine::Node, body: &Body) -> bool {
    let base = body.path.split('#').next().unwrap_or("");
    let start = root.path.len() + 1;
    let mut local = base.get(start..).unwrap_or("");
    loop {
        if let Some(node) = root.find(local)
            && node.hint("cad", "hatch").and_then(arc_machine::Value::flag) == Some(false)
        {
            return true;
        }
        let Some((upper, _)) = local.rsplit_once('.') else {
            break;
        };
        local = upper;
    }
    false
}

pub(super) fn cell_for(name: &str) -> Option<(i32, i32)> {
    match name {
        "half_left" => Some((0, 1)),
        "half_right" => Some((0, -1)),
        "half_top" => Some((1, 0)),
        _ => None,
    }
}

pub(super) fn sync_traces(views: &mut [crate::layout::sheet::View]) {
    let cut_ats: Vec<(char, arc_kernel::solid::V3)> = views
        .iter()
        .filter_map(|view| {
            let at = view
                .planes
                .iter()
                .find_map(|(plane, around)| around.is_none().then_some(plane.at))?;
            let title = view.title.as_deref()?;
            let (left, right) = title.split_once('-')?;
            let mut chars = left.chars();
            let mark = chars.next()?;
            (left == right && chars.next().is_none()).then_some((mark, at))
        })
        .collect();
    for view in views {
        for center in &mut view.centers {
            if let crate::project::view::lines::Center::Trace {
                at,
                mark,
                look,
                reach,
            } = center
            {
                if let Some((_, real_at)) = cut_ats.iter().find(|(m, _)| m == mark) {
                    *at = *real_at;
                }
                *reach = crate::project::view::lines::met(
                    &view.strokes,
                    &view.camera,
                    (*at, *look),
                    *reach,
                );
            }
        }
    }
}
