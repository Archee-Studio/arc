use acadrust::CadDocument;
use acadrust::types::Handle;

use super::{MODEL, Page, filled, pages, pick, ports};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    pub centre: [f64; 2],
    pub half: [f64; 2],
    pub model: [f64; 2],
    pub scale: f64,
    pub plain: bool,
}

impl Opening {
    #[must_use]
    pub fn holds(&self, x: f64, y: f64) -> bool {
        (x - self.centre[0]).abs() <= self.half[0] + 1e-6
            && (y - self.centre[1]).abs() <= self.half[1] + 1e-6
    }

    #[must_use]
    pub fn model_of(&self, x: f64, y: f64) -> [f64; 2] {
        [
            (x - self.centre[0]).mul_add(self.scale, self.model[0]),
            (y - self.centre[1]).mul_add(self.scale, self.model[1]),
        ]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Space {
    pub owner: Handle,
    pub model: bool,
    pub openings: Vec<Opening>,
}

pub(in super::super) fn views(doc: &CadDocument, pages: &[Page]) -> Vec<String> {
    let model = pages.iter().filter(|page| page.name == MODEL);
    let sheets = pages.iter().filter(|page| page.name != MODEL);
    model
        .chain(sheets)
        .filter(|page| filled(doc, page))
        .map(|page| page.name.clone())
        .collect()
}

pub fn space(doc: &CadDocument, about: Option<&str>) -> Result<Option<Space>, String> {
    let all = pages(doc);
    let blank = !all.iter().any(|page| filled(doc, page));
    let chosen = if blank && about.is_none() {
        all.iter().position(|page| page.name == MODEL)
    } else {
        pick(doc, &all, about)?
    };
    let Some(page) = chosen.and_then(|index| all.get(index)) else {
        return Ok(None);
    };
    if page.name == MODEL {
        return Ok(Some(Space {
            owner: doc.header.model_space_block_handle,
            model: true,
            openings: Vec::new(),
        }));
    }
    let Some(owner) = page.layout.as_ref().map(|layout| layout.block_record) else {
        return Ok(None);
    };
    let openings = ports(doc, page)
        .into_iter()
        .filter(|port| port.height > 0.0 && port.width > 0.0)
        .map(|port| {
            let way = port.view_direction;
            let long = way.x.hypot(way.y).hypot(way.z);
            let twist = port.twist_angle.rem_euclid(std::f64::consts::TAU);
            let plain = (twist <= 1e-9 || std::f64::consts::TAU - twist <= 1e-9)
                && !port.status.non_rectangular_clipping
                && long > 0.0
                && way.x.hypot(way.y) <= 1e-9 * long
                && way.z > 0.0
                && port.view_height > 0.0
                && port.clip_boundary_handle.value() == 0;
            Opening {
                centre: [port.center.x, port.center.y],
                half: [port.width / 2.0, port.height / 2.0],
                model: [
                    port.view_center.x + port.view_target.x,
                    port.view_center.y + port.view_target.y,
                ],
                scale: if plain {
                    port.view_height / port.height
                } else {
                    1.0
                },
                plain,
            }
        })
        .filter(|opening| {
            [opening.centre, opening.half, opening.model]
                .iter()
                .flatten()
                .chain([&opening.scale])
                .all(|value| value.is_finite())
        })
        .collect();
    Ok(Some(Space {
        owner,
        model: false,
        openings,
    }))
}
