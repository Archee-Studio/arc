mod aligned;
mod diag;
mod error;
mod wire;

pub use aligned::{ALIGNMENT, AlignedView, align_up};
pub use diag::{DiagSink, Diagnostic, Fix, Severity, Span, VecSink};
pub use error::IoCodecError;
pub use wire::{WireReader, WireWriter};
