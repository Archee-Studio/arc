mod codec;
pub mod drawing_2d;
mod drawing_2d_svg;
pub mod drawing_pack;
mod emit;
mod error;
mod glb_anim;
mod glb_scene;
mod inspect;
mod session;
mod types;

pub const API_VERSION: &str = "0.1.0";

pub use codec::{
    encode_check_json, encode_emit_json, encode_map_json, encode_norm_ref_json, json_escape,
};
pub use error::ApiError;
pub use session::ArcSession;
pub use types::{
    CheckOutput, EmitOutput, EmitView, EmittedArtifact, EvalOutput, FmtOutput, LinkOutput,
    LintFindingOutput, LintOutput, MapOutput, NormRefOutput, RewriteOutput,
};
