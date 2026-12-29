use arc_compiler::air::Digest;
use arc_kernel::mesh::{MeshError, TriMesh};
use thiserror::Error;

pub use crate::codec::plain_dxf::encode_dxf;
pub use crate::codec::plain_svg::encode_svg;
pub use crate::layout::plain::{
    IsoScale, ProjectionKind, Rect2D, SheetSize, TitleBlock, pick_iso_scale,
};
pub use crate::project::plain::{ProjectedView, Seg2D, ViewDir, project_mesh, try_project_mesh};

pub(crate) use crate::layout::plain as sheet;
use crate::layout::plain::{ViewExtents, compute_border_and_title, compute_three_view_boxes};

#[derive(Debug, Error)]
pub enum PlainError {
    #[error(transparent)]
    Mesh(#[from] MeshError),
    #[error("{name} must be finite and positive, got {value}")]
    InvalidDimension { name: &'static str, value: f64 },
    #[error(
        "a {width_mm:.3} x {height_mm:.3} mm model has no ISO 5455 scale for {avail_w_mm:.3} x {avail_h_mm:.3} mm"
    )]
    ScaleOutOfRange {
        width_mm: f64,
        height_mm: f64,
        avail_w_mm: f64,
        avail_h_mm: f64,
    },
    #[error("the title is empty")]
    EmptyTitle,
    #[error("the standard code is empty")]
    EmptyStandardCode,
    #[error("the views and the title block do not fit on {sheet}")]
    LayoutOverlap { sheet: &'static str },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlacedView {
    pub view: ProjectedView,
    pub viewbox: Rect2D,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SheetLayout {
    pub sheet: SheetSize,
    pub projection: ProjectionKind,
    pub scale: IsoScale,
    pub border: Rect2D,
    pub title_block: TitleBlock,
    pub views: Vec<PlacedView>,
}

pub fn compose_sheet(
    title: &str,
    standard_code: &str,
    world_digest: Digest,
    mesh: &TriMesh,
    sheet: SheetSize,
    proj: ProjectionKind,
) -> Result<SheetLayout, PlainError> {
    if title.trim().is_empty() {
        return Err(PlainError::EmptyTitle);
    }
    if standard_code.trim().is_empty() {
        return Err(PlainError::EmptyStandardCode);
    }

    let front = try_project_mesh(mesh, ViewDir::Front)?;
    if front.is_empty() {
        return Err(PlainError::Mesh(arc_kernel::mesh::MeshError::EmptyMesh));
    }
    let top = try_project_mesh(mesh, ViewDir::Top)?;
    let left = try_project_mesh(mesh, ViewDir::Left)?;

    let (border, title_rect, views_zone) = compute_border_and_title(sheet);
    let ext = ViewExtents {
        front_w_m: front.width(),
        front_h_m: front.height(),
        top_w_m: top.width(),
        top_h_m: top.height(),
        left_w_m: left.width(),
        left_h_m: left.height(),
    };
    let (scale, front_box, top_box, left_box) =
        compute_three_view_boxes(views_zone, ext, proj, sheet)?;

    if !border.contains_rect(title_rect)
        || !border.contains_rect(views_zone)
        || front_box.overlaps(title_rect)
        || top_box.overlaps(title_rect)
        || left_box.overlaps(title_rect)
    {
        return Err(PlainError::LayoutOverlap {
            sheet: sheet.code(),
        });
    }

    let title_block = TitleBlock {
        rect: title_rect,
        title: title.to_owned(),
        standard_code: standard_code.to_owned(),
        projection_label: proj.label().to_owned(),
        sheet_code: sheet.code().to_owned(),
        scale_label: scale.label(),
        world_digest_hex: world_digest.to_string(),
    };

    Ok(SheetLayout {
        sheet,
        projection: proj,
        scale,
        border,
        title_block,
        views: vec![
            PlacedView {
                view: front,
                viewbox: front_box,
            },
            PlacedView {
                view: top,
                viewbox: top_box,
            },
            PlacedView {
                view: left,
                viewbox: left_box,
            },
        ],
    })
}
