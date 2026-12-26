use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct SheetOp {
    pub id: String,
    #[serde(default)]
    pub author: Author,
    #[serde(default)]
    pub handles: Vec<String>,
    #[serde(flatten)]
    pub act: Act,
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Author {
    #[default]
    User,
    Agent,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", content = "params", rename_all = "snake_case")]
pub enum Act {
    Move(Shift),
    Copy(CopyShift),
    Delete(Nothing),
    Rotate(Turn),
    Scale(Grow),
    Mirror(Line),
    SetProps(Props),
    Create(Create),
    Replace(Replacement),
    Group(Bunch),
    Layer(LayerAction),
    Xref(XrefAction),
    Att(AttValue),
}

impl Act {
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Move(_) => "move",
            Self::Copy(_) => "copy",
            Self::Delete(_) => "delete",
            Self::Rotate(_) => "rotate",
            Self::Scale(_) => "scale",
            Self::Mirror(_) => "mirror",
            Self::SetProps(_) => "set_props",
            Self::Create(_) => "create",
            Self::Replace(_) => "replace",
            Self::Group(_) => "group",
            Self::Layer(_) => "layer",
            Self::Xref(_) => "xref",
            Self::Att(_) => "att",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Bunch {
    pub action: BunchVerb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BunchVerb {
    Make,
    Split,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct Shift {
    pub dx: f64,
    pub dy: f64,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct CopyShift {
    pub dx: f64,
    pub dy: f64,
    #[serde(default)]
    pub new_handles: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Nothing {}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct Turn {
    pub angle: f64,
    pub cx: f64,
    pub cy: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct Grow {
    pub cx: f64,
    pub cy: f64,
    pub factor: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct Line {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Paint {
    Index(i16),
    Rgb(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Props {
    #[serde(default)]
    pub color: Option<Paint>,
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub linetype: Option<String>,
    #[serde(default)]
    pub lineweight: Option<i16>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Create {
    pub cmd: String,
    pub items: Vec<Item>,
    #[serde(default)]
    pub new_handles: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<Side>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Sheet,
    Model,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Look {
    pub layer: String,
    #[serde(default, rename = "c")]
    pub color: Option<Paint>,
    #[serde(default, rename = "lt")]
    pub linetype: Option<String>,
    #[serde(default, rename = "lw")]
    pub lineweight: Option<i16>,
    #[serde(default, rename = "lz", skip_serializing_if = "Option::is_none")]
    pub linetype_scale: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "t")]
pub enum Item {
    #[serde(rename = "L")]
    Line {
        #[serde(flatten)]
        look: Look,
        p: Vec<f64>,
    },
    #[serde(rename = "P")]
    Poly {
        #[serde(flatten)]
        look: Look,
        p: Vec<f64>,
        #[serde(default)]
        b: Option<Vec<f64>>,
        #[serde(default)]
        z: bool,
    },
    #[serde(rename = "R")]
    Rect {
        #[serde(flatten)]
        look: Look,
        p: Vec<f64>,
    },
    #[serde(rename = "C")]
    Circle {
        #[serde(flatten)]
        look: Look,
        p: Vec<f64>,
        r: f64,
    },
    #[serde(rename = "A")]
    Arc {
        #[serde(flatten)]
        look: Look,
        p: Vec<f64>,
        r: f64,
        a: Vec<f64>,
    },
    #[serde(rename = "T")]
    Text {
        #[serde(flatten)]
        look: Look,
        p: Vec<f64>,
        s: String,
        ht: f64,
        #[serde(default)]
        ro: Option<f64>,
    },
    #[serde(rename = "H")]
    Hatch {
        #[serde(flatten)]
        look: Look,
        ls: Vec<Vec<f64>>,
        pn: String,
        #[serde(default)]
        an: Option<f64>,
        #[serde(default)]
        sc: Option<f64>,
    },
    #[serde(rename = "E")]
    Ellipse {
        #[serde(flatten)]
        look: Look,
        p: Vec<f64>,
        m: Vec<f64>,
        q: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        a: Option<Vec<f64>>,
    },
    #[serde(rename = "I")]
    Insert {
        #[serde(flatten)]
        look: Look,
        bk: String,
        p: Vec<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sx: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sy: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ro: Option<f64>,
    },
    #[serde(rename = "M")]
    Words {
        #[serde(flatten)]
        look: Look,
        p: Vec<f64>,
        s: String,
        ht: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ro: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        j: Option<u8>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wd: Option<f64>,
    },
    #[serde(rename = "G")]
    Leader {
        #[serde(flatten)]
        look: Look,
        p: Vec<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    #[serde(rename = "D")]
    Dimension {
        #[serde(flatten)]
        look: Look,
        p: Vec<f64>,
        at: Vec<f64>,
        dm: Measure,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ro: Option<f64>,
    },
}

impl Item {
    #[must_use]
    pub const fn look(&self) -> &Look {
        match self {
            Self::Line { look, .. }
            | Self::Poly { look, .. }
            | Self::Rect { look, .. }
            | Self::Circle { look, .. }
            | Self::Arc { look, .. }
            | Self::Text { look, .. }
            | Self::Hatch { look, .. }
            | Self::Ellipse { look, .. }
            | Self::Insert { look, .. }
            | Self::Words { look, .. }
            | Self::Leader { look, .. }
            | Self::Dimension { look, .. } => look,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Measure {
    Linear,
    Aligned,
    Radius,
    Diameter,
    Angular,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Replacement {
    Geometry {
        items: Vec<Item>,
    },
    Trim {
        edges: Vec<String>,
        #[serde(default)]
        new_handles: Vec<String>,
        x: f64,
        y: f64,
    },
    Extend {
        bounds: Vec<String>,
        x: f64,
        y: f64,
    },
    Offset {
        distance: f64,
        #[serde(default)]
        new_handles: Vec<String>,
    },
    Fillet {
        ax: f64,
        ay: f64,
        bx: f64,
        by: f64,
        radius: f64,
        #[serde(default)]
        new_handles: Vec<String>,
    },
    Chamfer {
        ax: f64,
        ay: f64,
        bx: f64,
        by: f64,
        d1: f64,
        d2: f64,
        #[serde(default)]
        new_handles: Vec<String>,
    },
    RoundVertex {
        index: usize,
        radius: f64,
    },
    BevelVertex {
        index: usize,
        d1: f64,
        d2: f64,
    },
    SetDim(SetDim),
    SetNote(SetNote),
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct SetNote {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct SetDim {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub post: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerVerb {
    New,
    Rename,
    Lock,
    Unlock,
    Freeze,
    Thaw,
    Current,
    Color,
    Linetype,
    Lineweight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Outline,
    Thin,
    Center,
    Hidden,
    Hatch,
    Dim,
    Text,
    Cut,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct LayerAction {
    pub action: LayerVerb,
    pub name: String,
    #[serde(default)]
    pub new_name: Option<String>,
    #[serde(default)]
    pub color: Option<Paint>,
    #[serde(default)]
    pub linetype: Option<String>,
    #[serde(default)]
    pub lineweight: Option<i16>,
    #[serde(default)]
    pub role: Option<Role>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum XrefVerb {
    Attach,
    Detach,
    List,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct XrefAction {
    pub action: XrefVerb,
    pub name: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub at: Option<Vec<f64>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct AttValue {
    pub tag: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct SheetOpsBody {
    #[serde(default)]
    pub base_revision: Option<String>,
    pub ops: Vec<SheetOp>,
    #[serde(default)]
    pub view: Option<String>,
    #[serde(default)]
    pub revert_to: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Dropped {
    pub op: String,
    pub reason: String,
    pub target: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct SheetOpsResult {
    pub applied: u32,
    pub dropped: Vec<Dropped>,
    pub handle_map: BTreeMap<String, String>,
    pub moved: bool,
    pub revision: String,
}

#[cfg(test)]
#[path = "ops.test.rs"]
mod tests;
