mod dedup;
mod font;
mod page;
mod pdf;
mod png;
mod svg;
mod zoom;

pub use font::{Font, TALL};
pub use page::{Mark, Plot, Step, traced};
pub use pdf::{pdf, pdf_plot, pdf_plots, pdf_set};
pub use png::{Crop, png, png_crop, png_plot, png_sheet_crop};
pub use svg::{svg_plot, svg_plot_colored};
pub use zoom::{zoom_plot_png, zoom_png};
